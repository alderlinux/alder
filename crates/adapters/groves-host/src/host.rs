//! The service's state and what it does with events and calls. No bus and no main loop: the loop
//! (see [`crate::run`]) feeds it what happens and the time, and it decides, so every rule here
//! (admission, idle expiry, reconnection, the drain) is a test with a scripted Podman and a
//! clock the test moves.
//!
//! It owns the groves. Nothing else in the process, and with the runtime lock nothing else in
//! the session, writes their definitions or drives their containers.

use crate::iface::{self, Act, Answer, Directory, Fault, Records, Reply};
use groves_core::definition::Definition;
use groves_engine::{Engine, Paths};
use groves_kernel::{Cause, Command, Event as Lifecycle, GroveId, State};
use groves_service::roster::{self, Grove};
use groves_service::snapshot::{self, Entry};
use groves_service::{jobs, Outcome, Sink};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Something that happened, delivered to the host's loop from any thread.
#[derive(Debug)]
pub enum Event {
    /// A job or a watcher reported.
    Outcome(Outcome),
    /// A stop this host ordered ended.
    Stopped(GroveId, Result<(), String>),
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
    last_activity: Instant,
    admitting: bool,
    stop: Arc<AtomicBool>,
}

impl<M: Mailbox> Host<M> {
    /// A host that has not started; call [`Host::start`].
    #[must_use]
    pub fn new(mail: M, config: Config, now: Instant) -> Self {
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
            last_activity: now,
            admitting: true,
            stop: Arc::new(AtomicBool::new(false)),
        }
    }

    fn sink(&self) -> Tap<M> {
        Tap(self.mail.clone())
    }

    /// Begin: connect to Podman.
    pub fn start(&mut self) {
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
            Answer::Act(act) => self.act(act).map(|()| Reply::Unit),
        }
    }

    fn act(&mut self, act: Act) -> Result<(), Fault> {
        match act {
            Act::Start(id) => self.event(&id, Lifecycle::Start),
            Act::Stop(id) => self.event(&id, Lifecycle::Stop),
            Act::OpenTerminal(_) => {
                return Err(Fault::refused(
                    "the service host does not open terminals: that needs a window (#960)",
                ));
            }
            Act::Rebuild(def) => self.create(*def),
        }
        Ok(())
    }

    /// Feed the lifecycle machine one event for one grove and carry out the command.
    fn event(&mut self, id: &GroveId, event: Lifecycle) {
        if let Some(command) = roster::apply(&mut self.groves, id, event) {
            self.carry_out(id, command);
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

    /// Create the grove a record describes (`Rebuild`): its definition is saved first, since a
    /// grove exists from the moment it is asked for.
    fn create(&mut self, def: Definition) {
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
            if let Ok(t) = groves_kernel::step(None, Lifecycle::Create) {
                if let Some(s) = t.state {
                    grove.state = s;
                }
            }
            grove.cancel.store(false, Ordering::Relaxed);
            jobs::create(engine, sink, def, grove.cancel.clone(), false);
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
            Event::Stopped(id, result) => {
                self.pending = self.pending.saturating_sub(1);
                if let Err(e) = result {
                    tracing::warn!("could not stop {id}: {e}");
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
                self.default = groves_engine::load_default(&engine.paths)
                    .and_then(|id| GroveId::parse(&id).ok());
                self.engine = Some(engine.clone());
                if !self.stop.load(Ordering::Relaxed) {
                    jobs::watch_events(engine.clone(), self.sink(), self.stop.clone());
                }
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
                    &sink,
                );
                self.known = true;
                self.refreshing = false;
                self.retry_at = None;
                if std::mem::take(&mut self.refresh_again) {
                    self.changed();
                }
            }
            Outcome::Snapshot(Err(e)) => {
                // Podman went away or answered wrongly. The rows stay as last known, and it is
                // asked again; nothing is decided from what could not be read.
                tracing::warn!("could not read Podman's state: {e}");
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
            Outcome::Updates(id, n) => {
                if let Some(g) = self.groves.iter_mut().find(|g| g.def.id == id) {
                    g.updates = n.map(|n| (n, now));
                }
            }
            Outcome::Started(id, result) => {
                self.pending = self.pending.saturating_sub(1);
                if let Err(e) = result {
                    self.event(&id, Lifecycle::Failed(Cause(e)));
                }
                self.changed();
            }
            Outcome::Progress(id, a, b) => {
                if let Some(g) = self.groves.iter_mut().find(|g| g.def.id == id) {
                    g.progress = Some((a, b));
                }
            }
            Outcome::CreateDone(id, result) => self.created(&id, result),
            Outcome::Toast(words) => tracing::info!("{words}"),
            // Presentation, or jobs this host does not order yet.
            _ => {}
        }
    }

    fn created(&mut self, id: &GroveId, result: Result<(), String>) {
        match result {
            Ok(()) => {
                self.event(id, Lifecycle::Created);
                if let Some(g) = self.groves.iter_mut().find(|g| &g.def.id == id) {
                    g.progress = None;
                    g.updates = None;
                }
            }
            Err(e) if e == "cancelled" => {
                self.event(id, Lifecycle::Cancelled);
                if let Some(engine) = self.engine.clone() {
                    jobs::save(engine, roster::defs_to_save(&self.groves), self.sink());
                }
            }
            Err(e) => {
                self.event(id, Lifecycle::Failed(Cause(e)));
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
            jobs::refresh(engine, self.sink());
        }
    }

    /// The loop's clock ticked: retry what is waiting, and say whether the host should end.
    pub fn tick(&mut self, now: Instant) -> Option<Exit> {
        if self.working() {
            self.last_activity = now;
        }
        if self.retry_at.is_some_and(|at| at <= now) {
            self.retry_at = None;
            if !self.admitting {
                // Draining: nothing new is begun.
            } else if self.engine.is_none() {
                self.start();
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
