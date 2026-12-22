//! A scripted [`Groves`]: the fake every model test uses.
//!
//! It behaves as the interface documents: unknown names are `NotFound`,
//! `Start` and `OpenTerminal` leave a grove running, `Stop` leaves it
//! stopped, and each change is announced to the watchers. A test scripts
//! faults with [`FakeGroves::fail_next`].

use crate::definition::Definition;
use crate::jobs::{
    Admission, Board, CancelRefusal, Finished, JobHandle, Kind, Operation, Outcome, Pin, Readiness,
    Revision, Revisions, Selection, Snapshot, SnapshotRow,
};
use crate::port::{
    Change, ContainerCgroup, GroveInfo, GroveJobs, GroveRecords, GroveResources, GroveState,
    Groves, MilliCores, PortError, Resources, Row, Subscription,
};
use crate::record::{rebuild, record_of, Record, RecordError};
use groves_kernel::GroveId;
use groves_kernel::GroveName;
use std::cell::RefCell;
use std::num::NonZeroU64;
use std::path::PathBuf;
use std::rc::Rc;

type Watcher = Rc<dyn Fn(&Change)>;
type ResourceWatcher = Rc<dyn Fn(&Resources)>;

/// A request the fake received, in the order it arrived.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// `start`
    Start(GroveName),
    /// `stop`
    Stop(GroveName),
    /// `open_terminal`
    OpenTerminal(GroveName),
}

#[derive(Default)]
struct Inner {
    unavailable: bool,
    requests: Vec<Request>,
    groves: Vec<GroveInfo>,
    fail_next: Option<PortError>,
    terminals: Vec<GroveName>,
    watchers: Vec<(u64, Watcher)>,
    next_id: u64,
    definitions: Vec<Definition>,
    left_out: Vec<String>,
    /// Scripted limits: a grove not listed has none.
    limits: Vec<(GroveName, Option<MilliCores>, Option<NonZeroU64>)>,
    resource_watchers: Vec<(u64, ResourceWatcher)>,
    model: Option<Model>,
    root: PathBuf,
}

/// How a started or stopped container ends up, as scripted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// The engine does what was asked.
    Works,
    /// The engine acknowledges and nothing changes: a fresh reading will not find it so.
    Acknowledged,
    /// The engine fails with these words.
    Fails(String),
    /// The request was sent and its answer never came (a hung-up connection): the outcome is
    /// unknown, and nothing discharges it until a successor owner reads the world.
    Interrupted,
}

struct Pending {
    serial: u64,
    operation: Operation,
    name: GroveName,
}

type ChangeWatcher = Rc<dyn Fn(Revision)>;

/// The service as the jobs contract describes it, scripted: the same [`Board`] and
/// [`Revisions`] the real host uses, with the effects held, released or failed by the test.
struct Model {
    board: Board,
    revisions: Revisions,
    readiness: Readiness,
    defaults: Option<GroveName>,
    pins: Vec<(GroveName, Pin)>,
    pending: Vec<Pending>,
    /// Groves whose last effect ended unknown: they admit nothing.
    uncertain: Vec<GroveName>,
    hold: bool,
    effect: Effect,
    next_pin: u64,
    watchers: Vec<(u64, ChangeWatcher)>,
    /// Time since the scripted owner began: it moves only when the test says.
    clock: std::time::Duration,
}

/// The fake. Cloning shares the script.
#[derive(Clone, Default)]
pub struct FakeGroves {
    inner: Rc<RefCell<Inner>>,
}

struct Guard {
    id: u64,
    inner: Rc<RefCell<Inner>>,
}

impl Drop for Guard {
    fn drop(&mut self) {
        self.inner
            .borrow_mut()
            .watchers
            .retain(|(i, _)| *i != self.id);
    }
}

struct ResourceGuard {
    id: u64,
    inner: Rc<RefCell<Inner>>,
}

impl Drop for ResourceGuard {
    fn drop(&mut self) {
        self.inner
            .borrow_mut()
            .resource_watchers
            .retain(|(i, _)| *i != self.id);
    }
}

/// The cgroup the fake gives a grove while it runs.
fn fake_cgroup(name: &GroveName) -> Option<ContainerCgroup> {
    ContainerCgroup::parse(&format!(
        "/user.slice/user-1000.slice/user@1000.service/user.slice/libpod-{name}.scope"
    ))
    .ok()
}

impl FakeGroves {
    /// A fake with these groves, homes under `groves_root`. A row that is
    /// not a valid grove is skipped: a script cannot be malformed.
    #[must_use]
    pub fn new(groves_root: impl Into<PathBuf>, rows: &[Row]) -> Self {
        let root: PathBuf = groves_root.into();
        let groves = rows
            .iter()
            .filter_map(|r| GroveInfo::from_row(r, &root).ok())
            .collect();
        Self {
            inner: Rc::new(RefCell::new(Inner {
                groves,
                root,
                ..Inner::default()
            })),
        }
    }

    /// Script the definitions Home backup sees (what `definitions` returns and `rebuild` checks
    /// names against), and the paths it is asked to leave out.
    #[must_use]
    pub fn with_definitions(self, definitions: Vec<Definition>, left_out: Vec<String>) -> Self {
        {
            let mut inner = self.inner.borrow_mut();
            inner.definitions = definitions;
            inner.left_out = left_out;
        }
        self
    }

    /// The definitions now, including those a rebuild added.
    #[must_use]
    pub fn definitions_now(&self) -> Vec<Definition> {
        self.inner.borrow().definitions.clone()
    }

    /// A fake whose service is not there: every call fails with
    /// [`PortError::Unavailable`].
    #[must_use]
    pub fn unavailable() -> Self {
        let fake = Self::default();
        fake.inner.borrow_mut().unavailable = true;
        fake
    }

    /// Every start, stop and open-terminal request received, in order,
    /// including those that failed.
    #[must_use]
    pub fn requests(&self) -> Vec<Request> {
        self.inner.borrow().requests.clone()
    }

    /// Make the next call fail with this error.
    pub fn fail_next(&self, error: PortError) {
        self.inner.borrow_mut().fail_next = Some(error);
    }

    /// The groves a terminal was opened in, in order.
    #[must_use]
    pub fn terminals_opened(&self) -> Vec<GroveName> {
        self.inner.borrow().terminals.clone()
    }

    /// Script a change as the service would announce it.
    pub fn set_state(&self, name: &GroveName, state: GroveState, updates: Option<u32>) {
        let before = self.row(name);
        let change = {
            let mut inner = self.inner.borrow_mut();
            let Some(g) = inner.groves.iter_mut().find(|g| &g.name == name) else {
                return;
            };
            g.state = state.clone();
            g.updates = updates;
            Change::Changed {
                name: name.clone(),
                state,
                updates,
            }
        };
        self.announce(&change);
        self.announce_resources_if_changed(before);
    }

    /// Script a grove's limits (the Limits sheet): `None` is no limit. Announced when it changes.
    pub fn set_limits(
        &self,
        name: &GroveName,
        cpu_limit: Option<MilliCores>,
        memory_limit: Option<NonZeroU64>,
    ) {
        let before = self.row(name);
        {
            let mut inner = self.inner.borrow_mut();
            inner.limits.retain(|(n, _, _)| n != name);
            inner.limits.push((name.clone(), cpu_limit, memory_limit));
        }
        self.announce_resources_if_changed(before);
    }

    /// The row `Resources` gives for a grove now: a cgroup while its container runs.
    fn row(&self, name: &GroveName) -> Option<Resources> {
        let inner = self.inner.borrow();
        let g = inner.groves.iter().find(|g| &g.name == name)?;
        let (cpu_limit, memory_limit) = inner
            .limits
            .iter()
            .find(|(n, _, _)| n == name)
            .map_or((None, None), |(_, c, m)| (*c, *m));
        let runs = matches!(g.state, GroveState::Running | GroveState::Updating);
        Some(Resources {
            name: name.clone(),
            cgroup: if runs { fake_cgroup(name) } else { None },
            cpu_limit,
            memory_limit,
        })
    }

    fn announce_resources_if_changed(&self, before: Option<Resources>) {
        let Some(name) = before.as_ref().map(|r| r.name.clone()) else {
            return;
        };
        let after = self.row(&name);
        if let Some(after) = after.filter(|a| Some(a) != before.as_ref()) {
            let watchers: Vec<ResourceWatcher> = self
                .inner
                .borrow()
                .resource_watchers
                .iter()
                .map(|(_, w)| Rc::clone(w))
                .collect();
            for w in watchers {
                w(&after);
            }
        }
    }

    /// Script a grove's removal.
    pub fn remove(&self, name: &GroveName) {
        self.inner.borrow_mut().groves.retain(|g| &g.name != name);
        self.announce(&Change::Removed(name.clone()));
    }

    fn announce(&self, change: &Change) {
        let watchers: Vec<Watcher> = self
            .inner
            .borrow()
            .watchers
            .iter()
            .map(|(_, w)| Rc::clone(w))
            .collect();
        for w in watchers {
            w(change);
        }
    }

    fn take_failure(&self) -> Result<(), PortError> {
        if self.inner.borrow().unavailable {
            return Err(PortError::Unavailable(
                "the scripted service is absent".to_owned(),
            ));
        }
        self.inner.borrow_mut().fail_next.take().map_or(Ok(()), Err)
    }

    fn require(&self, name: &GroveName) -> Result<(), PortError> {
        self.take_failure()?;
        if self.inner.borrow().groves.iter().any(|g| &g.name == name) {
            Ok(())
        } else {
            Err(PortError::NotFound(name.as_str().to_owned()))
        }
    }
}

impl Groves for FakeGroves {
    fn list(&self) -> Result<Vec<GroveInfo>, PortError> {
        self.take_failure()?;
        Ok(self.inner.borrow().groves.clone())
    }

    fn start(&self, name: &GroveName) -> Result<(), PortError> {
        self.inner
            .borrow_mut()
            .requests
            .push(Request::Start(name.clone()));
        self.require(name)?;
        self.set_state(name, GroveState::Running, None);
        Ok(())
    }

    fn stop(&self, name: &GroveName) -> Result<(), PortError> {
        self.inner
            .borrow_mut()
            .requests
            .push(Request::Stop(name.clone()));
        self.require(name)?;
        self.set_state(name, GroveState::Stopped, None);
        Ok(())
    }

    fn open_terminal(&self, name: &GroveName) -> Result<(), PortError> {
        self.inner
            .borrow_mut()
            .requests
            .push(Request::OpenTerminal(name.clone()));
        self.require(name)?;
        self.set_state(name, GroveState::Running, None);
        self.inner.borrow_mut().terminals.push(name.clone());
        Ok(())
    }

    fn watch(&self, on_change: Box<dyn Fn(&Change)>) -> Subscription {
        let id = {
            let mut inner = self.inner.borrow_mut();
            inner.next_id = inner.next_id.wrapping_add(1);
            let id = inner.next_id;
            inner.watchers.push((id, Rc::from(on_change)));
            id
        };
        Box::new(Guard {
            id,
            inner: Rc::clone(&self.inner),
        })
    }
}

impl GroveRecords for FakeGroves {
    fn definitions(&self) -> Result<Vec<Record>, PortError> {
        self.take_failure()?;
        Ok(self
            .inner
            .borrow()
            .definitions
            .iter()
            .filter_map(record_of)
            .collect())
    }

    fn leave_out(&self) -> Result<Vec<String>, PortError> {
        self.take_failure()?;
        Ok(self.inner.borrow().left_out.clone())
    }

    fn rebuild(&self, record: &Record) -> Result<(), PortError> {
        self.take_failure()?;
        let (existing, n) = {
            let mut inner = self.inner.borrow_mut();
            inner.next_id = inner.next_id.wrapping_add(1);
            (inner.definitions.clone(), inner.next_id)
        };
        let fresh = GroveId::parse(&format!("{:032x}", u128::from(n) | (1 << 100)))
            .map_err(|e| PortError::Refused(e.to_string()))?;
        match rebuild(record, &existing, fresh) {
            Ok(def) => {
                self.inner.borrow_mut().definitions.push(def);
                Ok(())
            }
            Err(RecordError::Refused(groves_kernel::rebuild::Refusal::NameTaken)) => {
                Err(PortError::NameTaken(record.name.clone()))
            }
            Err(e) => Err(PortError::Refused(e.to_string())),
        }
    }
}

impl GroveResources for FakeGroves {
    fn resources(&self) -> Result<Vec<Resources>, PortError> {
        self.take_failure()?;
        let names: Vec<GroveName> = self
            .inner
            .borrow()
            .groves
            .iter()
            .map(|g| g.name.clone())
            .collect();
        Ok(names.iter().filter_map(|n| self.row(n)).collect())
    }

    fn watch_resources(&self, on_change: Box<dyn Fn(&Resources)>) -> Subscription {
        let id = {
            let mut inner = self.inner.borrow_mut();
            inner.next_id = inner.next_id.wrapping_add(1);
            let id = inner.next_id;
            inner.resource_watchers.push((id, Rc::from(on_change)));
            id
        };
        Box::new(ResourceGuard {
            id,
            inner: Rc::clone(&self.inner),
        })
    }
}

// The jobs contract (#958): the fake is the service's model, driven by the test.

struct ModelGuard {
    id: u64,
    inner: Rc<RefCell<Inner>>,
}

impl Drop for ModelGuard {
    fn drop(&mut self) {
        let mut inner = self.inner.borrow_mut();
        if let Some(m) = inner.model.as_mut() {
            m.watchers.retain(|(i, _)| *i != self.id);
        }
    }
}

fn hex_pad(n: u64, width: usize) -> String {
    format!("{n:0width$x}")
}

impl FakeGroves {
    fn with_model<T>(&self, f: impl FnOnce(&mut Model) -> T) -> T {
        let mut inner = self.inner.borrow_mut();
        let model = inner.model.get_or_insert_with(|| Model {
            board: Board::new(1),
            revisions: Revisions::new(),
            readiness: Readiness::Ready,
            defaults: None,
            pins: Vec::new(),
            pending: Vec::new(),
            uncertain: Vec::new(),
            hold: false,
            effect: Effect::Works,
            next_pin: 0,
            watchers: Vec::new(),
            clock: std::time::Duration::ZERO,
        });
        f(model)
    }

    /// The owner's epoch of the scripted service: a restart is a new one with no jobs.
    pub fn restart(&self, epoch: u64) {
        self.with_model(|m| {
            m.board = Board::new(epoch);
            m.pending.clear();
            m.uncertain.clear();
            m.effect = Effect::Works;
            m.revisions = Revisions::new();
        });
        self.changed();
    }

    /// Script the service's readiness (cold, failed, ready).
    pub fn set_readiness(&self, readiness: Readiness) {
        self.with_model(|m| m.readiness = readiness);
        self.changed();
    }

    /// Hold every job's effect until [`FakeGroves::release_jobs`].
    pub fn hold_jobs(&self, hold: bool) {
        self.with_model(|m| m.hold = hold);
    }

    /// How the next effects end.
    pub fn script_effect(&self, effect: Effect) {
        self.with_model(|m| m.effect = effect);
    }

    /// Let every held effect end, as scripted.
    pub fn release_jobs(&self) {
        let pending = self.with_model(|m| std::mem::take(&mut m.pending));
        for p in pending {
            self.complete(&p);
        }
        self.changed();
    }

    /// Drop the records of finished jobs, as the idle interval does.
    pub fn expire_records(&self) {
        self.with_model(|m| {
            m.clock = m.clock.saturating_add(std::time::Duration::from_secs(3600));
            m.board.expire(m.clock, std::time::Duration::ZERO);
        });
        self.changed();
    }

    /// The grove's container was made again under the same name: its identity changes.
    pub fn replace_container(&self, name: &GroveName) {
        self.with_model(|m| {
            m.next_pin = m.next_pin.saturating_add(1);
            let n = m.next_pin;
            if let Some((_, pin)) = m.pins.iter_mut().find(|(k, _)| k == name) {
                pin.container = hex_pad(n.saturating_add(1 << 40), 64);
            }
        });
        self.changed();
    }

    fn pin_of(&self, name: &GroveName) -> Pin {
        self.with_model(|m| {
            if let Some((_, pin)) = m.pins.iter().find(|(k, _)| k == name) {
                return pin.clone();
            }
            m.next_pin = m.next_pin.saturating_add(1);
            let pin = Pin {
                grove: Some(hex_pad(m.next_pin, 32)),
                container: hex_pad(m.next_pin, 64),
            };
            m.pins.push((name.clone(), pin.clone()));
            pin
        })
    }

    fn build(&self) -> Snapshot {
        let groves = self.inner.borrow().groves.clone();
        let (ready, defaults) = self.with_model(|m| (m.readiness.clone(), m.defaults.clone()));
        let rows = if ready == Readiness::Ready {
            groves
                .iter()
                .map(|g| SnapshotRow {
                    name: g.name.clone(),
                    image: String::new(),
                    state: g.state.clone(),
                    updates: g.updates,
                    is_default: defaults.as_ref() == Some(&g.name),
                    kind: Kind::Managed,
                    pin: Some(self.pin_of(&g.name)),
                })
                .collect()
        } else {
            Vec::new()
        };
        self.with_model(|m| Snapshot {
            epoch: m.board.epoch(),
            revision: Revision(0),
            readiness: ready,
            rows,
            jobs: m.board.views(),
            finished: m.board.outcomes(),
        })
    }

    /// Number the current content, and tell the watchers when the number moved.
    fn changed(&self) -> Snapshot {
        let built = self.build();
        let (snapshot, before, watchers) = self.with_model(|m| {
            let before = m.revisions.current();
            let numbered = m.revisions.observe(built);
            let watchers: Vec<ChangeWatcher> =
                m.watchers.iter().map(|(_, w)| Rc::clone(w)).collect();
            (numbered, before, watchers)
        });
        if snapshot.revision != before {
            for w in watchers {
                w(snapshot.revision);
            }
        }
        snapshot
    }

    fn complete(&self, p: &Pending) {
        let effect = self.with_model(|m| m.effect.clone());
        let cancelled = self.with_model(|m| {
            m.board
                .views()
                .iter()
                .any(|v| v.serial == p.serial && v.cancel_requested)
        });
        let failure = |step: &str, code: &str, message: &str| Outcome::Failure {
            step: step.to_owned(),
            code: code.to_owned(),
            message: message.to_owned(),
        };
        let (want, step) = match p.operation {
            Operation::Start => (GroveState::Running, "start"),
            Operation::Stop => (GroveState::Stopped, "stop"),
            Operation::Create | Operation::Other(_) => (GroveState::Running, "create"),
        };
        let outcome = if cancelled && p.operation == Operation::Create {
            Outcome::Cancelled
        } else {
            match effect {
                Effect::Fails(why) => failure(step, "engine", &why),
                Effect::Interrupted => {
                    self.with_model(|m| m.uncertain.push(p.name.clone()));
                    failure(step, "unknown", "the outcome could not be told")
                }
                Effect::Acknowledged if p.operation == Operation::Stop => {
                    failure("verify", "not-observed", "not observed")
                }
                Effect::Acknowledged => failure(step, "engine", "not running"),
                Effect::Works => {
                    if p.operation == Operation::Create {
                        self.insert(&p.name);
                    }
                    self.set_state(&p.name, want, None);
                    Outcome::Success
                }
            }
        };
        self.with_model(|m| m.board.finish(p.serial, outcome, m.clock));
    }

    fn insert(&self, name: &GroveName) {
        let row = Row {
            name: name.as_str().to_owned(),
            image: String::new(),
            state: "stopped".to_owned(),
            updates: -1,
            is_default: false,
        };
        let root = self.inner.borrow().root.clone();
        if let Ok(info) = GroveInfo::from_row(&row, &root) {
            self.inner.borrow_mut().groves.push(info);
            self.announce(&Change::Changed {
                name: name.clone(),
                state: GroveState::Stopped,
                updates: None,
            });
        }
    }

    fn job_gate(&self) -> Result<(), PortError> {
        self.take_failure()?;
        if self.with_model(|m| m.readiness.clone()) == Readiness::Ready {
            Ok(())
        } else {
            Err(PortError::Unavailable("Groves has not read Podman".into()))
        }
    }

    fn selected(&self, target: &Selection) -> Result<(), PortError> {
        self.job_gate()?;
        if !self
            .inner
            .borrow()
            .groves
            .iter()
            .any(|g| g.name == target.name)
        {
            return Err(PortError::NotFound(target.name.as_str().to_owned()));
        }
        if self.with_model(|m| m.uncertain.contains(&target.name)) {
            return Err(PortError::Unavailable(
                "the last job for this grove ended unknown".into(),
            ));
        }
        if let Some(expect) = &target.expect {
            if self.pin_of(&target.name) != *expect {
                return Err(PortError::Refused(
                    "the grove was replaced since it was selected".into(),
                ));
            }
        }
        Ok(())
    }

    fn admit(
        &self,
        operation: Operation,
        name: &GroveName,
        cancellable: bool,
    ) -> Result<JobHandle, PortError> {
        let admission = self.with_model(|m| {
            m.board
                .admit(operation.clone(), name, name.as_str(), cancellable)
        });
        let handle = match admission {
            Some(Admission::New(h)) => {
                let hold = self.with_model(|m| {
                    m.pending.push(Pending {
                        serial: h.serial,
                        operation,
                        name: name.clone(),
                    });
                    m.hold
                });
                if !hold {
                    self.release_jobs();
                }
                h
            }
            Some(Admission::Joined(h)) => h,
            Some(Admission::Busy(_)) => {
                return Err(PortError::Refused(
                    "the grove is busy with other work".into(),
                ))
            }
            None => return Err(PortError::Refused("no more jobs can be numbered".into())),
        };
        self.changed();
        Ok(handle)
    }
}

impl GroveJobs for FakeGroves {
    fn snapshot(&self) -> Result<Snapshot, PortError> {
        self.take_failure()?;
        Ok(self.changed())
    }

    fn start_job(&self, target: &Selection) -> Result<JobHandle, PortError> {
        self.selected(target)?;
        self.admit(Operation::Start, &target.name, false)
    }

    fn stop_job(&self, target: &Selection) -> Result<JobHandle, PortError> {
        self.selected(target)?;
        self.admit(Operation::Stop, &target.name, false)
    }

    fn create_curated(&self, name: &GroveName, key: &str) -> Result<JobHandle, PortError> {
        self.job_gate()?;
        if crate::curated::by_key(key).is_none() {
            return Err(PortError::Refused(format!("{key} is not a catalogue key")));
        }
        if self.inner.borrow().groves.iter().any(|g| &g.name == name) {
            return Err(PortError::NameTaken(name.as_str().to_owned()));
        }
        self.admit(Operation::Create, name, true)
    }

    fn cancel(&self, job: &JobHandle) -> Result<(), PortError> {
        self.take_failure()?;
        let result = self.with_model(|m| {
            if job.epoch != m.board.epoch() {
                return Err(PortError::NotFound("no such job".into()));
            }
            m.board.request_cancel(job.serial).map_err(|e| match e {
                CancelRefusal::Unknown => PortError::NotFound("no such job".into()),
                CancelRefusal::TooLate => PortError::Refused("the job ended already".into()),
                CancelRefusal::NotCancellable => {
                    PortError::Refused("this job cannot be cancelled".into())
                }
            })
        });
        self.changed();
        result
    }

    fn set_default(&self, target: Option<&Selection>) -> Result<(), PortError> {
        let name = match target {
            Some(t) => {
                self.selected(t)?;
                Some(t.name.clone())
            }
            None => {
                self.job_gate()?;
                None
            }
        };
        self.with_model(|m| m.defaults = name);
        self.changed();
        Ok(())
    }

    fn watch_changes(&self, on_change: Box<dyn Fn(Revision)>) -> Subscription {
        let id = {
            let mut inner = self.inner.borrow_mut();
            inner.next_id = inner.next_id.wrapping_add(1);
            inner.next_id
        };
        self.with_model(|m| m.watchers.push((id, Rc::from(on_change))));
        Box::new(ModelGuard {
            id,
            inner: Rc::clone(&self.inner),
        })
    }
}

/// A finished record, for a test that wants it by serial.
#[must_use]
pub fn record_of_job(s: &Snapshot, handle: &JobHandle) -> Option<Finished> {
    (s.epoch == handle.epoch)
        .then(|| s.outcome(handle.serial).cloned())
        .flatten()
}
