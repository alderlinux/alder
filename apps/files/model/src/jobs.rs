//! Copy, move, rename and Trash as jobs (#402): the part of Files that owns the job machine.
//!
//! A job runs to the end on its own thread (the edge's) through [`drive`], which loops
//! [`Job::pump`] over the ports. A conflict never stops it: the question is published in the
//! job's [`Snapshot`], every other entry goes on, and the job waits for an answer only when
//! nothing else is left to do. The window reads snapshots, builds [`JobsView`] and sends
//! [`Message`]s through the [`Handle`]. Nothing here reads a clock or a filesystem: both arrive as
//! parameters.
//!
//! Safety, in one place. A copy is `Tree::copy`'s: staged, synced and renamed, so a cancel or a
//! cut leaves the destination absent, or (replacing) as it was. A cross-device move removes its
//! source only after the copy is synced, so a cancel between the two loses nothing. Cancel stops
//! the machine between effects and cancels the file in flight; nothing is rolled back and nothing
//! is guessed.
//!
//! Permits (FL5). A `ReplacePermit` is made only by [`alder_fileops::job::decision`], from the
//! button pressed for one question, and a `DeletePermit` only by [`DeleteAsk::answer`], from the
//! confirm button of the dialog for those paths. [`Intent`] has no variant that carries either.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};

use alder_domain::quantity::{self, Form, Rate, Timestamp, size};
use alder_domain::{Bytes, Millis};
use alder_fileops::job::{
    self, Done, Event, Executed, JobCommand, JobEntry, JobMachine, JobOp, Policy, Progress,
    Question, Reply, Request, Streak,
};
use alder_fileops::journal::{Journal, UndoError};
use alder_fileops::{DeletePermit, FsError, JobId, Name, Path, Size, Stamp, Trash, Tree, Volumes};
use alder_view as view;

mod create;
pub use create::{Created, Make, NEW_DOCUMENT, NEW_FOLDER, failure_words, refusal};

/// What a command asks for. None of these carries a permit: a delete is asked first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Intent {
    /// Remember these for a paste.
    Copy(Vec<Path>),
    /// Remember these; a paste moves them.
    Cut(Vec<Path>),
    /// Do what was remembered, into the folder shown.
    Paste,
    /// Rename needs the typed name, so the edge asks for it and calls [`Jobs::rename`].
    Rename(Path),
    /// New folder or New document, here.
    New(Make),
    /// Delete: to the Trash.
    Trash(Vec<Path>),
    /// Shift+Delete: ask first.
    Delete(Vec<Path>),
}

/// What the model answers an [`Intent`] with.
#[derive(Debug, PartialEq, Eq)]
pub enum Next {
    /// Nothing more to do.
    Nothing,
    /// Run this.
    Start(Request),
    /// Show this dialog, and give its answer to [`DeleteAsk::answer`].
    Ask(DeleteAsk),
    /// Show an entry field for the new name of this path.
    Name(Path),
    /// Make this in the folder shown, then ask for its name.
    Make(Make),
}

/// The confirmation of a permanent delete, for exactly these paths.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeleteAsk {
    paths: Vec<Path>,
    /// Asked because a path has no Trash, not because Shift was held.
    no_trash: bool,
}

/// The ids of the delete dialog's two buttons.
pub const ACTION_DELETE: &str = "delete-forever";
pub const ACTION_KEEP: &str = "delete-cancel";

impl DeleteAsk {
    /// The paths this question is about.
    pub fn paths(&self) -> &[Path] {
        &self.paths
    }

    /// The dialog.
    ///
    /// # Errors
    /// Only a malformed label, which the fixed text here never has.
    pub fn view(&self) -> Result<view::Confirm, view::ViewError> {
        let n = self.paths.len();
        let what = match (n, self.paths.first().and_then(Path::name)) {
            (1, Some(name)) => format!("“{name}”"),
            _ => format!("{n} items"),
        };
        let title = if self.no_trash {
            format!("There is no Trash here for {what}. Delete it permanently?")
        } else {
            format!("Delete {what} permanently?")
        };
        let mut delete = view::Action::new(
            view::ActionId::new(ACTION_DELETE)?,
            view::Text::new("Delete permanently"),
            view::Label::new(format!("Delete {what} permanently"))?,
        );
        delete.emphasis = view::Emphasis::Danger;
        let keep = view::Action::new(
            view::ActionId::new(ACTION_KEEP)?,
            view::Text::new("Cancel"),
            view::Label::new("Cancel, keep the files")?,
        );
        view::Confirm::new(
            view::Text::new(title),
            view::Text::new("This cannot be undone."),
            delete,
            keep,
        )
    }

    /// The only place a [`DeletePermit`] is made: the confirm button of this dialog.
    pub fn answer(self, pressed: &view::ActionId) -> Option<Request> {
        (pressed.as_str() == ACTION_DELETE && !self.paths.is_empty()).then(|| Request {
            op: JobOp::Delete(DeletePermit::confirmed()),
            // A delete has no destination; the request still names one.
            destination: self.paths.first().cloned().unwrap_or_else(Path::root),
            sources: self.paths,
        })
    }
}

/// Why a typed name was refused, in words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenameRefusal {
    /// Nothing, or `.` or `..`.
    Empty,
    /// A name is one component.
    Separator,
    /// Something is already called that.
    Taken(Name),
    /// The port refused.
    Failed(FsError),
}

impl std::fmt::Display for RenameRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Empty => f.write_str("A name cannot be empty, “.” or “..”."),
            Self::Separator => f.write_str("A name cannot contain a slash."),
            Self::Taken(name) => write!(f, "“{name}” is already taken in this folder."),
            Self::Failed(FsError::PermissionDenied(_)) => {
                f.write_str("You do not have permission to rename this.")
            }
            Self::Failed(_) => f.write_str("It could not be renamed."),
        }
    }
}

/// What a typed name is, or why it is not one, in words.
///
/// # Errors
/// [`RenameRefusal::Empty`] or [`RenameRefusal::Separator`].
pub fn check_name(typed: &str) -> Result<Name, RenameRefusal> {
    use alder_fileops::PathError;
    Name::new(typed).map_err(|e| match e {
        PathError::HasSeparator => RenameRefusal::Separator,
        PathError::Empty
        | PathError::NotAbsolute
        | PathError::EmptySegment
        | PathError::DotSegment
        | PathError::HasNul => RenameRefusal::Empty,
    })
}

/// A job's life.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Walking the sources and looking at the destination, on the job's own thread: the window
    /// shows the job at once and stays responsive while a very large tree is read.
    Preparing,
    Running,
    /// Stopped between two files by the person; resumes on [`Message::Resume`].
    Paused,
    Finished,
    Cancelled,
}

/// How a job ended: what the journal and the person need.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub done: Vec<Done>,
    pub errors: Vec<(JobEntry, FsError)>,
    pub place_lost: Option<(JobEntry, FsError)>,
    /// Paths a Trash job could not move for want of a Trash: the edge asks, then deletes.
    pub no_trash: Vec<Path>,
    /// Why a job that began in [`Phase::Preparing`] never started, in a sentence.
    pub start_failure: Option<String>,
    /// Files that reached the other side whole.
    pub arrived: usize,
    /// The name of the first file that did not, when something failed.
    pub missed: Option<String>,
    pub at: Timestamp,
}

/// What a window may read about a job at any moment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub id: JobId,
    pub op: JobOp,
    pub phase: Phase,
    pub progress: Option<Progress>,
    /// Bytes of the file being copied right now, not yet in `progress`.
    pub in_flight: u64,
    pub waiting: Vec<Question>,
    /// Conflicts the person answered Skip to (the rest of the skipped are identical files).
    pub skipped_by_you: usize,
    pub source_label: String,
    pub destination_label: String,
    pub started: Timestamp,
    pub outcome: Option<Outcome>,
}

/// What the window tells a running job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    Answer(JobEntry, Reply),
    Pause,
    Resume,
    Cancel,
}

/// What the window and the job share without waiting for each other.
#[derive(Clone, Debug, Default)]
pub struct Control {
    cancel: Arc<AtomicBool>,
    in_flight: Arc<AtomicU64>,
}

/// The window's end of a running job.
#[derive(Clone, Debug)]
pub struct Handle {
    shared: Arc<Mutex<Snapshot>>,
    tx: Sender<Message>,
    control: Control,
}

/// The job's own end.
#[derive(Debug)]
pub struct Link {
    shared: Arc<Mutex<Snapshot>>,
    rx: Receiver<Message>,
}

fn lock(shared: &Mutex<Snapshot>) -> MutexGuard<'_, Snapshot> {
    shared
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Handle {
    /// A copy of the job's state now.
    pub fn snapshot(&self) -> Snapshot {
        let mut s = lock(&self.shared).clone();
        s.in_flight = self.control.in_flight.load(Ordering::Relaxed);
        s
    }

    /// Sends a message; `false` if the job is over.
    pub fn send(&self, message: Message) -> bool {
        if message == Message::Cancel {
            // Reaches the file in flight at its next chunk, not only the next entry.
            self.control.cancel.store(true, Ordering::Relaxed);
        }
        self.tx.send(message).is_ok()
    }
}

/// A job: a machine, plus what the window needs to see of it.
#[derive(Debug)]
pub struct Job {
    machine: Option<JobMachine>,
    /// A job made by [`start_deferred`]: looked at, then started, by its first [`Job::pump`].
    pending: Option<Request>,
    next: Event,
    /// The command an answer produced, carried out before the next pump.
    queued: Option<JobCommand>,
    idle: u32,
    streak: Streak,
    snapshot: Snapshot,
    control: Control,
    done: Vec<Done>,
    errors: Vec<(JobEntry, FsError)>,
    place_lost: Option<(JobEntry, FsError)>,
    asked: Vec<JobEntry>,
    paused: bool,
    steps_left: usize,
    start_failure: Option<String>,
    arrived: usize,
    missed: Option<String>,
}

/// What one [`Job::pump`] left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pumped {
    /// Pump again.
    Go,
    /// Nothing can go on until a message arrives.
    Waiting,
    /// Over: finished, or stopped.
    Over,
}

/// Why a job could not start.
#[derive(Debug, PartialEq, Eq)]
pub enum StartError {
    /// The port's refusal while looking at the world.
    Fs(FsError),
    /// The kernel's refusal (a folder into itself, ...), in its own words.
    Refused(String),
}

fn name_of(path: &Path) -> String {
    path.name()
        .map_or_else(|| "/".to_owned(), ToString::to_string)
}

/// Looks at the world and makes a job and its two ends.
///
/// # Errors
/// [`StartError`] if the world does not allow it.
pub fn start<F: Tree + Volumes>(
    fs: &F,
    id: JobId,
    request: &Request,
    now: Timestamp,
) -> Result<(Job, Handle, Link), StartError> {
    let machine = open(fs, request)?;
    Ok(assemble(
        id,
        request,
        now,
        Some(machine),
        source_label(fs, request),
    ))
}

/// Makes a job at once, without looking at the world: its first [`Job::pump`] walks the sources
/// and starts the machine (phase [`Phase::Preparing`] until then), so a copy of a very large
/// tree never holds the caller's thread. A start that fails ends the job with
/// [`Outcome::start_failure`].
pub fn start_deferred(id: JobId, request: &Request, now: Timestamp) -> (Job, Handle, Link) {
    let near = request
        .sources
        .first()
        .and_then(Path::parent)
        .map_or_else(|| "/".to_owned(), |d| name_of(&d));
    let (mut job, handle, link) = assemble(id, request, now, None, near);
    job.pending = Some(request.clone());
    (job, handle, link)
}

/// Looks at the world and starts the machine.
fn open<F: Tree + Volumes>(fs: &F, request: &Request) -> Result<JobMachine, StartError> {
    let prepared = job::prepare(fs, request).map_err(StartError::Fs)?;
    JobMachine::start(prepared, Policy::default())
        .map_err(|refusal| StartError::Refused(format!("{refusal:?}")))
}

/// A drive is named by its label ("From KINGSTON"), a folder on this computer by its name.
fn source_label<F: Volumes>(fs: &F, request: &Request) -> String {
    request.sources.first().map_or_else(
        || "/".to_owned(),
        |first| {
            let on_a_drive = fs
                .volumes()
                .ok()
                .and_then(|v| alder_fileops::volume_of(&v, first).cloned())
                .filter(|v| v.mount != Path::root());
            match on_a_drive {
                Some(volume) => volume.label.to_string(),
                None => first
                    .parent()
                    .map_or_else(|| "/".to_owned(), |d| name_of(&d)),
            }
        },
    )
}

fn budget_of(machine: &JobMachine) -> usize {
    // Every entry takes a bounded number of steps; this only stops a machine that never ends.
    machine
        .progress()
        .map_or(0, |p| p.total)
        .saturating_mul(12)
        .saturating_add(16)
}

fn assemble(
    id: JobId,
    request: &Request,
    now: Timestamp,
    machine: Option<JobMachine>,
    source_label: String,
) -> (Job, Handle, Link) {
    let snapshot = Snapshot {
        id,
        op: request.op,
        phase: if machine.is_some() {
            Phase::Running
        } else {
            Phase::Preparing
        },
        progress: machine.as_ref().and_then(JobMachine::progress),
        in_flight: 0,
        waiting: Vec::new(),
        skipped_by_you: 0,
        source_label,
        destination_label: name_of(&request.destination),
        started: now,
        outcome: None,
    };
    let (tx, rx) = mpsc::channel();
    let shared = Arc::new(Mutex::new(snapshot.clone()));
    let control = Control::default();
    let budget = machine.as_ref().map_or(0, budget_of);
    let job = Job {
        machine,
        pending: None,
        next: Event::Pump,
        queued: None,
        idle: 0,
        streak: Streak::default(),
        snapshot,
        control: control.clone(),
        done: Vec::new(),
        errors: Vec::new(),
        place_lost: None,
        asked: Vec::new(),
        paused: false,
        steps_left: budget,
        start_failure: None,
        arrived: 0,
        missed: None,
    };
    let handle = Handle {
        shared: shared.clone(),
        tx,
        control,
    };
    (job, handle, Link { shared, rx })
}

impl Link {
    /// Shows the window where the job has got to (what [`drive`] does after every step).
    pub fn publish(&self, job: &Job) {
        *lock(&self.shared) = job.snapshot.clone();
    }
}

impl Job {
    /// What the window would see now.
    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    fn finish(&mut self, phase: Phase, now: Timestamp) {
        self.snapshot.progress = self.machine.as_ref().and_then(JobMachine::progress);
        let no_trash = self
            .errors
            .iter()
            .filter_map(|(_, e)| {
                if let FsError::NoTrash(p) = e {
                    Some(p.clone())
                } else {
                    None
                }
            })
            .collect();
        self.snapshot.phase = phase;
        self.snapshot.waiting.clear();
        self.snapshot.outcome = Some(Outcome {
            done: std::mem::take(&mut self.done),
            errors: std::mem::take(&mut self.errors),
            place_lost: self.place_lost.take(),
            no_trash,
            start_failure: self.start_failure.take(),
            arrived: self.arrived,
            missed: self.missed.take(),
            at: now,
        });
        self.machine = None;
    }

    /// Applies a message. An answer for a question that is not waiting is ignored.
    pub fn receive(&mut self, message: Message) {
        match message {
            Message::Pause => {
                self.paused = true;
                if self.snapshot.phase == Phase::Running {
                    self.snapshot.phase = Phase::Paused;
                }
            }
            Message::Resume => {
                self.paused = false;
                if self.snapshot.phase == Phase::Paused {
                    self.snapshot.phase = Phase::Running;
                }
            }
            Message::Cancel => self.control.cancel.store(true, Ordering::Relaxed),
            Message::Answer(entry, reply) => {
                let Some(at) = self.snapshot.waiting.iter().position(|q| q.entry == entry) else {
                    return;
                };
                self.snapshot.waiting.remove(at);
                let Some((answer, rest)) = reply else {
                    return;
                };
                if matches!(answer, job::Answer::Skip) {
                    self.snapshot.skipped_by_you = self.snapshot.skipped_by_you.saturating_add(1);
                }
                let Some(machine) = self.machine.take() else {
                    return;
                };
                let (mut machine, mut command) = job::step(machine, Event::Answered(entry, answer));
                if let Some(rest) = rest {
                    let (m, later) = job::step(machine, Event::AnsweredRest(rest));
                    machine = m;
                    if matches!(
                        command,
                        JobCommand::Ask(_) | JobCommand::Idle | JobCommand::Finished
                    ) {
                        command = later;
                    }
                }
                self.machine = Some(machine);
                self.idle = 0;
                self.queued = Some(command);
            }
        }
    }

    /// One step: a command from the machine, carried out through the ports. Total.
    pub fn pump<F: Tree + Trash + Volumes>(&mut self, fs: &mut F, now: Timestamp) -> Pumped {
        if self.machine.is_none() && self.pending.is_none() {
            return Pumped::Over;
        }
        if self.control.cancel.load(Ordering::Relaxed) {
            self.finish(Phase::Cancelled, now);
            return Pumped::Over;
        }
        if let Some(request) = self.pending.take() {
            return self.prepare(fs, &request, now);
        }
        if self.paused {
            return Pumped::Waiting;
        }
        if self.steps_left == 0 {
            self.finish(Phase::Finished, now);
            return Pumped::Over;
        }
        self.steps_left = self.steps_left.saturating_sub(1);
        let command = match self.queued.take() {
            Some(command) => command,
            None => {
                let Some(machine) = self.machine.take() else {
                    return Pumped::Over;
                };
                let (machine, command) = job::step(machine, self.next);
                self.machine = Some(machine);
                command
            }
        };
        self.next = Event::Pump;
        self.snapshot.progress = self.machine.as_ref().and_then(JobMachine::progress);
        match command {
            JobCommand::Finished => {
                self.finish(Phase::Finished, now);
                Pumped::Over
            }
            JobCommand::Idle => {
                self.idle = self.idle.saturating_add(1);
                if self.idle <= 1 {
                    Pumped::Go
                } else if self.snapshot.waiting.is_empty() {
                    // Nothing in flight and nobody to ask: the machine has nothing left.
                    self.finish(Phase::Finished, now);
                    Pumped::Over
                } else {
                    Pumped::Waiting
                }
            }
            JobCommand::Ask(question) => {
                self.idle = 0;
                if !self.asked.contains(&question.entry) {
                    self.asked.push(question.entry);
                    self.snapshot.waiting.push(question);
                }
                Pumped::Go
            }
            effect @ (JobCommand::Copy { .. }
            | JobCommand::Rename { .. }
            | JobCommand::MakeFolder { .. }
            | JobCommand::Sync { .. }
            | JobCommand::RemoveSource { .. }
            | JobCommand::Trash { .. }
            | JobCommand::Unlink { .. }) => {
                self.idle = 0;
                let control = self.control.clone();
                let mut watch = |_: JobEntry, bytes: Size| {
                    control.in_flight.store(bytes.bytes(), Ordering::Relaxed);
                    !control.cancel.load(Ordering::Relaxed)
                };
                if let Some(done) = job::execute_with(fs, &effect, &mut watch) {
                    self.control.in_flight.store(0, Ordering::Relaxed);
                    self.count(&effect, done.error.is_some());
                    self.settle(fs, done);
                }
                self.snapshot.progress = self.machine.as_ref().and_then(JobMachine::progress);
                Pumped::Go
            }
        }
    }

    /// The first step of a deferred job: look at the world, then start the machine.
    fn prepare<F: Tree + Volumes>(&mut self, fs: &F, request: &Request, now: Timestamp) -> Pumped {
        match open(fs, request) {
            Ok(machine) => {
                if self.control.cancel.load(Ordering::Relaxed) {
                    self.finish(Phase::Cancelled, now);
                    return Pumped::Over;
                }
                self.steps_left = budget_of(&machine);
                self.snapshot.progress = machine.progress();
                self.snapshot.source_label = source_label(fs, request);
                self.snapshot.phase = if self.paused {
                    Phase::Paused
                } else {
                    Phase::Running
                };
                self.machine = Some(machine);
                Pumped::Go
            }
            Err(error) => {
                self.start_failure = Some(match error {
                    StartError::Fs(error) => format!("Cannot start: {error}."),
                    StartError::Refused(_) => {
                        "That cannot be done: a folder cannot go into itself.".to_owned()
                    }
                });
                self.finish(Phase::Cancelled, now);
                Pumped::Over
            }
        }
    }

    /// Keeps what a failed job has to say: how many files arrived, and which did not first.
    fn count(&mut self, effect: &JobCommand, failed: bool) {
        let (path, arrives) = match effect {
            JobCommand::Copy { from, .. } | JobCommand::Rename { from, .. } => (from, true),
            JobCommand::Sync { path, .. } => (path, false),
            JobCommand::MakeFolder { .. }
            | JobCommand::RemoveSource { .. }
            | JobCommand::Trash { .. }
            | JobCommand::Unlink { .. }
            | JobCommand::Ask(_)
            | JobCommand::Idle
            | JobCommand::Finished => return,
        };
        if failed {
            // A copy whose sync failed cannot be counted as arrived.
            if !arrives {
                self.arrived = self.arrived.saturating_sub(1);
            }
            if self.missed.is_none() {
                self.missed = path.name().map(ToString::to_string);
            }
        } else if arrives {
            self.arrived = self.arrived.saturating_add(1);
        }
    }

    fn settle<F: Tree>(&mut self, fs: &F, done: Executed) {
        let mut event = done.event;
        let streak_says = self.streak.saw(done.error.as_ref().map(|e| &e.1));
        if let Some(e) = done.error {
            let gone = self
                .machine
                .as_ref()
                .is_some_and(|m| m.place_gone(fs, e.0, &e.1));
            if self.place_lost.is_none() && (streak_says || gone) {
                event = Event::Lost(e.0);
                self.place_lost = Some(e.clone());
            }
            self.errors.push(e);
        }
        if let Some(what) = done.done {
            self.done.push(what);
        }
        self.next = event;
    }
}

/// Runs a job to its end on the calling thread: pumps, applies the window's messages, and
/// blocks only when there is nothing to do but wait for an answer. A window that goes away
/// (every [`Handle`] dropped) cancels it.
pub fn drive<F: Tree + Trash + Volumes>(
    mut job: Job,
    fs: &mut F,
    link: &Link,
    clock: &dyn Fn() -> Timestamp,
) -> Snapshot {
    loop {
        while let Ok(message) = link.rx.try_recv() {
            job.receive(message);
        }
        let pumped = job.pump(fs, clock());
        link.publish(&job);
        match pumped {
            Pumped::Go => {}
            Pumped::Over => return job.snapshot,
            Pumped::Waiting => match link.rx.recv() {
                Ok(message) => job.receive(message),
                Err(_) => job.receive(Message::Cancel),
            },
        }
    }
}

// ---- what the window holds ----

#[derive(Debug)]
struct Tracked {
    handle: Handle,
    request: Request,
    settled: bool,
}

/// The ids of Files' own undo toast action and the job popover's buttons.
pub const ACTION_PAUSE: &str = "job-pause";
pub const ACTION_RESUME: &str = "job-resume";
pub const ACTION_CANCEL: &str = "job-cancel";

/// A job that has just ended, for the edge to act on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settled {
    pub id: JobId,
    pub phase: Phase,
    /// What could not go to the Trash for want of one: ask, then [`DeleteAsk`].
    pub ask: Option<DeleteAsk>,
    /// Failures, in a sentence for the toast; counts, never names.
    pub failure: Option<String>,
    /// Whether something changed in a folder, so a window should read it again.
    pub touched: bool,
    /// Whether the journal took the job: the toast with Undo follows it.
    pub undoable: bool,
}

/// All of Files' jobs, the clipboard and the undo journal. App-wide: it outlives every window.
#[derive(Debug, Default)]
pub struct Jobs {
    next: u64,
    tracked: Vec<Tracked>,
    journal: Journal,
    clipboard: Option<(bool, Vec<Path>)>,
    last_text: Option<(String, Timestamp)>,
    /// Custom wording for the journal's latest action (a creation, #789, or a single-item
    /// restore with its destination, #1221), in place of the journal's generic text.
    custom_toast: Option<String>,
    /// Jobs whose drive or folder went away, shown in the popover until dismissed (#790).
    lost: Vec<Lost>,
}

impl Jobs {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether a job is running (not finished, not cancelled): Files stays alive for it.
    pub fn busy(&self) -> bool {
        self.tracked.iter().any(|t| !t.settled)
    }

    /// The running job that writes below `mount` (or removes from it), with what it is doing:
    /// a drive is not ejected from under it.
    pub fn writing_below(&self, mount: &Path) -> Option<(JobId, String)> {
        self.tracked.iter().find_map(|t| {
            let s = t.handle.snapshot();
            if s.outcome.is_some() {
                return None;
            }
            let into = matches!(s.op, JobOp::Copy | JobOp::Move)
                && t.request.destination.starts_with(mount);
            let out_of =
                s.op != JobOp::Copy && t.request.sources.iter().any(|p| p.starts_with(mount));
            let name = match s.op {
                JobOp::Copy => format!("Copying to {}", s.destination_label),
                JobOp::Move => format!("Moving to {}", s.destination_label),
                JobOp::Trash => "Moving to Trash".to_owned(),
                JobOp::Delete(_) => "Deleting".to_owned(),
            };
            (into || out_of).then_some((s.id, name))
        })
    }

    /// Takes a stopped job's account out of the popover.
    pub fn dismiss(&mut self, id: JobId) {
        self.lost.retain(|l| l.id != id);
    }

    /// What there is to paste, and whether it is a move.
    pub fn clipboard(&self) -> Option<(bool, &[Path])> {
        self.clipboard.as_ref().map(|(cut, p)| (*cut, p.as_slice()))
    }

    /// Turns a command into what happens next. `here` is the folder shown.
    pub fn intent(&mut self, intent: Intent, here: &Path) -> Next {
        match intent {
            Intent::Copy(paths) | Intent::Cut(paths) if paths.is_empty() => Next::Nothing,
            Intent::Copy(paths) => {
                self.clipboard = Some((false, paths));
                Next::Nothing
            }
            Intent::Cut(paths) => {
                self.clipboard = Some((true, paths));
                Next::Nothing
            }
            Intent::Paste => {
                let Some((cut, sources)) = self.clipboard.clone() else {
                    return Next::Nothing;
                };
                if cut {
                    self.clipboard = None;
                }
                Next::Start(Request {
                    op: if cut { JobOp::Move } else { JobOp::Copy },
                    sources,
                    destination: here.clone(),
                })
            }
            Intent::Rename(path) => Next::Name(path),
            Intent::New(make) => Next::Make(make),
            Intent::Trash(paths) if paths.is_empty() => Next::Nothing,
            Intent::Trash(paths) => Next::Start(Request {
                op: JobOp::Trash,
                destination: here.clone(),
                sources: paths,
            }),
            Intent::Delete(paths) if paths.is_empty() => Next::Nothing,
            Intent::Delete(paths) => Next::Ask(DeleteAsk {
                paths,
                no_trash: false,
            }),
        }
    }

    /// Starts a job: looks at the world, then hands the edge the job and its link to run on its
    /// own thread with [`drive`].
    ///
    /// # Errors
    /// [`StartError`] if the world does not allow it.
    pub fn begin<F: Tree + Volumes>(
        &mut self,
        fs: &F,
        request: &Request,
        now: Timestamp,
    ) -> Result<(Job, Link), StartError> {
        self.next = self.next.saturating_add(1);
        let (job, handle, link) = start(fs, JobId::new(self.next), request, now)?;
        self.tracked.push(Tracked {
            handle,
            request: request.clone(),
            settled: false,
        });
        Ok((job, link))
    }

    /// Like [`Jobs::begin`], but looks at nothing: the job's thread does that (see
    /// [`start_deferred`]), so this never blocks on a large tree.
    pub fn begin_deferred(&mut self, request: &Request, now: Timestamp) -> (Job, Link) {
        self.next = self.next.saturating_add(1);
        let (job, handle, link) = start_deferred(JobId::new(self.next), request, now);
        self.tracked.push(Tracked {
            handle,
            request: request.clone(),
            settled: false,
        });
        (job, link)
    }

    fn find(&self, id: JobId) -> Option<&Handle> {
        self.tracked
            .iter()
            .map(|t| &t.handle)
            .find(|h| lock(&h.shared).id == id)
    }

    /// The snapshots of every job still shown, oldest first.
    pub fn snapshots(&self) -> Vec<Snapshot> {
        self.tracked.iter().map(|t| t.handle.snapshot()).collect()
    }

    /// The pressed button of a conflict question. Skip, Replace and Keep both are the kernel's
    /// answers for that entry; anything it does not offer is refused.
    pub fn answer(
        &self,
        id: JobId,
        question: &Question,
        pressed: &view::ActionId,
        apply_to_rest: bool,
    ) -> bool {
        let Some(reply) = job::decision(question, pressed, apply_to_rest) else {
            return false;
        };
        self.find(id)
            .is_some_and(|h| h.send(Message::Answer(question.entry, Some(reply))))
    }

    /// Pause, resume or cancel one job.
    pub fn control(&self, id: JobId, message: Message) -> bool {
        self.find(id).is_some_and(|h| h.send(message))
    }

    /// Notices jobs that ended since the last call, records what the journal can undo, and
    /// forgets the ones with nothing left to show.
    pub fn poll(&mut self, now: Timestamp) -> Vec<Settled> {
        let mut settled = Vec::new();
        for t in &mut self.tracked {
            if t.settled {
                continue;
            }
            let s = t.handle.snapshot();
            let Some(outcome) = &s.outcome else {
                continue;
            };
            t.settled = true;
            let ask = (!outcome.no_trash.is_empty()).then(|| DeleteAsk {
                paths: outcome.no_trash.clone(),
                no_trash: true,
            });
            let hard = outcome
                .errors
                .iter()
                .filter(|(_, e)| !matches!(e, FsError::NoTrash(_) | FsError::Interrupted))
                .count();
            let failure = if let Some(why) = &outcome.start_failure {
                Some(why.clone())
            } else if outcome.place_lost.is_some() {
                let arrived = plural(outcome.arrived, "file", "files");
                let stopped = match s.op {
                    JobOp::Copy => format!("Copying to {} stopped", s.destination_label),
                    JobOp::Move => format!("Moving to {} stopped", s.destination_label),
                    JobOp::Trash => "Moving to Trash stopped".to_owned(),
                    JobOp::Delete(_) => "Deleting stopped".to_owned(),
                };
                let missed = outcome.missed.as_ref().map_or_else(
                    || "The rest did not.".to_owned(),
                    |name| format!("“{name}” was the first that did not."),
                );
                if matches!(s.op, JobOp::Copy | JobOp::Move) {
                    self.lost.push(Lost {
                        id: s.id,
                        heading: stopped,
                        detail: format!("{arrived} arrived whole. {missed}"),
                    });
                }
                // The toast keeps to counts, never names.
                Some(format!(
                    "The place went away during the job. {arrived} arrived whole; nothing was removed from where it came from."
                ))
            } else if hard > 0 {
                Some(format!(
                    "{} {} could not be done.",
                    hard,
                    if hard == 1 { "item" } else { "items" }
                ))
            } else {
                None
            };
            let before = self.journal.latest().cloned();
            self.journal.record_job(&outcome.done);
            let undoable = self.journal.latest().cloned() != before;
            if undoable {
                self.custom_toast = None;
            }
            if undoable && let Ok(Some(toast)) = self.journal.toast() {
                self.last_text = Some((toast.text.as_str().to_owned(), now));
            }
            settled.push(Settled {
                id: s.id,
                phase: s.phase,
                ask,
                failure,
                touched: !outcome.done.is_empty() || s.progress.is_some_and(|p| p.done > 0),
                undoable,
            });
        }
        // A finished job with nothing undoable has nothing left to show.
        self.tracked.retain(|t| !t.settled);
        settled
    }

    /// Takes back the latest Trash, Restore, rename or move. A refusal changes nothing (F8).
    ///
    /// # Errors
    /// [`UndoError`].
    pub fn undo<F: Tree + Trash>(&mut self, fs: &mut F) -> Result<usize, UndoError> {
        let n = self.journal.undo(fs)?;
        // The action now on top happened at a time the journal does not keep: no age, rather than
        // an invented one (it once read "20808 days ago", the epoch).
        self.last_text = None;
        self.custom_toast = None;
        Ok(n)
    }

    /// Records items restored from the Trash (#1221) so Undo moves them back to the Trash, and
    /// returns the toast with its Undo button. When `text` is `Some`, it overrides the journal's
    /// generic wording for this action. Nothing is recorded if `restored` is empty.
    ///
    /// # Errors
    /// Only a malformed label.
    pub fn record_restore(
        &mut self,
        restored: &[(Path, Stamp)],
        text: Option<String>,
        now: Timestamp,
    ) -> Result<Option<view::Toast>, view::ViewError> {
        if restored.is_empty() {
            return Ok(None);
        }
        self.journal.record_restore(restored);
        self.custom_toast = text;
        let toast = self.latest_toast()?;
        self.last_text = toast.as_ref().map(|t| (t.text.as_str().to_owned(), now));
        Ok(toast)
    }

    /// What Undo would take back, if anything (the toast after a job).
    ///
    /// # Errors
    /// Only a malformed label.
    pub fn toast(&self) -> Result<Option<view::Toast>, view::ViewError> {
        self.latest_toast()
    }

    /// The journal's toast, with any custom wording for the latest creation (#789) or restore
    /// (#1221).
    fn latest_toast(&self) -> Result<Option<view::Toast>, view::ViewError> {
        let mut latest = self.journal.toast()?;
        if let (Some(toast), Some(words)) = (latest.as_mut(), &self.custom_toast) {
            toast.text = view::Text::new(words.as_str());
            if let Some(undo) = toast.undo.as_mut() {
                undo.label = view::Label::new(format!("Undo: {words}"))?;
            }
        }
        Ok(latest)
    }

    /// Renames one entry (F2) and records it for Undo.
    ///
    /// # Errors
    /// [`RenameRefusal`], in words.
    pub fn rename<F: Tree>(
        &mut self,
        fs: &mut F,
        from: &Path,
        typed: &str,
    ) -> Result<(), RenameRefusal> {
        let name = check_name(typed)?;
        if from.name() == Some(&name) {
            return Ok(());
        }
        let parent = from
            .parent()
            .ok_or(RenameRefusal::Failed(FsError::IsRoot))?;
        let to = parent.join(&name);
        if fs.stat(&to).is_ok() {
            return Err(RenameRefusal::Taken(name));
        }
        self.journal
            .rename(fs, from, &to)
            .map(|_| {
                self.custom_toast = None;
            })
            .map_err(|e| {
                if matches!(e, FsError::Exists(_)) {
                    RenameRefusal::Taken(name)
                } else {
                    RenameRefusal::Failed(e)
                }
            })
    }
}

// ---- what the popover shows ----

/// The popover's content, from the snapshots.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobsView {
    /// The header ring: absent when there is nothing to show.
    pub ring: Option<view::Progress>,
    pub rows: Vec<Row>,
    /// The footer's words while a copy runs: "64 of 214 items copied · 1 waiting for you".
    pub status: Option<view::Text>,
    /// The latest finished, undoable action, as it stays in the popover.
    pub recent: Option<Recent>,
    /// Jobs that stopped because their drive or folder went away.
    pub lost: Vec<LostView>,
}

#[derive(Debug)]
struct Lost {
    id: JobId,
    heading: String,
    detail: String,
}

/// A job that stopped, as the popover keeps it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LostView {
    pub id: JobId,
    pub heading: view::Text,
    pub detail: view::Text,
    pub dismiss: view::Action,
}

/// One running job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub id: JobId,
    pub progress: view::Progress,
    pub pause: view::Action,
    pub cancel: view::Action,
    pub ask: Option<Ask>,
}

/// A conflict being asked inside the popover.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    pub question: Question,
    pub heading: view::Text,
    pub detail: view::Text,
    /// "2 are identical, byte for byte: they are skipped".
    pub identical: Option<view::Text>,
    pub conflict: view::Conflict,
}

/// A finished action that can still be undone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recent {
    pub toast: view::Toast,
    pub age: view::Text,
}

fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

/// Bytes as text, "1.3 GB".
fn text(bytes: u64) -> String {
    size(Bytes(bytes)).to_string()
}

/// A job that is still reading its sources: nothing to count yet, so the ring only turns.
fn preparing_row(s: &Snapshot) -> Result<Row, view::ViewError> {
    let what = match s.op {
        JobOp::Copy => "Preparing to copy",
        JobOp::Move => "Preparing to move",
        JobOp::Trash => "Preparing to move to Trash",
        JobOp::Delete(_) => "Preparing to delete",
    };
    let to = if matches!(s.op, JobOp::Copy | JobOp::Move) {
        format!(" to {}", s.destination_label)
    } else {
        String::new()
    };
    Ok(Row {
        id: s.id,
        progress: view::Progress {
            label: view::Label::new(format!("{what}{to}"))?,
            state: view::ProgressState::Indeterminate,
            detail: Some(view::Text::new(format!("From {}", s.source_label))),
        },
        pause: view::Action::new(
            view::ActionId::new(ACTION_PAUSE)?,
            view::Text::new("Pause"),
            view::Label::new("Pause this job")?,
        ),
        cancel: view::Action::new(
            view::ActionId::new(ACTION_CANCEL)?,
            view::Text::new("Cancel"),
            view::Label::new("Cancel this job")?,
        ),
        ask: None,
    })
}

fn detail_line(s: &Snapshot, now: Timestamp) -> String {
    let mut parts = vec![format!("From {}", s.source_label)];
    if let Some(p) = &s.progress
        && p.bytes_total > 0
    {
        let done = p.bytes_done.saturating_add(s.in_flight).min(p.bytes_total);
        parts.push(format!("{} of {}", text(done), text(p.bytes_total)));
        let elapsed = now.since(s.started).get();
        if s.phase == Phase::Paused {
            // A job that is not moving has no speed and no time left.
            parts.push("Paused".to_owned());
        } else if elapsed >= 1_000 && done > 0 {
            let per_second = done.saturating_mul(1_000).checked_div(elapsed).unwrap_or(0);
            parts.push(quantity::rate(Rate::bytes_per_second(per_second)).to_string());
            if let Some(left) = p
                .bytes_total
                .saturating_sub(done)
                .saturating_mul(1_000)
                .checked_div(per_second)
            {
                parts.push(quantity::remaining(Millis(left), Form::Compact).to_string());
            }
        }
    } else if let Some(p) = &s.progress {
        parts.push(format!(
            "{} of {}",
            p.done.saturating_add(p.skipped),
            p.total
        ));
        if s.phase == Phase::Paused {
            parts.push("Paused".to_owned());
        }
    } else if s.phase == Phase::Paused {
        parts.push("Paused".to_owned());
    }
    parts.join(" · ")
}

fn when(now: Timestamp, then: Timestamp, offset: alder_domain::UtcOffset) -> String {
    quantity::day_and_time(now, then, offset).to_string()
}

fn ask_view(
    s: &Snapshot,
    q: &Question,
    now: Timestamp,
    offset: alder_domain::UtcOffset,
) -> Result<Ask, view::ViewError> {
    let base = job::question_view(q)?;
    let side = |heading: String, (bytes, mtime): (Size, alder_fileops::Mtime)| view::Side {
        heading: view::Text::new(heading),
        detail: view::Text::new(format!(
            "{} · {}",
            text(bytes.bytes()),
            when(now, Timestamp::from_millis(mtime.millis()), offset)
        )),
    };
    let conflict = view::Conflict::new(
        view::Text::new(format!("{} differs", q.name)),
        side(format!("In {}", s.destination_label), q.existing),
        side(format!("From {}", s.source_label), q.incoming),
        base.choices().to_vec(),
        base.apply_to_rest().cloned(),
    )?;
    let waiting = s.progress.map_or(1, |p| p.awaiting.max(1));
    let identical = s
        .progress
        .map(|p| p.skipped.saturating_sub(s.skipped_by_you))
        .filter(|n| *n > 0)
        .map(|n| {
            view::Text::new(format!(
                "{} byte for byte: {}",
                plural(n, "is identical", "are identical"),
                if n == 1 {
                    "it is skipped"
                } else {
                    "they are skipped"
                }
            ))
        });
    Ok(Ask {
        question: q.clone(),
        heading: view::Text::new(format!(
            "{} already in {}",
            plural(waiting, "item is", "items are"),
            s.destination_label
        )),
        detail: view::Text::new("Copying goes on with the others while you decide."),
        identical,
        conflict,
    })
}

impl Jobs {
    /// What the ring and the popover show now.
    ///
    /// # Errors
    /// Only a malformed label.
    pub fn view(
        &self,
        now: Timestamp,
        offset: alder_domain::UtcOffset,
    ) -> Result<JobsView, view::ViewError> {
        let mut rows = Vec::new();
        for s in self.snapshots() {
            let Some(p) = s.progress else {
                if s.phase == Phase::Preparing {
                    rows.push(preparing_row(&s)?);
                }
                continue;
            };
            let base = job::progress_view(s.op, &p)?;
            let verb = match s.op {
                JobOp::Copy => "Copying",
                JobOp::Move => "Moving",
                JobOp::Trash => "Moving to Trash",
                JobOp::Delete(_) => "Deleting",
            };
            let to = if matches!(s.op, JobOp::Copy | JobOp::Move) {
                format!(" to {}", s.destination_label)
            } else {
                String::new()
            };
            let progress = view::Progress {
                label: view::Label::new(format!(
                    "{verb} {}{to}",
                    plural(p.total, "item", "items")
                ))?,
                state: base.state,
                detail: Some(view::Text::new(detail_line(&s, now))),
            };
            let paused = s.phase == Phase::Paused;
            let pause = view::Action::new(
                view::ActionId::new(if paused { ACTION_RESUME } else { ACTION_PAUSE })?,
                view::Text::new(if paused { "Resume" } else { "Pause" }),
                view::Label::new(if paused {
                    "Resume this job"
                } else {
                    "Pause this job"
                })?,
            );
            let cancel = view::Action::new(
                view::ActionId::new(ACTION_CANCEL)?,
                view::Text::new("Cancel"),
                view::Label::new("Cancel this job")?,
            );
            let ask = s
                .waiting
                .first()
                .map(|q| ask_view(&s, q, now, offset))
                .transpose()?;
            rows.push(Row {
                id: s.id,
                progress,
                pause,
                cancel,
                ask,
            });
        }
        let recent = match (self.latest_toast()?, &self.last_text) {
            (Some(toast), Some((_, at))) => Some(Recent {
                toast,
                age: view::Text::new(quantity::age(now, *at, Form::Compact).to_string()),
            }),
            (Some(toast), None) => Some(Recent {
                toast,
                age: view::Text::new(""),
            }),
            _ => None,
        };
        let lost = self
            .lost
            .iter()
            .map(|l| {
                Ok(LostView {
                    id: l.id,
                    heading: view::Text::new(l.heading.as_str()),
                    detail: view::Text::new(l.detail.as_str()),
                    dismiss: view::Action::new(
                        view::ActionId::new("job-dismiss")?,
                        view::Text::new("Dismiss"),
                        view::Label::new("Dismiss this stopped job")?,
                    ),
                })
            })
            .collect::<Result<Vec<_>, view::ViewError>>()?;
        let ring = match rows
            .iter()
            .find(|r| r.ask.is_some())
            .or_else(|| rows.first())
        {
            Some(row) => {
                let mut ring = row.progress.clone();
                if let Some(a) = rows
                    .iter()
                    .find_map(|r| r.ask.as_ref())
                    .and(self.snapshots().iter().find_map(|s| s.progress))
                {
                    ring.state = job::progress_view(JobOp::Copy, &a)?.state;
                }
                Some(ring)
            }
            None if !lost.is_empty() => Some(view::Progress {
                label: view::Label::new("A file operation stopped")?,
                state: view::ProgressState::Attention(view::Permille::ZERO),
                detail: None,
            }),
            None if recent.is_some() => Some(view::Progress {
                label: view::Label::new("Recent file operations")?,
                state: view::ProgressState::Running(
                    view::Permille::of(1, 1).unwrap_or(view::Permille::ZERO),
                ),
                detail: None,
            }),
            None => None,
        };
        let status = self
            .snapshots()
            .iter()
            .find(|s| s.outcome.is_none() && matches!(s.op, JobOp::Copy | JobOp::Move))
            .and_then(|s| s.progress.map(|p| (s.op, p)))
            .map(|(op, p)| {
                let done = p.done.saturating_add(p.skipped);
                let verb = if op == JobOp::Copy { "copied" } else { "moved" };
                let mut text = format!("{done} of {} items {verb}", p.total);
                if p.awaiting > 0 {
                    text.push_str(&format!(" · {} waiting for you", p.awaiting));
                }
                view::Text::new(text)
            });
        Ok(JobsView {
            ring,
            rows,
            status,
            recent,
            lost,
        })
    }
}

/// A queue of questions for property tests and the edge's own bookkeeping.
pub type Waiting = VecDeque<Question>;
