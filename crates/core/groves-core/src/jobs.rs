//! The jobs contract of `dev.alderlinux.Groves1` version 4 (#958, RFC "one lifecycle writer").
//!
//! Plain data and rules with no IO, shared by the service host, the client, the fake and the
//! tests, so none of them can read the contract differently:
//!
//! * [`Snapshot`]: one revision of the service's state, with its [`Readiness`], rows, active
//!   [`JobView`]s and recent [`Finished`] records. `Starting` is not `Ready` with no rows, and
//!   `Failed` is not the absence of a service: only a ready snapshot says a grove is missing.
//! * [`wire`]: the same data as the bus carries it, in one place, for both ends.
//! * [`Board`]: the service's table of jobs. Serials are never reused in an owner's life and a
//!   job's record outlives it only for a while; every change is visible in the next snapshot.
//! * [`Revisions`]: the number a snapshot carries advances whenever anything a snapshot says
//!   changes, a job's progress or cancellation request among it, even when no row does.
//! * [`Tracker`] and [`View`]: the client's side. A reply is matched to the owner epoch and serial
//!   it was issued for, a stale snapshot is dropped, an expired record or a new owner is
//!   "unknown" and never "success", and a deadline is "still running", never "done".
//! * [`wait`]: a bounded wait for one job, over any [`crate::port::GroveJobs`].

use crate::port::GroveState;
use groves_kernel::GroveName;
use std::time::Duration;

/// The first interface version that has `Snapshot`, the job methods and `Changed`.
pub const SINCE: u32 = 4;
/// How long one call may take.
pub const CALL: Duration = Duration::from_secs(5);
/// How long a cold service may take to reach Podman before a waiter says "still starting".
pub const COLD: Duration = Duration::from_secs(45);
/// How long a management job may run before a waiter says "still running".
pub const JOB: Duration = Duration::from_secs(60 * 60);

/// A snapshot's number: it advances with every change a snapshot can show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Revision(pub u64);

/// A job as a client holds it: the owner it was issued by and the serial that owner gave it. Two
/// owners may use the same serial; only both numbers name a job.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct JobHandle {
    /// The owner's epoch: the runtime lock's holder number.
    pub epoch: u64,
    /// The owner's serial for it, never used twice in that epoch.
    pub serial: u64,
}

/// Whether the service has read the world.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Readiness {
    /// Cold: Podman has not been reached or read yet. The rows are not known.
    Starting,
    /// Podman has been read: the rows, empty or not, are the truth.
    Ready,
    /// Podman could not be reached, with the diagnosis in words.
    Failed(String),
    /// A word a later version added; it is not acted on.
    Other(String),
}

impl Readiness {
    fn word(&self) -> (&str, &str) {
        match self {
            Self::Starting => ("starting", ""),
            Self::Ready => ("ready", ""),
            Self::Failed(cause) => ("failed", cause),
            Self::Other(w) => (w, ""),
        }
    }

    fn parse(word: &str, cause: &str) -> Self {
        match word {
            "starting" => Self::Starting,
            "ready" => Self::Ready,
            "failed" => Self::Failed(cause.to_owned()),
            other => Self::Other(other.to_owned()),
        }
    }
}

/// What a client may conclude from a snapshot, or from failing to get one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Availability {
    /// No snapshot could be had: the service is absent, too old, or failed to reach Podman.
    Unavailable(String),
    /// The service is there and has not read Podman yet.
    Cold,
    /// Read, and there is no grove.
    ReadyEmpty,
    /// Read, and there are groves.
    ReadyWithData,
    /// A readiness a later version added: nothing may be concluded.
    Unknown(String),
}

/// What kind of grove a row is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A grove Groves made.
    Managed,
    /// A Distrobox box Groves took over as it is.
    Adopted,
    /// A word a later version added.
    Other(String),
}

impl Kind {
    /// The word of the wire.
    #[must_use]
    pub fn word(&self) -> &str {
        match self {
            Self::Managed => "managed",
            Self::Adopted => "adopted",
            Self::Other(w) => w,
        }
    }

    fn parse(word: &str) -> Self {
        match word {
            "managed" => Self::Managed,
            "adopted" => Self::Adopted,
            other => Self::Other(other.to_owned()),
        }
    }
}

/// The identity a request is pinned to: for a managed grove its `GroveId` and the full id of its
/// container, for an adopted box only the container. It is the text of the `--expect` argument
/// of the shared Terminal door (`GROVE_ID:CONTAINER_ID`, `adopted:CONTAINER_ID`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pin {
    /// The grove's identity; `None` for an adopted box.
    pub grove: Option<String>,
    /// The container's 64 hex digits.
    pub container: String,
}

fn hex_of(text: &str, len: usize) -> bool {
    text.len() == len && text.bytes().all(|b| b.is_ascii_hexdigit())
}

impl Pin {
    /// Read `GROVE_ID:CONTAINER_ID` or `adopted:CONTAINER_ID`; nothing else.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let (grove, container) = text.split_once(':')?;
        if !hex_of(container, 64) {
            return None;
        }
        match grove {
            "adopted" => Some(Self {
                grove: None,
                container: container.to_owned(),
            }),
            id if hex_of(id, 32) => Some(Self {
                grove: Some(id.to_owned()),
                container: container.to_owned(),
            }),
            _ => None,
        }
    }

    /// The text of the pin.
    #[must_use]
    pub fn text(&self) -> String {
        format!(
            "{}:{}",
            self.grove.as_deref().unwrap_or("adopted"),
            self.container
        )
    }
}

/// What a request is about: a name, selected once from a ready snapshot, and the identity it had
/// then. A name alone (`expect` is `None`) selects now; with a pin, a grove made again under the
/// same name is refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    /// The grove's name.
    pub name: GroveName,
    /// What it was when selected.
    pub expect: Option<Pin>,
}

/// One grove in a snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnapshotRow {
    /// The name.
    pub name: GroveName,
    /// The image reference it was made from.
    pub image: String,
    /// The observed state.
    pub state: GroveState,
    /// Packages with updates waiting; `None` when not checked.
    pub updates: Option<u32>,
    /// Whether new terminal tabs open in it.
    pub is_default: bool,
    /// Managed or adopted.
    pub kind: Kind,
    /// Its identity now, when it has a container.
    pub pin: Option<Pin>,
}

/// What a job does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Operation {
    /// Start a grove and observe it running.
    Start,
    /// Stop a grove and observe it stopped.
    Stop,
    /// Make a grove from a catalogue key and observe it made.
    Create,
    /// A word a later version added.
    Other(String),
}

impl Operation {
    /// The word of the wire.
    #[must_use]
    pub fn word(&self) -> &str {
        match self {
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Create => "create",
            Self::Other(w) => w,
        }
    }

    fn parse(word: &str) -> Self {
        match word {
            "start" => Self::Start,
            "stop" => Self::Stop,
            "create" => Self::Create,
            other => Self::Other(other.to_owned()),
        }
    }
}

/// Where an active job is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Phase {
    /// The effect is being carried out.
    Running,
    /// The effect ended; a fresh reading of Podman has not yet confirmed it.
    Verifying,
    /// Cancellation was asked for and has not yet taken effect.
    Cancelling,
    /// A word a later version added.
    Other(String),
}

impl Phase {
    fn word(&self) -> &str {
        match self {
            Self::Running => "running",
            Self::Verifying => "verifying",
            Self::Cancelling => "cancelling",
            Self::Other(w) => w,
        }
    }

    fn parse(word: &str) -> Self {
        match word {
            "running" => Self::Running,
            "verifying" => Self::Verifying,
            "cancelling" => Self::Cancelling,
            other => Self::Other(other.to_owned()),
        }
    }
}

/// An active job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobView {
    /// Its serial in this owner's life.
    pub serial: u64,
    /// What it does.
    pub operation: Operation,
    /// The grove it is about.
    pub target: GroveName,
    /// Where it is.
    pub phase: Phase,
    /// The step in words ("Downloading alpine").
    pub step: String,
    /// What the step is doing now, in words.
    pub detail: String,
    /// Steps measured so far; never a percentage.
    pub done: u64,
    /// The total, when it is known.
    pub total: Option<u64>,
    /// Whether a cancellation request can still take effect.
    pub cancellable: bool,
    /// Whether one was made.
    pub cancel_requested: bool,
}

/// How a job ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The effect was observed: running for a start, stopped for a stop, made for a create.
    Success,
    /// It failed, or its outcome could not be told. `code` is stable: `engine`, `not-observed`,
    /// `replaced`, `unknown`, `store`.
    Failure {
        /// The step that failed.
        step: String,
        /// The stable cause.
        code: String,
        /// The words, safe to show.
        message: String,
    },
    /// Cancelled, and its own partial work cleaned up.
    Cancelled,
    /// A word a later version added.
    Other(String),
}

/// A finished job's record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finished {
    /// The serial.
    pub serial: u64,
    /// What it did.
    pub operation: Operation,
    /// The grove.
    pub target: GroveName,
    /// How it ended.
    pub outcome: Outcome,
}

/// One revision of the service's state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    /// The owner's epoch; a different one is a different owner.
    pub epoch: u64,
    /// The revision.
    pub revision: Revision,
    /// Whether Podman has been read.
    pub readiness: Readiness,
    /// Every grove, in order. Meaningful only when [`Readiness::Ready`].
    pub rows: Vec<SnapshotRow>,
    /// Active jobs.
    pub jobs: Vec<JobView>,
    /// Recent outcomes.
    pub finished: Vec<Finished>,
}

impl Snapshot {
    /// What may be concluded from this snapshot.
    #[must_use]
    pub fn availability(&self) -> Availability {
        match &self.readiness {
            Readiness::Starting => Availability::Cold,
            Readiness::Failed(cause) => Availability::Unavailable(cause.clone()),
            Readiness::Other(w) => Availability::Unknown(w.clone()),
            Readiness::Ready if self.rows.is_empty() => Availability::ReadyEmpty,
            Readiness::Ready => Availability::ReadyWithData,
        }
    }

    /// The row with this name, in a ready snapshot only: a name is never missing from one that is
    /// not ready.
    #[must_use]
    pub fn row(&self, name: &GroveName) -> Option<&SnapshotRow> {
        if self.readiness != Readiness::Ready {
            return None;
        }
        self.rows.iter().find(|r| &r.name == name)
    }

    /// The active job with this serial.
    #[must_use]
    pub fn job(&self, serial: u64) -> Option<&JobView> {
        self.jobs.iter().find(|j| j.serial == serial)
    }

    /// The record of the finished job with this serial.
    #[must_use]
    pub fn outcome(&self, serial: u64) -> Option<&Finished> {
        self.finished.iter().find(|f| f.serial == serial)
    }
}

/// The wire form of the contract: the tuples `Snapshot`, the job methods and `Changed` carry.
pub mod wire {
    use super::{
        Finished, GroveName, GroveState, JobView, Kind, Operation, Outcome, Phase, Pin, Readiness,
        Revision, Snapshot, SnapshotRow,
    };
    use crate::port::PortError;

    /// `(sssibss)`: name, image, state, updates (-1 when unknown), default, kind, pin text.
    pub type RowWire = (String, String, String, i32, bool, String, String);
    /// `(tsssssttbb)`: serial, operation, target, phase, step, detail, done, total (0 unknown),
    /// cancellable, cancel requested.
    pub type JobWire = (
        u64,
        String,
        String,
        String,
        String,
        String,
        u64,
        u64,
        bool,
        bool,
    );
    /// `(tssssss)`: serial, operation, target, result, step, code, message.
    pub type FinishedWire = (u64, String, String, String, String, String, String);
    /// `(ttssa(sssibss)a(tsssssttbb)a(tssssss))`: epoch, revision, readiness, cause, rows, jobs,
    /// finished.
    pub type SnapshotWire = (
        u64,
        u64,
        String,
        String,
        Vec<RowWire>,
        Vec<JobWire>,
        Vec<FinishedWire>,
    );

    /// The tuples of a snapshot.
    #[must_use]
    pub fn encode(s: &Snapshot) -> SnapshotWire {
        let (word, cause) = s.readiness.word();
        (
            s.epoch,
            s.revision.0,
            word.to_owned(),
            cause.to_owned(),
            s.rows
                .iter()
                .map(|r| {
                    (
                        r.name.as_str().to_owned(),
                        r.image.clone(),
                        r.state.word().to_owned(),
                        r.updates
                            .map_or(-1, |n| i32::try_from(n).unwrap_or(i32::MAX)),
                        r.is_default,
                        r.kind.word().to_owned(),
                        r.pin.as_ref().map(Pin::text).unwrap_or_default(),
                    )
                })
                .collect(),
            s.jobs
                .iter()
                .map(|j| {
                    (
                        j.serial,
                        j.operation.word().to_owned(),
                        j.target.as_str().to_owned(),
                        j.phase.word().to_owned(),
                        j.step.clone(),
                        j.detail.clone(),
                        j.done,
                        j.total.unwrap_or(0),
                        j.cancellable,
                        j.cancel_requested,
                    )
                })
                .collect(),
            s.finished
                .iter()
                .map(|f| {
                    let (result, step, code, message) = match &f.outcome {
                        Outcome::Success => ("success", "", "", ""),
                        Outcome::Cancelled => ("cancelled", "", "", ""),
                        Outcome::Failure {
                            step,
                            code,
                            message,
                        } => ("failure", step.as_str(), code.as_str(), message.as_str()),
                        Outcome::Other(w) => (w.as_str(), "", "", ""),
                    };
                    (
                        f.serial,
                        f.operation.word().to_owned(),
                        f.target.as_str().to_owned(),
                        result.to_owned(),
                        step.to_owned(),
                        code.to_owned(),
                        message.to_owned(),
                    )
                })
                .collect(),
        )
    }

    fn name(text: &str) -> Result<GroveName, PortError> {
        GroveName::parse(text)
            .map_err(|e| PortError::Malformed(format!("grove name {text:?}: {e}")))
    }

    /// Read the tuples of a snapshot.
    ///
    /// # Errors
    ///
    /// [`PortError::Malformed`] for a name that is not a grove's or a pin that is not one.
    pub fn decode(w: SnapshotWire) -> Result<Snapshot, PortError> {
        let (epoch, revision, readiness, cause, rows, jobs, finished) = w;
        let rows =
            rows.into_iter()
                .map(|(n, image, state, updates, is_default, kind, pin)| {
                    let pin = if pin.is_empty() {
                        None
                    } else {
                        Some(Pin::parse(&pin).ok_or_else(|| {
                            PortError::Malformed(format!("identity {pin:?} of {n}"))
                        })?)
                    };
                    Ok(SnapshotRow {
                        name: name(&n)?,
                        image,
                        state: GroveState::parse(&state),
                        updates: u32::try_from(updates).ok(),
                        is_default,
                        kind: Kind::parse(&kind),
                        pin,
                    })
                })
                .collect::<Result<Vec<_>, PortError>>()?;
        let jobs = jobs
            .into_iter()
            .map(
                |(serial, op, target, phase, step, detail, done, total, cancellable, asked)| {
                    Ok(JobView {
                        serial,
                        operation: Operation::parse(&op),
                        target: name(&target)?,
                        phase: Phase::parse(&phase),
                        step,
                        detail,
                        done,
                        total: (total != 0).then_some(total),
                        cancellable,
                        cancel_requested: asked,
                    })
                },
            )
            .collect::<Result<Vec<_>, PortError>>()?;
        let finished = finished
            .into_iter()
            .map(|(serial, op, target, result, step, code, message)| {
                Ok(Finished {
                    serial,
                    operation: Operation::parse(&op),
                    target: name(&target)?,
                    outcome: match result.as_str() {
                        "success" => Outcome::Success,
                        "cancelled" => Outcome::Cancelled,
                        "failure" => Outcome::Failure {
                            step,
                            code,
                            message,
                        },
                        _ => Outcome::Other(result),
                    },
                })
            })
            .collect::<Result<Vec<_>, PortError>>()?;
        Ok(Snapshot {
            epoch,
            revision: Revision(revision),
            readiness: Readiness::parse(&readiness, &cause),
            rows,
            jobs,
            finished,
        })
    }
}

/// How the board answers a request for a job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Admission {
    /// A new job.
    New(JobHandle),
    /// The same operation on the same grove is already running: this request joins it.
    Joined(JobHandle),
    /// Another operation on this grove is running; nothing was admitted.
    Busy(JobHandle),
}

/// Why a cancellation was not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CancelRefusal {
    /// No such job in this owner's life, or its record has expired.
    Unknown,
    /// It ended already.
    TooLate,
    /// This kind of job has no safe point to stop at.
    NotCancellable,
}

struct Active {
    view: JobView,
    /// The grove this is about, by identity, so a rename or a replacement cannot rejoin it.
    key: String,
}

/// The service's table of jobs, for one owner. It decides and never acts: the host carries the
/// effects out and reports how they went.
pub struct Board {
    epoch: u64,
    last: u64,
    active: Vec<Active>,
    finished: Vec<(Finished, Duration)>,
}

impl Board {
    /// An empty board for the owner of this epoch.
    #[must_use]
    pub fn new(epoch: u64) -> Self {
        Self {
            epoch,
            last: 0,
            active: Vec::new(),
            finished: Vec::new(),
        }
    }

    /// The owner's epoch.
    #[must_use]
    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    /// Ask for a job of `operation` on the grove `key` (its identity) called `target`.
    /// `None` when serials ran out: nothing more is numbered for this owner.
    pub fn admit(
        &mut self,
        operation: Operation,
        target: &GroveName,
        key: &str,
        cancellable: bool,
    ) -> Option<Admission> {
        if let Some(a) = self.active.iter().find(|a| a.key == key) {
            let handle = JobHandle {
                epoch: self.epoch,
                serial: a.view.serial,
            };
            return Some(if a.view.operation == operation {
                Admission::Joined(handle)
            } else {
                Admission::Busy(handle)
            });
        }
        self.last = self.last.checked_add(1)?;
        self.active.push(Active {
            view: JobView {
                serial: self.last,
                operation,
                target: target.clone(),
                phase: Phase::Running,
                step: String::new(),
                detail: String::new(),
                done: 0,
                total: None,
                cancellable,
                cancel_requested: false,
            },
            key: key.to_owned(),
        });
        Some(Admission::New(JobHandle {
            epoch: self.epoch,
            serial: self.last,
        }))
    }

    fn get(&mut self, serial: u64) -> Option<&mut JobView> {
        self.active
            .iter_mut()
            .map(|a| &mut a.view)
            .find(|v| v.serial == serial)
    }

    /// The serial of the job running for this grove.
    #[must_use]
    pub fn active_for(&self, key: &str) -> Option<u64> {
        self.active
            .iter()
            .find(|a| a.key == key)
            .map(|a| a.view.serial)
    }

    /// The operation of the active job with this serial.
    #[must_use]
    pub fn operation_of(&self, serial: u64) -> Option<Operation> {
        self.active
            .iter()
            .find(|a| a.view.serial == serial)
            .map(|a| a.view.operation.clone())
    }

    /// The grove (by the key it was admitted with) an active job is about.
    #[must_use]
    pub fn key_of(&self, serial: u64) -> Option<&str> {
        self.active
            .iter()
            .find(|a| a.view.serial == serial)
            .map(|a| a.key.as_str())
    }

    /// A step of a job: each new one counts as a measured step.
    pub fn progress(&mut self, serial: u64, step: &str, detail: &str) {
        if let Some(v) = self.get(serial) {
            if v.step != step || v.detail != detail {
                v.done = v.done.saturating_add(1);
                step.clone_into(&mut v.step);
                detail.clone_into(&mut v.detail);
            }
        }
    }

    /// The effect ended and its result is being confirmed by a fresh reading.
    pub fn verifying(&mut self, serial: u64) {
        if let Some(v) = self.get(serial) {
            if matches!(v.phase, Phase::Running | Phase::Cancelling) {
                v.phase = Phase::Verifying;
                "Checking".clone_into(&mut v.step);
                String::new().clone_into(&mut v.detail);
            }
            // Past the point where a cancellation can take effect.
            v.cancellable = false;
        }
    }

    /// Ask for a job to be cancelled. This is a request: the job ends [`Outcome::Cancelled`] only
    /// when its own effect says it did.
    ///
    /// # Errors
    ///
    /// [`CancelRefusal`]: no such job, already finished, or not cancellable.
    pub fn request_cancel(&mut self, serial: u64) -> Result<(), CancelRefusal> {
        if let Some(v) = self.get(serial) {
            if !v.cancellable {
                return Err(CancelRefusal::NotCancellable);
            }
            v.cancel_requested = true;
            v.phase = Phase::Cancelling;
            return Ok(());
        }
        if self.finished.iter().any(|(f, _)| f.serial == serial) {
            Err(CancelRefusal::TooLate)
        } else {
            Err(CancelRefusal::Unknown)
        }
    }

    /// A job ended at `now` (time since the owner began; the board reads no clock). The record
    /// stays until [`Board::expire`]. A job that is not active (it ended
    /// already) is not recorded twice.
    pub fn finish(&mut self, serial: u64, outcome: Outcome, now: Duration) {
        let Some(at) = self.active.iter().position(|a| a.view.serial == serial) else {
            return;
        };
        let a = self.active.remove(at);
        self.finished.push((
            Finished {
                serial,
                operation: a.view.operation,
                target: a.view.target,
                outcome,
            },
            now,
        ));
    }

    /// Drop the records that ended `keep` ago or longer.
    pub fn expire(&mut self, now: Duration, keep: Duration) {
        self.finished
            .retain(|(_, at)| now.saturating_sub(*at) < keep);
    }

    /// The active jobs.
    #[must_use]
    pub fn views(&self) -> Vec<JobView> {
        self.active.iter().map(|a| a.view.clone()).collect()
    }

    /// The recent outcomes, oldest first.
    #[must_use]
    pub fn outcomes(&self) -> Vec<Finished> {
        self.finished.iter().map(|(f, _)| f.clone()).collect()
    }

    /// Whether any job is active.
    #[must_use]
    pub fn busy(&self) -> bool {
        !self.active.is_empty()
    }
}

/// Gives a snapshot's content a number that advances when, and only when, the content changes.
/// The content includes active jobs' progress and cancellation requests and the records of
/// finished jobs, so a change in a job alone is visible (claim `jobs_invalidate`).
pub struct Revisions {
    last: Option<Snapshot>,
    number: u64,
}

impl Default for Revisions {
    fn default() -> Self {
        Self::new()
    }
}

impl Revisions {
    /// Nothing seen yet; the first observation is revision 1.
    #[must_use]
    pub fn new() -> Self {
        Self {
            last: None,
            number: 0,
        }
    }

    /// Number this content. `snapshot.revision` is ignored and replaced.
    pub fn observe(&mut self, mut snapshot: Snapshot) -> Snapshot {
        let same = self.last.as_ref().is_some_and(|l| {
            l.epoch == snapshot.epoch
                && l.readiness == snapshot.readiness
                && l.rows == snapshot.rows
                && l.jobs == snapshot.jobs
                && l.finished == snapshot.finished
        });
        if !same || self.number == 0 {
            self.number = self.number.saturating_add(1);
        }
        snapshot.revision = Revision(self.number);
        self.last = Some(snapshot.clone());
        snapshot
    }

    /// The number now.
    #[must_use]
    pub fn current(&self) -> Revision {
        Revision(self.number)
    }
}

/// The client's copy of the service's state. A snapshot older than the one held is dropped, a
/// `Changed` for a revision not yet held asks for a read, and a different owner replaces
/// everything held.
#[derive(Default)]
pub struct View {
    held: Option<Snapshot>,
}

impl View {
    /// Nothing held.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Take a snapshot. `false` when it was stale (an older revision from the same owner) and
    /// dropped.
    pub fn apply(&mut self, snapshot: Snapshot) -> bool {
        if let Some(held) = &self.held {
            if held.epoch == snapshot.epoch && snapshot.revision < held.revision {
                return false;
            }
        }
        self.held = Some(snapshot);
        true
    }

    /// A `Changed(revision)` arrived: whether to read again. Always for a revision not held, a
    /// gap included, never for one already held or older.
    #[must_use]
    pub fn changed(&self, revision: Revision) -> bool {
        self.held.as_ref().is_none_or(|h| revision > h.revision)
    }

    /// The owner changed (its name left the bus or a different one holds it): what is held is
    /// about an owner that is gone.
    pub fn owner_changed(&mut self) {
        self.held = None;
    }

    /// What is held.
    #[must_use]
    pub fn held(&self) -> Option<&Snapshot> {
        self.held.as_ref()
    }
}

/// Why a wait ended without an outcome.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unknown {
    /// A different owner answers: the service restarted and nothing says how the job ended.
    OwnerChanged,
    /// The record is gone: it ended and expired, or never was.
    Expired,
    /// The service cannot be reached.
    Unreachable(String),
    /// The deadline passed with the job still running.
    StillRunning,
    /// The deadline passed before the service read Podman.
    StillStarting,
}

/// What a job's tracker concludes from one snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seen {
    /// Still going; here is where it is.
    Active(Box<JobView>),
    /// It ended.
    Done(Outcome),
    /// Nothing can be said, and not success.
    Unknown(Unknown),
    /// The snapshot was stale and told nothing.
    Stale,
}

/// Follows one job through snapshots.
pub struct Tracker {
    handle: JobHandle,
    newest: Option<Revision>,
}

impl Tracker {
    /// Follow this job.
    #[must_use]
    pub fn new(handle: JobHandle) -> Self {
        Self {
            handle,
            newest: None,
        }
    }

    /// What this snapshot says about the job.
    pub fn observe(&mut self, snapshot: &Snapshot) -> Seen {
        if snapshot.epoch != self.handle.epoch {
            return Seen::Unknown(Unknown::OwnerChanged);
        }
        if self.newest.is_some_and(|n| snapshot.revision < n) {
            return Seen::Stale;
        }
        self.newest = Some(snapshot.revision);
        if let Some(job) = snapshot.job(self.handle.serial) {
            return Seen::Active(Box::new(job.clone()));
        }
        match snapshot.outcome(self.handle.serial) {
            Some(f) => Seen::Done(f.outcome.clone()),
            None => Seen::Unknown(Unknown::Expired),
        }
    }
}

/// How a wait ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Waited {
    /// The job's outcome, observed.
    Outcome(Outcome),
    /// Not known; never success.
    Unknown(Unknown),
}

/// The clock and the pause of a wait: a test moves one, a client pumps its main loop in the other.
pub trait Pace {
    /// Time since the wait began.
    fn elapsed(&mut self) -> Duration;
    /// Wait for a change or `step`, whichever is first.
    fn pause(&mut self, step: Duration);
}

/// Wait for one job to end within `within`, resyncing once at the deadline. The caller subscribed
/// to changes before calling (so no change falls between reading and listening); this reads, and
/// then reads again after each pause.
pub fn wait(
    g: &dyn crate::port::GroveJobs,
    handle: &JobHandle,
    within: Duration,
    pace: &mut dyn Pace,
) -> Waited {
    let mut tracker = Tracker::new(*handle);
    let mut resynced = false;
    // One call that fails or times out is not the end of a wait: only a service that stays away
    // for several reads in a row is "unreachable".
    let mut away = 0u32;
    loop {
        match g.snapshot() {
            Ok(s) => {
                away = 0;
                match tracker.observe(&s) {
                    Seen::Done(o) => return Waited::Outcome(o),
                    Seen::Unknown(u) => return Waited::Unknown(u),
                    Seen::Active(_) | Seen::Stale => {
                        if s.readiness != Readiness::Ready && pace.elapsed() >= COLD.min(within) {
                            return Waited::Unknown(Unknown::StillStarting);
                        }
                    }
                }
            }
            Err(e) => {
                away = away.saturating_add(1);
                if away >= 3 {
                    return Waited::Unknown(Unknown::Unreachable(e.to_string()));
                }
            }
        }
        if pace.elapsed() >= within {
            // One more read at the deadline: it may have ended while this waited.
            if resynced {
                return Waited::Unknown(Unknown::StillRunning);
            }
            resynced = true;
            continue;
        }
        pace.pause(Duration::from_millis(250));
    }
}

#[cfg(test)]
mod tests;
