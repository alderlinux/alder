//! The service's state and what it does with events and calls. No bus and no main loop: the loop
//! (see [`crate::host::run`]) feeds it what happens and the time, and it decides, so every rule here
//! (admission, idle expiry, reconnection, the drain) is a test with a scripted Podman and a
//! clock the test moves.
//!
//! It owns the groves. Nothing else in the process, and with the runtime lock nothing else in
//! the session, writes their definitions or drives their containers.

use crate::engine::{Engine, Paths};
use crate::host::iface::{self, Act, Answer, Directory, Fault, Records, Reply};
use crate::host::lifecycle::{self, Lifecycle, Step, Verdict};
use crate::service::roster::{self, Grove};
use crate::service::snapshot::{self, Entry};
use crate::service::{Outcome, Sink, jobs};
use groves_core::definition::{Definition, Options};
use groves_core::jobs::{
    Admission, Board, CancelRefusal, JobHandle, Kind as RowKind, Operation, Outcome as JobOutcome,
    Pin, Readiness, Revision, Revisions, Snapshot, SnapshotRow, wire,
};
use groves_core::port::GroveState;
use groves_kernel::{Cause, Command, Event as Kernel, GroveId, GroveName, ImageRef, State};
use groves_model::coordinator::{self as co, Intent, Refusal, Report};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Something that happened, delivered to the host's loop from any thread.
#[derive(Debug)]
pub enum Event {
    /// A job or a watcher reported.
    Outcome(Outcome),
    /// A stop this host ordered ended.
    Stopped(GroveId, Result<(), String>),
    /// An effect of the Start and entry reducer ended, with what it found.
    Reply {
        /// The grove's row.
        id: GroveId,
        /// The row's generation when the effect was dispatched.
        generation: u64,
        /// The effect, whole, as the reducer issued it.
        effect: co::Effect,
        /// What the worker saw.
        report: Report,
    },
    /// The bus connection closed, or the name was taken from this host: say why.
    Lost(String),
}

/// Where events go: the main loop's queue, or a test's channel. Posting never blocks.
pub trait Mailbox: Clone + Send + 'static {
    /// Deliver one event.
    fn post(&self, event: Event);
}

impl Mailbox for std::sync::mpsc::Sender<Event> {
    fn post(&self, event: Event) {
        // The receiver is gone when the process is ending.
        drop(self.send(event));
    }
}

/// Outcomes of jobs, as events.
#[derive(Clone)]
struct Tap<M: Mailbox>(M);

impl<M: Mailbox> Sink for Tap<M> {
    fn emit(&self, outcome: Outcome) {
        self.0.post(Event::Outcome(outcome));
    }
}

/// How a host is set up.
#[derive(Clone, Debug)]
pub struct Config {
    /// Groves' own directories.
    pub paths: Paths,
    /// The owner epoch: the runtime lock's holder number. [`crate::host::run::run`] sets it from the
    /// lock it took.
    pub epoch: u64,
    /// Podman's socket, when it is not the user's default.
    pub socket: Option<PathBuf>,
    /// How long the host stays with no window, no work and no call before it exits.
    pub idle: Duration,
    /// How long it waits before it asks Podman again after it could not be reached.
    pub retry: Duration,
}

/// The idle interval of the contract: thirty seconds.
pub const IDLE: Duration = Duration::from_secs(30);
/// The pause before Podman is asked again.
pub const RETRY: Duration = Duration::from_secs(2);

/// Where the host stands with Podman.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    /// A connection is being made.
    Connecting,
    /// Connected.
    Ready,
    /// Not reached, with the diagnosis in words.
    Failed(String),
}

/// Why the host should end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    /// No window, no work and no call for the idle interval.
    Idle,
    /// Admission stopped (the bus or the name was lost) and the work in flight has ended.
    Drained,
}

/// How long a started or stopped container may wait for the fresh reading that confirms it.
pub const VERIFY_WITHIN: Duration = Duration::from_secs(30);

/// What a fresh reading must find for a job to have succeeded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Want {
    Running,
    Stopped,
}

/// A job whose effect ended and which waits for a reading of Podman that began after it.
struct Verify {
    serial: u64,
    grove: GroveId,
    want: Want,
    /// The index of the first reading that began after the effect ended.
    needs: u64,
    deadline: Instant,
}

/// The words of an error as the interface may show them: one line, bounded, no control bytes.
fn words(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default();
    line.chars().filter(|c| !c.is_control()).take(200).collect()
}

fn failure(step: &str, code: &str, message: &str) -> JobOutcome {
    JobOutcome::Failure {
        step: step.to_owned(),
        code: code.to_owned(),
        message: words(message),
    }
}

/// The service's state.
pub struct Host<M: Mailbox> {
    mail: M,
    config: Config,
    groves: Vec<Grove>,
    engine: Option<Arc<Engine>>,
    link: Link,
    /// Whether Podman has answered once, so the rows are known and not merely empty.
    known: bool,
    default: Option<GroveId>,
    refreshing: bool,
    refresh_again: bool,
    retry_at: Option<Instant>,
    /// Lifecycle jobs this host ordered that have not ended.
    pending: usize,
    windows: usize,
    /// Someone is looking at a window, so update counts are worth running a command for.
    shown: bool,
    last_activity: Instant,
    /// When this owner began: the board's time is measured from it.
    origin: Instant,
    admitting: bool,
    stop: Arc<AtomicBool>,
    lifecycle: Lifecycle,
    /// What each row's counter was when the reading in flight began.
    marks: HashMap<GroveId, u64>,
    /// How each grove's last reducer job ended.
    outcomes: HashMap<GroveId, co::Outcome>,
    /// The jobs of the version 4 contract, and the numbering of its snapshots.
    board: Board,
    revisions: Revisions,
    verifying: Vec<Verify>,
    /// Readings of Podman begun and ended: a job is confirmed by one that began after its effect.
    begun: u64,
    ended: u64,
}

impl<M: Mailbox> Host<M> {
    /// A host that has not started; call [`Host::start`].
    #[must_use]
    pub fn new(mail: M, config: Config, now: Instant) -> Self {
        let config_epoch = config.epoch;
        Self {
            mail,
            config,
            groves: Vec::new(),
            engine: None,
            link: Link::Connecting,
            known: false,
            default: None,
            refreshing: false,
            refresh_again: false,
            retry_at: None,
            pending: 0,
            windows: 0,
            shown: false,
            last_activity: now,
            origin: now,
            admitting: true,
            stop: Arc::new(AtomicBool::new(false)),
            lifecycle: Lifecycle::new(config_epoch),
            marks: HashMap::new(),
            outcomes: HashMap::new(),
            board: Board::new(config_epoch),
            revisions: Revisions::new(),
            verifying: Vec::new(),
            begun: 0,
            ended: 0,
        }
    }

    /// Time since this owner began, as the board counts it.
    fn since(&self, now: Instant) -> Duration {
        now.saturating_duration_since(self.origin)
    }

    fn sink(&self) -> Tap<M> {
        Tap(self.mail.clone())
    }

    /// Begin: connect to Podman.
    pub fn connect(&mut self) {
        self.link = Link::Connecting;
        let (mail, paths, socket) = (
            self.mail.clone(),
            self.config.paths.clone(),
            self.config.socket.clone(),
        );
        jobs::spawn(move || {
            let result = Engine::connect(paths, socket);
            Tap(mail).emit(jobs::connected(result));
        });
    }

    /// Where the host stands with Podman.
    #[must_use]
    pub fn link(&self) -> &Link {
        &self.link
    }

    /// Whether calls are admitted.
    #[must_use]
    pub fn admitting(&self) -> bool {
        self.admitting
    }

    /// Whether a window is on screen. Only then are updates checked for: a client that reads
    /// runs nothing in a grove.
    pub fn set_shown(&mut self, shown: bool) {
        let began = shown && !self.shown;
        self.shown = shown;
        if began {
            self.changed();
        }
    }

    /// A window is shown: the host stays, work or no work, until the guard is dropped.
    pub fn window_opened(&mut self) {
        self.windows = self.windows.saturating_add(1);
    }

    /// A window closed.
    pub fn window_closed(&mut self, now: Instant) {
        self.windows = self.windows.saturating_sub(1);
        self.last_activity = now;
    }

    /// Whether anything keeps the host: a lifecycle job in flight, or a grove being made,
    /// updated or deleted.
    #[must_use]
    pub fn working(&self) -> bool {
        self.pending > 0
            || self.board.busy()
            || self.groves.iter().any(|g| {
                matches!(
                    g.state,
                    State::Creating | State::Updating(_) | State::Deleting
                )
            })
    }

    /// The rows of `List` and `Resources`, as the bus would publish them.
    #[must_use]
    pub fn entries(&self) -> Vec<Entry> {
        snapshot::entries(&self.groves, self.default.as_ref())
    }

    /// What calls are answered from.
    #[must_use]
    pub fn directory(&self) -> Directory {
        Directory {
            entries: self.entries(),
            records: Records {
                defs: snapshot::definitions(&self.groves),
                left_out: snapshot::left_out(&self.config.paths),
                ready: self.engine.is_some() && self.known,
            },
        }
    }

    /// Stop admitting calls: the bus or the name is gone. What is in flight runs to its end (an
    /// update's restoration among it), then [`Host::tick`] says [`Exit::Drained`]. Nothing new
    /// starts.
    pub fn begin_drain(&mut self) {
        self.admitting = false;
        self.stop.store(true, Ordering::Relaxed);
        // The owner is gone: no row admits a request, and no effect is followed by another. What
        // was in flight is unknown, not permission to try again.
        let now = Instant::now();
        for (id, _) in self.lifecycle.lost() {
            self.outcomes.insert(id.clone(), co::Outcome::Unknown);
            self.job_failed(
                &id,
                failure(
                    "start",
                    "unknown",
                    "Groves is shutting down; the outcome is not known",
                ),
                now,
            );
        }
        // No reading will confirm what is waiting for one: its outcome is not known.
        for v in std::mem::take(&mut self.verifying) {
            self.board.finish(
                v.serial,
                failure(
                    "verify",
                    "unknown",
                    "Groves is shutting down; the outcome is not known",
                ),
                self.since(now),
            );
        }
    }

    /// One method call. Any call, even a refused one, is activity.
    ///
    /// # Errors
    ///
    /// The interface's errors; `ServiceUnknown` while the host is draining.
    pub fn call(
        &mut self,
        call: iface::Call,
        now: Instant,
        fresh: impl FnOnce() -> Option<GroveId>,
    ) -> Result<Reply, Fault> {
        if !self.admitting {
            return Err(Fault::unavailable("Groves is shutting down"));
        }
        self.last_activity = now;
        match iface::answer(&self.directory(), call, fresh)? {
            Answer::Reply(reply) => Ok(reply),
            Answer::Service(call) => self.service(call, now),
            Answer::Act(act) => self.act(act).map(|()| Reply::Unit),
        }
    }

    fn act(&mut self, act: Act) -> Result<(), Fault> {
        match act {
            Act::Start(id) => self.start(&id, Intent::Start).map(|_| ()),
            Act::Stop(id) => self.stop(&id),
            Act::OpenTerminal(_) => Err(Fault::refused(
                "the service host does not open terminals: that needs a window (#960)",
            )),
            Act::Rebuild(def) => {
                self.create(*def, true);
                Ok(())
            }
        }
    }

    /// Stop a grove (the v3 `Stop` and the window's card): a dispatch, not a job.
    ///
    /// # Errors
    ///
    /// `Refused` while a start of the same grove is in flight.
    pub fn stop(&mut self, id: &GroveId) -> Result<(), Fault> {
        // Nothing is stopped under a start that is running, and a stop is a mutation the
        // reducer's rows must not take a reading from.
        if self.lifecycle.inflight(id) {
            return Err(Fault::refused("a start of this grove is still in flight"));
        }
        self.lifecycle.touch(id);
        self.event(id, Kernel::Stop);
        Ok(())
    }

    /// Start a grove, or make it ready for entry (`Intent::Entry`): for a managed grove through
    /// the reducer, one job for the grove whoever asks, pinned to the container that was
    /// selected and ending only in a fresh inspection that finds it running. An adopted box has
    /// no managed row and is started through the lifecycle machine as it always was.
    ///
    /// # Errors
    ///
    /// `NotFound`, `NotReady` while Podman has not been read quietly, `Refused` for a container
    /// replaced since it was selected or for work that conflicts.
    pub fn start(&mut self, id: &GroveId, intent: Intent) -> Result<Option<co::Job>, Fault> {
        self.begin_start(id, intent).map(|(job, _)| job)
    }

    /// [`Host::start`], and whether a container was ordered started when there is no reducer job.
    fn begin_start(
        &mut self,
        id: &GroveId,
        intent: Intent,
    ) -> Result<(Option<co::Job>, bool), Fault> {
        let Some(grove) = self.groves.iter().find(|g| &g.def.id == id) else {
            return Err(Fault::not_found(id.as_str()));
        };
        let target = lifecycle::target_of(grove);
        let Some(target) = target else {
            let ordered = self.event(id, Kernel::Start);
            return Ok((None, ordered));
        };
        match self.lifecycle.request(id, target, intent) {
            Verdict::Dispatch(effect, generation) => {
                let job = effect.job;
                // The last job's ending is not this one's.
                self.outcomes.remove(id);
                self.dispatch(id, generation, effect)?;
                Ok((Some(job), true))
            }
            Verdict::Joined(job) => Ok((Some(job), true)),
            Verdict::Refused(why) => Err(refusal(why)),
        }
    }

    fn dispatch(&mut self, id: &GroveId, generation: u64, effect: co::Effect) -> Result<(), Fault> {
        let Some(engine) = self.engine.clone() else {
            return Err(Fault::not_ready("Groves has not reached Podman yet"));
        };
        self.pending = self.pending.saturating_add(1);
        lifecycle::run(engine, self.mail.clone(), id.clone(), generation, effect);
        Ok(())
    }

    /// How the reducer's last job for a grove ended.
    #[must_use]
    pub fn last_outcome(&self, id: &GroveId) -> Option<co::Outcome> {
        self.outcomes.get(id).copied()
    }

    /// Feed the lifecycle machine one event for one grove and carry out the command.
    ///
    /// Whether a container was ordered started or stopped: when none was, there is no effect to
    /// wait for, only a reading to take.
    fn event(&mut self, id: &GroveId, event: Kernel) -> bool {
        if let Some(command) = roster::apply(&mut self.groves, id, event) {
            let ordered = matches!(command, Command::StartContainer | Command::StopContainer);
            self.carry_out(id, command);
            ordered
        } else {
            false
        }
    }

    fn carry_out(&mut self, id: &GroveId, command: Command) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        let Some(grove) = self.groves.iter().find(|g| &g.def.id == id) else {
            return;
        };
        let name = grove.def.name.to_string();
        match command {
            Command::StartContainer => {
                self.pending = self.pending.saturating_add(1);
                jobs::start(engine, self.sink(), id.clone(), name);
            }
            Command::StopContainer => {
                self.pending = self.pending.saturating_add(1);
                let (mail, id) = (self.mail.clone(), id.clone());
                jobs::spawn(move || {
                    let result = engine.stop(&name).map_err(|e| e.to_string());
                    mail.post(Event::Stopped(id, result));
                });
            }
            // The other commands belong to jobs this host is not asked for yet.
            other => tracing::debug!("not carried out by the service host: {other:?}"),
        }
    }

    /// Create the grove a record describes: its definition is saved first, since a grove exists
    /// from the moment it is asked for. `rebuild` is `Rebuild`'s: over the home it already has,
    /// which a new grove never reuses.
    fn create(&mut self, def: Definition, rebuild: bool) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        let id = def.id.clone();
        let mut grove = Grove::new(def.clone(), None);
        grove.state = State::Creating;
        grove.progress = Some((
            format!("Downloading {}", def.image.short()),
            "Starting".into(),
        ));
        self.groves.push(grove);
        let sink = self.sink();
        jobs::save(
            engine.clone(),
            roster::defs_to_save(&self.groves),
            sink.clone(),
        );
        if let Some(grove) = self.groves.iter_mut().find(|g| g.def.id == id) {
            if let Ok(t) = groves_kernel::step(None, Kernel::Create)
                && let Some(s) = t.state
            {
                grove.state = s;
            }
            grove.cancel.store(false, Ordering::Relaxed);
            jobs::create(engine, sink, def, grove.cancel.clone(), rebuild);
        }
    }

    // The jobs contract (version 4, #958).

    fn gate(&self) -> Result<(), Fault> {
        if self.engine.is_some() && self.known {
            Ok(())
        } else {
            Err(Fault::not_ready("Groves has not reached Podman yet"))
        }
    }

    /// Pick the grove a request names, and check it is still what the caller selected.
    fn select(&self, name: &str, expect: &str) -> Result<(GroveId, GroveName), Fault> {
        let grove = self
            .groves
            .iter()
            .find(|g| g.def.name.as_str() == name)
            .ok_or_else(|| Fault::not_found(name))?;
        if !expect.is_empty() {
            let want = Pin::parse(expect)
                .ok_or_else(|| Fault::invalid_args("expect is not a grove identity"))?;
            if pin_of(grove).as_ref() != Some(&want) {
                return Err(Fault::refused(
                    "the grove was replaced since it was selected",
                ));
            }
        }
        Ok((grove.def.id.clone(), grove.def.name.clone()))
    }

    /// A job for this grove that is running already: the same operation is joined, another is
    /// refused.
    fn join(&self, id: &GroveId, operation: &Operation) -> Result<Option<Reply>, Fault> {
        let Some(serial) = self.board.active_for(id.as_str()) else {
            return Ok(None);
        };
        if self.board.operation_of(serial).as_ref() == Some(operation) {
            Ok(Some(Reply::Job(self.board.epoch(), serial)))
        } else {
            Err(Fault::refused("the grove is busy with other work"))
        }
    }

    fn numbered(&mut self, admission: Option<Admission>) -> Result<(JobHandle, bool), Fault> {
        match admission {
            Some(Admission::New(h)) => Ok((h, true)),
            Some(Admission::Joined(h) | Admission::Busy(h)) => Ok((h, false)),
            None => Err(Fault::refused(
                "no more jobs can be numbered for this owner",
            )),
        }
    }

    fn service(&mut self, call: iface::Call, now: Instant) -> Result<Reply, Fault> {
        use iface::Call;
        match call {
            Call::Snapshot => Ok(Reply::Snapshot(wire::encode(&self.snapshot(now)))),
            Call::StartJob(name, expect) => self.start_job(&name, &expect, now),
            Call::StopJob(name, expect) => self.stop_job(&name, &expect, now),
            Call::CreateCurated(name, key) => self.create_curated(&name, &key),
            Call::Cancel(epoch, serial) => self.cancel(epoch, serial),
            Call::SetDefault(name, expect) => self.set_default(&name, &expect),
            _ => Err(Fault::refused("not a call of the jobs contract")),
        }
    }

    fn start_job(&mut self, name: &str, expect: &str, now: Instant) -> Result<Reply, Fault> {
        self.gate()?;
        let (id, target) = self.select(name, expect)?;
        if let Some(joined) = self.join(&id, &Operation::Start)? {
            return Ok(joined);
        }
        let (job, ordered) = self.begin_start(&id, Intent::Start)?;
        let admission = self
            .board
            .admit(Operation::Start, &target, id.as_str(), false);
        let (handle, new) = self.numbered(admission)?;
        if new {
            if job.is_some() || ordered {
                self.board.progress(handle.serial, "Starting", "");
            } else {
                // Nothing to order (it is running already): the job is still the fresh reading.
                self.effect_ended(&id, Want::Running, now);
            }
        }
        Ok(Reply::Job(handle.epoch, handle.serial))
    }

    fn stop_job(&mut self, name: &str, expect: &str, now: Instant) -> Result<Reply, Fault> {
        self.gate()?;
        let (id, target) = self.select(name, expect)?;
        if let Some(joined) = self.join(&id, &Operation::Stop)? {
            return Ok(joined);
        }
        // Nothing is stopped under a start that is running.
        if self.lifecycle.inflight(&id) {
            return Err(Fault::refused("a start of this grove is still in flight"));
        }
        self.lifecycle.touch(&id);
        let ordered = self.event(&id, Kernel::Stop);
        let admission = self
            .board
            .admit(Operation::Stop, &target, id.as_str(), false);
        let (handle, new) = self.numbered(admission)?;
        if new {
            if ordered {
                self.board.progress(handle.serial, "Stopping", "");
            } else {
                self.effect_ended(&id, Want::Stopped, now);
            }
        }
        Ok(Reply::Job(handle.epoch, handle.serial))
    }

    fn create_curated(&mut self, name: &str, key: &str) -> Result<Reply, Fault> {
        self.gate()?;
        let distro = groves_core::curated::by_key(key)
            .ok_or_else(|| Fault::refused(format!("{key} is not a catalogue key")))?;
        let target = GroveName::parse(name).map_err(|e| Fault::refused(e.to_string()))?;
        if self.groves.iter().any(|g| g.def.name == target) {
            return Err(Fault::name_taken(name));
        }
        let image = ImageRef::parse(distro.image).map_err(|e| Fault::refused(e.to_string()))?;
        let id =
            new_id().ok_or_else(|| Fault::refused("could not make an identity for the grove"))?;
        self.create(
            Definition {
                id: id.clone(),
                name: target.clone(),
                image,
                options: Options::default(),
                adopted: false,
            },
            false,
        );
        let admission = self
            .board
            .admit(Operation::Create, &target, id.as_str(), true);
        let (handle, _) = self.numbered(admission)?;
        self.board.progress(
            handle.serial,
            &format!("Downloading {}", distro.title),
            "Starting",
        );
        Ok(Reply::Job(handle.epoch, handle.serial))
    }

    fn cancel(&mut self, epoch: u64, serial: u64) -> Result<Reply, Fault> {
        if epoch != self.board.epoch() {
            return Err(Fault::no_such_job());
        }
        let key = self.board.key_of(serial).map(str::to_owned);
        match self.board.request_cancel(serial) {
            Ok(()) => {
                if let Some(g) = self
                    .groves
                    .iter()
                    .find(|g| Some(g.def.id.as_str()) == key.as_deref())
                {
                    g.cancel.store(true, Ordering::Relaxed);
                }
                Ok(Reply::Unit)
            }
            Err(CancelRefusal::Unknown) => Err(Fault::no_such_job()),
            Err(CancelRefusal::TooLate) => Err(Fault::refused("the job ended already")),
            Err(CancelRefusal::NotCancellable) => {
                Err(Fault::refused("this job cannot be cancelled"))
            }
        }
    }

    fn set_default(&mut self, name: &str, expect: &str) -> Result<Reply, Fault> {
        self.gate()?;
        let chosen = if name.is_empty() {
            None
        } else {
            Some(self.select(name, expect)?.0)
        };
        self.set_default_id(chosen)?;
        Ok(Reply::Unit)
    }

    /// The grove new terminal tabs open in, as this host last committed it.
    #[must_use]
    pub fn default_id(&self) -> Option<&GroveId> {
        self.default.as_ref()
    }

    /// Commit the default (`None` clears it) to Groves' file and then to what the host answers
    /// from. The one writer of that file while a service runs: the bus's `SetDefault`, the
    /// command line's `default set` and the window's card all come here.
    ///
    /// # Errors
    ///
    /// `Refused` when the file cannot be written; nothing changes then.
    pub fn set_default_id(&mut self, chosen: Option<GroveId>) -> Result<(), Fault> {
        crate::engine::save_default(&self.config.paths, chosen.as_ref().map(GroveId::as_str))
            .map_err(|e| Fault::refused(words(&e.to_string())))?;
        self.default = chosen;
        Ok(())
    }

    /// The service's state as one numbered snapshot. Records older than the idle interval are
    /// dropped first.
    pub fn snapshot(&mut self, now: Instant) -> Snapshot {
        self.board.expire(self.since(now), self.config.idle);
        let readiness = if self.engine.is_some() && self.known {
            Readiness::Ready
        } else if let Link::Failed(why) = &self.link {
            Readiness::Failed(words(why))
        } else {
            Readiness::Starting
        };
        let rows = if readiness == Readiness::Ready {
            self.groves
                .iter()
                .map(|g| SnapshotRow {
                    name: g.def.name.clone(),
                    image: g.def.image.to_string(),
                    state: GroveState::parse(snapshot::state_word(&g.state)),
                    updates: g.updates.map(|(n, _)| n),
                    is_default: self.default.as_ref() == Some(&g.def.id),
                    kind: if g.def.adopted {
                        RowKind::Adopted
                    } else {
                        RowKind::Managed
                    },
                    pin: pin_of(g),
                })
                .collect()
        } else {
            Vec::new()
        };
        self.revisions.observe(Snapshot {
            epoch: self.board.epoch(),
            revision: Revision(0),
            readiness,
            rows,
            jobs: self.board.views(),
            finished: self.board.outcomes(),
        })
    }

    /// A job's effect ended; a reading that begins now confirms it.
    fn effect_ended(&mut self, id: &GroveId, want: Want, now: Instant) {
        let Some(serial) = self.board.active_for(id.as_str()) else {
            return;
        };
        if !self.admitting {
            self.board.finish(
                serial,
                failure(
                    "verify",
                    "unknown",
                    "Groves is shutting down; the outcome is not known",
                ),
                self.since(now),
            );
            return;
        }
        self.board.verifying(serial);
        self.verifying.push(Verify {
            serial,
            grove: id.clone(),
            want,
            needs: self.begun.saturating_add(1),
            deadline: now + VERIFY_WITHIN,
        });
        self.changed();
    }

    fn job_failed(&mut self, id: &GroveId, outcome: JobOutcome, now: Instant) {
        if let Some(serial) = self.board.active_for(id.as_str()) {
            self.verifying.retain(|v| v.serial != serial);
            self.board.finish(serial, outcome, self.since(now));
        }
    }

    /// How the reducer's job ended, as the job of the contract.
    fn job_ended(&mut self, id: &GroveId, outcome: &co::Outcome, now: Instant) {
        let result = match outcome {
            // The reducer's inspection found the container running; the job's success is the
            // reading that makes the rows say so too.
            co::Outcome::Ready => return self.effect_ended(id, Want::Running, now),
            co::Outcome::Failed => {
                failure("start", "engine", "Podman could not start the container")
            }
            co::Outcome::Replaced => failure(
                "verify",
                "replaced",
                "the grove's container was replaced since it was selected",
            ),
            co::Outcome::Unknown => failure(
                "start",
                "unknown",
                "the outcome of the start could not be told",
            ),
        };
        self.job_failed(id, result, now);
    }

    /// A reading of Podman ended: every job whose effect ended before it began is decided by it.
    fn confirm(&mut self, now: Instant) {
        let ended = self.ended;
        let (due, waiting): (Vec<Verify>, Vec<Verify>) = std::mem::take(&mut self.verifying)
            .into_iter()
            .partition(|v| v.needs <= ended);
        self.verifying = waiting;
        for v in due {
            let seen = self.groves.iter().find(|g| g.def.id == v.grove);
            let outcome = match (seen, v.want) {
                (Some(g), Want::Running)
                    if matches!(g.state, State::Running | State::Updating(_)) =>
                {
                    JobOutcome::Success
                }
                (Some(g), Want::Stopped) if g.state == State::Stopped => JobOutcome::Success,
                (Some(g), want) => failure(
                    "verify",
                    "not-observed",
                    &format!(
                        "Podman reports the grove {}, not {}",
                        snapshot::state_word(&g.state),
                        if want == Want::Running {
                            "running"
                        } else {
                            "stopped"
                        }
                    ),
                ),
                (None, _) => failure("verify", "not-observed", "the grove is no longer listed"),
            };
            self.board.finish(v.serial, outcome, self.since(now));
        }
    }

    /// Something happened. `now` is the loop's clock.
    pub fn handle(&mut self, event: Event, now: Instant) {
        match event {
            Event::Outcome(outcome) => self.outcome(outcome, now),
            Event::Lost(why) => {
                tracing::error!("{why}: no longer admitting calls");
                self.begin_drain();
            }
            Event::Reply {
                id,
                generation,
                effect,
                report,
            } => {
                self.pending = self.pending.saturating_sub(1);
                match self.lifecycle.reply(&id, generation, effect, report) {
                    Step::Next(next, generation) => {
                        if let Some(serial) = self.board.active_for(id.as_str()) {
                            self.board.verifying(serial);
                        }
                        if let Err(why) = self.dispatch(&id, generation, next) {
                            tracing::warn!("could not go on: {}", why.message);
                        }
                    }
                    Step::Done(done, outcome) => {
                        tracing::info!("{}: {outcome:?}", done.target.name);
                        self.job_ended(&id, &outcome, now);
                        self.outcomes.insert(id, outcome);
                        // Whatever it found, Podman is read again.
                        self.changed();
                    }
                    Step::Ignored => {}
                }
            }
            Event::Stopped(id, result) => {
                self.pending = self.pending.saturating_sub(1);
                match result {
                    Ok(()) => self.effect_ended(&id, Want::Stopped, now),
                    Err(e) => {
                        tracing::warn!("could not stop {id}: {e}");
                        self.job_failed(&id, failure("stop", "engine", &e), now);
                    }
                }
                // Whatever happened, Podman is the truth: look again.
                self.changed();
            }
        }
        if self.working() {
            self.last_activity = now;
        }
    }

    fn outcome(&mut self, outcome: Outcome, now: Instant) {
        match outcome {
            Outcome::Connected(Ok(engine)) => {
                self.link = Link::Ready;
                self.retry_at = None;
                self.default = crate::engine::load_default(&engine.paths)
                    .and_then(|id| GroveId::parse(&id).ok());
                self.engine = Some(engine.clone());
                if !self.stop.load(Ordering::Relaxed) {
                    jobs::watch_events(engine.clone(), self.sink(), self.stop.clone());
                }
                self.marks = self.lifecycle.marks();
                self.begun = self.begun.saturating_add(1);
                jobs::refresh(engine, self.sink());
                self.refreshing = true;
            }
            Outcome::Connected(Err(diagnosis)) => {
                self.link = Link::Failed(format!("{}: {}", diagnosis.title, diagnosis.text));
                self.engine = None;
                self.retry_at = Some(now + self.config.retry);
            }
            Outcome::PodmanChanged => self.changed(),
            Outcome::Snapshot(Ok((_, snap))) => {
                let sink = self.sink();
                roster::merge(
                    &mut self.groves,
                    snap.reconciled,
                    self.engine.as_ref(),
                    self.shown,
                    &sink,
                );
                self.lifecycle.reconcile(&self.groves, &self.marks);
                self.known = true;
                self.refreshing = false;
                self.retry_at = None;
                self.ended = self.ended.saturating_add(1);
                self.confirm(now);
                if std::mem::take(&mut self.refresh_again) {
                    self.changed();
                }
            }
            Outcome::Snapshot(Err(e)) => {
                // Podman went away or answered wrongly. The rows stay as last known, and it is
                // asked again; nothing is decided from what could not be read.
                tracing::warn!("could not read Podman's state: {e}");
                self.ended = self.ended.saturating_add(1);
                self.refreshing = false;
                self.refresh_again = false;
                self.retry_at = Some(now + self.config.retry);
            }
            Outcome::Inspected(id, container, answer) => {
                roster::note_inspection(&mut self.groves, &id, container, answer);
            }
            Outcome::Disk { container_id, rw } => {
                roster::note_disk(&mut self.groves, &container_id, rw);
            }
            Outcome::Updates {
                id,
                container_id,
                updates,
            } => {
                roster::note_updates(&mut self.groves, &id, &container_id, updates, now);
            }
            Outcome::Started(id, result) => {
                self.pending = self.pending.saturating_sub(1);
                match result {
                    Ok(()) => self.effect_ended(&id, Want::Running, now),
                    Err(e) => {
                        self.job_failed(&id, failure("start", "engine", &e), now);
                        self.event(&id, Kernel::Failed(Cause(e)));
                    }
                }
                self.changed();
            }
            Outcome::Progress(id, a, b) => {
                if let Some(serial) = self.board.active_for(id.as_str()) {
                    // The first-start setup reports the lines of a script: never shown as they
                    // are, since a job's signals carry no raw engine output.
                    let detail = if a.starts_with("Setting up") {
                        "First-time setup".to_owned()
                    } else {
                        words(&b)
                    };
                    self.board.progress(serial, &words(&a), &detail);
                }
                if let Some(g) = self.groves.iter_mut().find(|g| g.def.id == id) {
                    g.progress = Some((a, b));
                }
            }
            Outcome::CreateDone(id, result) => self.created(&id, result, now),
            Outcome::Toast(words) => tracing::info!("{words}"),
            // Presentation, or jobs this host does not order yet.
            _ => {}
        }
    }

    fn created(&mut self, id: &GroveId, result: Result<(), String>, now: Instant) {
        match &result {
            Ok(()) => self.effect_ended(id, Want::Running, now),
            Err(e) if e == "cancelled" => {
                if let Some(serial) = self.board.active_for(id.as_str()) {
                    self.board
                        .finish(serial, JobOutcome::Cancelled, self.since(now));
                }
            }
            Err(e) => self.job_failed(id, failure("create", "engine", e), now),
        }
        match result {
            Ok(()) => {
                self.event(id, Kernel::Created);
                if let Some(g) = self.groves.iter_mut().find(|g| &g.def.id == id) {
                    g.progress = None;
                    g.updates = None;
                }
            }
            Err(e) if e == "cancelled" => {
                self.event(id, Kernel::Cancelled);
                if let Some(engine) = self.engine.clone() {
                    jobs::save(engine, roster::defs_to_save(&self.groves), self.sink());
                }
            }
            Err(e) => {
                self.event(id, Kernel::Failed(Cause(e)));
                if let Some(g) = self.groves.iter_mut().find(|g| &g.def.id == id) {
                    g.progress = None;
                }
            }
        }
        self.changed();
    }

    /// The picture is stale: read Podman again, once at a time.
    fn changed(&mut self) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        if self.stop.load(Ordering::Relaxed) && self.pending == 0 {
            return;
        }
        if self.refreshing {
            self.refresh_again = true;
        } else {
            self.refreshing = true;
            self.marks = self.lifecycle.marks();
            self.begun = self.begun.saturating_add(1);
            jobs::refresh(engine, self.sink());
        }
    }

    /// The loop's clock ticked: retry what is waiting, and say whether the host should end.
    pub fn tick(&mut self, now: Instant) -> Option<Exit> {
        // A reading that never comes (Podman is away) does not hold a job forever.
        let (late, waiting): (Vec<Verify>, Vec<Verify>) = std::mem::take(&mut self.verifying)
            .into_iter()
            .partition(|v| v.deadline <= now);
        self.verifying = waiting;
        for v in late {
            self.board.finish(
                v.serial,
                failure(
                    "verify",
                    "unknown",
                    "Podman could not be read to confirm it",
                ),
                self.since(now),
            );
        }
        if self.working() {
            self.last_activity = now;
        }
        if self.retry_at.is_some_and(|at| at <= now) {
            self.retry_at = None;
            if !self.admitting {
                // Draining: nothing new is begun.
            } else if self.engine.is_none() {
                self.connect();
            } else {
                self.refreshing = false;
                self.changed();
            }
        }
        if !self.admitting {
            return (!self.working()).then_some(Exit::Drained);
        }
        let idle = now.saturating_duration_since(self.last_activity) >= self.config.idle;
        (idle && !self.working() && self.windows == 0).then_some(Exit::Idle)
    }
}

/// The identity a grove is pinned to: its `GroveId` and its container for a managed grove that
/// carries Groves' own label, only the container for an adopted box.
fn pin_of(grove: &Grove) -> Option<Pin> {
    if grove.def.adopted {
        let container = grove.container.as_ref()?;
        return Some(Pin {
            grove: None,
            container: container.id.clone(),
        });
    }
    let target = lifecycle::target_of(grove)?;
    Some(Pin {
        grove: Some(target.grove.as_str().to_owned()),
        container: lifecycle::hex(&target.container),
    })
}

/// A refusal of the reducer, in the interface's words.
fn refusal(why: Refusal) -> Fault {
    match why {
        Refusal::Unavailable => Fault::not_ready(
            "Groves has not read Podman quietly for this grove yet, or its last job ended unknown",
        ),
        Refusal::Mismatch => {
            Fault::refused("the grove's container was replaced since it was selected")
        }
        Refusal::Conflict => Fault::refused("the grove is busy with other work"),
        Refusal::Exhausted => Fault::refused("no more jobs can be numbered for this owner"),
    }
}

/// A fresh identity for a rebuilt grove: 128 random bits from the system's source.
#[must_use]
pub fn new_id() -> Option<GroveId> {
    use std::io::Read;
    let mut bytes = [0u8; 16];
    std::fs::File::open("/dev/urandom")
        .ok()?
        .read_exact(&mut bytes)
        .ok()?;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    GroveId::parse(&hex).ok()
}
