//! The job machine: a copy, a move, a Trash or a delete as a sans-IO machine over the ports.
//!
//! Three steps, each over plain data:
//!
//! 1. [`prepare`] walks the source tree and the destination through [`Tree`] and [`Volumes`],
//!    interns every entry as an integer and answers the questions the kernel must not ask the
//!    disk (what is at the destination, whether two files are identical, whether the move
//!    stays on one volume): a [`Prepared`] job.
//! 2. [`JobMachine`] wraps the kernel's `plan` and `step`: `step(machine, event)` returns the
//!    next [`JobCommand`], with every path resolved. Events are the kernel's [`Event`]; events
//!    and commands are plain data, so a recorded [`Tape`] replays exactly.
//! 3. [`execute`] carries a command out through [`Tree`] and [`Trash`] and reports the event;
//!    [`run`] loops the two and asks the dialog for each conflict.
//!
//! A conflict becomes an `alder-view` [`Conflict`](alder_view::Conflict) by [`question_view`],
//! whose choices are exactly the answers the kernel accepts for that entry (it calls the
//! kernel's `offered`); [`decision`] turns the pressed action back into an answer, and is the
//! only place a [`ReplacePermit`] is made. [`progress_view`] gives the ring.

use alder_fileops_kernel as kernel;
pub use alder_fileops_kernel::{
    Answer, Command as KernelCommand, Conflict, DeletePermit, EntryId as JobEntry, Event, Policy,
    Progress, ReplacePermit, Rest,
};
use alder_view as view;

use crate::{
    Comparison, EntryKind, FsError, Mtime, Name, Path, RenameMode, Size, Trash, Tree, Volumes,
    volume_of,
};

/// What the user asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobOp {
    Copy,
    Move,
    /// To the Trash.
    Trash,
    /// Permanently; the permit is the confirmation dialog's.
    Delete(DeletePermit),
}

/// A request: do `op` to `sources`, into `destination` (ignored by Trash and Delete).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub op: JobOp,
    pub sources: Vec<Path>,
    pub destination: Path,
}

#[derive(Clone, Debug)]
struct EntryInfo {
    source: Path,
    name: Name,
    kind: EntryKind,
    size: Size,
    mtime: Mtime,
    parent: Option<usize>,
    /// What is at the counterpart in the destination, if anything.
    existing: Option<(Size, Mtime)>,
}

/// A job ready to run: the interned entries and the kernel's inputs.
#[derive(Clone, Debug)]
pub struct Prepared {
    op: kernel::Op,
    sources: Vec<kernel::Source>,
    dest: kernel::Destination,
    destination: Path,
    info: Vec<EntryInfo>,
    conflicts: usize,
}

impl Prepared {
    /// How many entries the job covers (files and folders).
    pub fn entries(&self) -> usize {
        self.info.len()
    }
}

pub(crate) fn kernel_name(name: &Name) -> kernel::Name {
    kernel::Name(name.as_str().as_bytes().to_vec())
}

fn io<E>(_error: E) -> FsError {
    FsError::Io
}

fn entry_id(index: usize) -> Result<kernel::EntryId, FsError> {
    u32::try_from(index).map(kernel::EntryId).map_err(io)
}

fn kind_of(kind: EntryKind) -> kernel::Kind {
    match kind {
        EntryKind::Folder => kernel::Kind::Folder,
        EntryKind::File | EntryKind::Link => kernel::Kind::File,
    }
}

/// Walks `path` and everything inside it, parents first.
fn walk<T: Tree>(
    tree: &T,
    path: &Path,
    parent: Option<usize>,
    info: &mut Vec<EntryInfo>,
) -> Result<(), FsError> {
    let entry = tree.stat(path)?;
    let index = info.len();
    info.push(EntryInfo {
        source: path.clone(),
        name: entry.name,
        kind: entry.kind,
        size: entry.size,
        mtime: entry.mtime,
        parent,
        existing: None,
    });
    if entry.kind == EntryKind::Folder {
        for child in tree.list(path)? {
            walk(tree, &path.join(&child.name), Some(index), info)?;
        }
    }
    Ok(())
}

/// Looks at the world and builds the job. Refuses with the port's error (a source that is not
/// there, a destination that is not a folder).
pub fn prepare<F: Tree + Volumes>(fs: &F, request: &Request) -> Result<Prepared, FsError> {
    let mut info = Vec::new();
    for source in &request.sources {
        walk(fs, source, None, &mut info)?;
    }
    let transfers = matches!(request.op, JobOp::Copy | JobOp::Move);
    let mut dest = kernel::Destination {
        taken: Vec::new(),
        inside_source: None,
    };
    let mut targets = Vec::with_capacity(info.len());
    let mut taken_in: Vec<Vec<kernel::Name>> = Vec::with_capacity(info.len());
    let mut counterpart: Vec<Path> = Vec::with_capacity(info.len());
    let mut conflicts = 0usize;
    if transfers {
        dest.taken = fs
            .list(&request.destination)?
            .iter()
            .map(|e| kernel_name(&e.name))
            .collect();
        for i in 0..info.len() {
            let Some(this) = info.get(i) else { continue };
            let base = match this.parent.and_then(|p| counterpart.get(p)) {
                Some(p) => p.clone(),
                None => request.destination.clone(),
            };
            let there = base.join(&this.name);
            let mut taken = Vec::new();
            let target = match fs.stat(&there) {
                Err(FsError::NotFound(_) | FsError::NotAFolder(_)) => kernel::Target::Absent,
                Err(e) => return Err(e),
                Ok(_) if there == this.source => kernel::Target::Itself,
                Ok(found) => {
                    let identical = this.kind == EntryKind::File
                        && found.kind == EntryKind::File
                        && fs.compare(&this.source, &there)? == Comparison::Identical;
                    if found.kind == EntryKind::Folder {
                        taken = fs
                            .list(&there)?
                            .iter()
                            .map(|e| kernel_name(&e.name))
                            .collect();
                    }
                    if !identical
                        && !(this.kind == EntryKind::Folder && found.kind == EntryKind::Folder)
                    {
                        conflicts = conflicts.saturating_add(1);
                    }
                    if let Some(entry) = info.get_mut(i) {
                        entry.existing = Some((found.size, found.mtime));
                    }
                    kernel::Target::Exists {
                        kind: kind_of(found.kind),
                        identical,
                    }
                }
            };
            counterpart.push(there);
            targets.push(target);
            taken_in.push(taken);
        }
        // The destination inside a selected folder (F6).
        for (i, this) in info.iter().enumerate() {
            if this.kind == EntryKind::Folder && request.destination.starts_with(&this.source) {
                dest.inside_source = Some(entry_id(i)?);
                break;
            }
        }
    }
    let sources = info
        .iter()
        .enumerate()
        .map(|(i, this)| {
            Ok(kernel::Source {
                id: entry_id(i)?,
                parent: match this.parent {
                    Some(p) => Some(entry_id(p)?),
                    None => None,
                },
                name: kernel_name(&this.name),
                kind: kind_of(this.kind),
                size: this.size.bytes(),
                target: targets.get(i).copied().unwrap_or(kernel::Target::Absent),
                taken: taken_in.get(i).cloned().unwrap_or_default(),
            })
        })
        .collect::<Result<Vec<_>, FsError>>()?;
    let op = match request.op {
        JobOp::Copy => kernel::Op::Copy,
        JobOp::Trash => kernel::Op::Trash { available: true },
        JobOp::Delete(permit) => kernel::Op::Delete(permit),
        JobOp::Move => {
            let volumes = fs.volumes()?;
            let there = volume_of(&volumes, &request.destination).map(|v| v.id);
            let same = request
                .sources
                .iter()
                .all(|s| volume_of(&volumes, s).map(|v| v.id) == there);
            kernel::Op::Move { same_device: same }
        }
    };
    Ok(Prepared {
        op,
        sources,
        dest,
        destination: request.destination.clone(),
        info,
        conflicts,
    })
}

/// What the dialog shows for one conflict.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    pub entry: JobEntry,
    pub conflict: Conflict,
    pub name: Name,
    /// What is already there: size and modification time.
    pub existing: (Size, Mtime),
    /// What arrives.
    pub incoming: (Size, Mtime),
    /// The answers the kernel accepts for this entry.
    pub offered: kernel::Offered,
    /// Whether other conflicts remain, so "do this for the rest" is worth offering.
    pub more: bool,
}

/// What the driver must do. Every path is resolved; the data is plain.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobCommand {
    /// Write a copy of the file at `to`; `replace` says the file there may be overwritten.
    Copy {
        entry: JobEntry,
        from: Path,
        to: Path,
        replace: bool,
    },
    /// Move the entry on one filesystem.
    Rename {
        entry: JobEntry,
        from: Path,
        to: Path,
        replace: bool,
    },
    MakeFolder {
        entry: JobEntry,
        to: Path,
    },
    Sync {
        entry: JobEntry,
        path: Path,
    },
    RemoveSource {
        entry: JobEntry,
        path: Path,
    },
    Trash {
        entry: JobEntry,
        path: Path,
    },
    Unlink {
        entry: JobEntry,
        path: Path,
    },
    Ask(Question),
    Idle,
    Finished,
}

/// A running job.
#[derive(Clone, Debug)]
pub struct JobMachine {
    job: Option<kernel::Job>,
    info: Vec<EntryInfo>,
    destination: Path,
    conflicts: usize,
    /// Where each entry ended up, once known.
    placed: Vec<Option<Path>>,
}

impl JobMachine {
    /// The kernel's refusal if the job cannot be planned (a folder into itself, ...).
    pub fn start(
        prepared: Prepared,
        policy: kernel::Policy,
    ) -> Result<JobMachine, kernel::Refusal> {
        let job = kernel::Job::start(prepared.op, prepared.sources, prepared.dest, policy)?;
        let placed = vec![None; prepared.info.len()];
        Ok(JobMachine {
            job: Some(job),
            info: prepared.info,
            destination: prepared.destination,
            conflicts: prepared.conflicts,
            placed,
        })
    }

    pub fn progress(&self) -> Option<Progress> {
        self.job.as_ref().map(kernel::progress)
    }

    fn index(&self, entry: JobEntry) -> Option<usize> {
        usize::try_from(entry.0)
            .ok()
            .filter(|i| *i < self.info.len())
    }

    /// The folder this entry is written into.
    fn parent_dir(&self, index: usize) -> Path {
        let Some(parent) = self.info.get(index).and_then(|i| i.parent) else {
            return self.destination.clone();
        };
        self.dir_of(parent)
    }

    /// Where a folder entry is (or will be) at the destination: where it was created, or its
    /// counterpart if it was merged.
    fn dir_of(&self, index: usize) -> Path {
        if let Some(Some(placed)) = self.placed.get(index) {
            return placed.clone();
        }
        let name = self.info.get(index).map(|i| i.name.clone());
        match name {
            Some(name) => self.parent_dir(index).join(&name),
            None => self.destination.clone(),
        }
    }

    fn command(&mut self, command: KernelCommand) -> JobCommand {
        match command {
            KernelCommand::Transfer { entry, action } => {
                let Some(index) = self.index(entry) else {
                    return JobCommand::Idle;
                };
                let Some(from) = self.info.get(index).map(|i| i.source.clone()) else {
                    return JobCommand::Idle;
                };
                let (name, how, replace) = match &action {
                    kernel::Action::Create { name, how, .. }
                    | kernel::Action::CreateFolder { name, how } => (
                        String::from_utf8(name.0.clone())
                            .ok()
                            .and_then(|s| Name::new(&s).ok()),
                        *how,
                        false,
                    ),
                    kernel::Action::Replace { how, .. } => {
                        (self.info.get(index).map(|i| i.name.clone()), *how, true)
                    }
                    kernel::Action::Merge
                    | kernel::Action::Skip(_)
                    | kernel::Action::Trash
                    | kernel::Action::Unlink { .. }
                    | kernel::Action::Within(_)
                    | kernel::Action::Ask(_)
                    | kernel::Action::Held(_) => return JobCommand::Idle,
                };
                let Some(name) = name else {
                    return JobCommand::Idle;
                };
                let to = self.parent_dir(index).join(&name);
                if let Some(slot) = self.placed.get_mut(index) {
                    *slot = Some(to.clone());
                }
                match (&action, how) {
                    (kernel::Action::CreateFolder { .. }, _) => {
                        JobCommand::MakeFolder { entry, to }
                    }
                    (_, kernel::Transfer::Rename) => JobCommand::Rename {
                        entry,
                        from,
                        to,
                        replace,
                    },
                    (_, kernel::Transfer::Copy | kernel::Transfer::CopyThenRemove) => {
                        JobCommand::Copy {
                            entry,
                            from,
                            to,
                            replace,
                        }
                    }
                }
            }
            KernelCommand::Sync(entry) => {
                let path = self
                    .index(entry)
                    .and_then(|i| self.placed.get(i).cloned().flatten());
                match path {
                    Some(path) => JobCommand::Sync { entry, path },
                    None => JobCommand::Idle,
                }
            }
            KernelCommand::RemoveSource(entry) => {
                match self.index(entry).and_then(|i| self.info.get(i)) {
                    Some(i) => JobCommand::RemoveSource {
                        entry,
                        path: i.source.clone(),
                    },
                    None => JobCommand::Idle,
                }
            }
            KernelCommand::Trash(entry) => match self.index(entry).and_then(|i| self.info.get(i)) {
                Some(i) => JobCommand::Trash {
                    entry,
                    path: i.source.clone(),
                },
                None => JobCommand::Idle,
            },
            KernelCommand::Unlink(entry, _) => {
                match self.index(entry).and_then(|i| self.info.get(i)) {
                    Some(i) => JobCommand::Unlink {
                        entry,
                        path: i.source.clone(),
                    },
                    None => JobCommand::Idle,
                }
            }
            KernelCommand::Ask(entry, conflict) => {
                let Some(info) = self.index(entry).and_then(|i| self.info.get(i)) else {
                    return JobCommand::Idle;
                };
                JobCommand::Ask(Question {
                    entry,
                    conflict,
                    name: info.name.clone(),
                    existing: info.existing.unwrap_or((Size::new(0), Mtime::new(0))),
                    incoming: (info.size, info.mtime),
                    offered: kernel::offered(conflict),
                    more: self.conflicts > 1,
                })
            }
            KernelCommand::Idle => JobCommand::Idle,
            KernelCommand::Finished => JobCommand::Finished,
        }
    }
}

impl JobMachine {
    /// Whether `error`, from the effect for `entry`, means the place is gone rather than that
    /// this one file is. A lost connection and an unknown device say so themselves. A
    /// `NotFound` is a gone place when the destination folder, or the folder the entry's
    /// selected source sat in, can no longer be found either: a drive that was pulled takes
    /// the whole mount with it, a deleted file does not.
    pub fn place_gone<F: Tree>(&self, fs: &F, entry: JobEntry, error: &FsError) -> bool {
        if matches!(error, FsError::Disconnected(_) | FsError::NoSuchDevice(_)) {
            return true;
        }
        if !matches!(error, FsError::NotFound(_)) {
            return false;
        }
        let gone = |path: &Path| {
            matches!(
                fs.stat(path),
                Err(FsError::NotFound(_) | FsError::Disconnected(_) | FsError::NoSuchDevice(_))
            )
        };
        let mut anchors = vec![self.destination.clone()];
        // The top of the selection that holds this entry, and the folder it sat in.
        let mut at = self.index(entry);
        for _ in 0..self.info.len() {
            let Some(info) = at.and_then(|i| self.info.get(i)) else {
                break;
            };
            match info.parent {
                Some(p) => at = Some(p),
                None => {
                    if let Some(dir) = info.source.parent() {
                        anchors.push(dir);
                    }
                    break;
                }
            }
        }
        anchors.iter().any(gone)
    }
}

/// How many entries in a row may fail, after earlier ones went through, before the place is
/// taken to be gone. A drive pulled out from under a copy does not always answer `NotFound` at
/// once: the file system turns read-only first, so for a moment every write is refused with
/// `PermissionDenied` or `Io` while the mount is still listed (seen in the VM, #803).
pub const FAILURES_BEFORE_GONE: u32 = 5;

/// Counts what an effect loop sees, for the one case [`JobMachine::place_gone`] cannot tell from
/// the error alone: a place that kept working and then refuses everything.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Streak {
    worked: bool,
    failed_in_a_row: u32,
}

impl Streak {
    /// Notes the outcome of one effect (`None` for success); `true` when the last
    /// [`FAILURES_BEFORE_GONE`] effects in a row all failed after an earlier one worked.
    pub fn saw(&mut self, error: Option<&FsError>) -> bool {
        if error.is_none() {
            self.worked = true;
            self.failed_in_a_row = 0;
            return false;
        }
        self.failed_in_a_row = self.failed_in_a_row.saturating_add(1);
        self.worked && self.failed_in_a_row >= FAILURES_BEFORE_GONE
    }
}

/// The machine: the next state and the command to carry out. Total.
pub fn step(mut machine: JobMachine, event: Event) -> (JobMachine, JobCommand) {
    let Some(job) = machine.job.take() else {
        return (machine, JobCommand::Idle);
    };
    let (job, command) = kernel::step(job, event);
    machine.job = Some(job);
    let command = machine.command(command);
    (machine, command)
}

/// What [`execute`] saw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Executed {
    /// The event to give the machine.
    pub event: Event,
    /// Why the effect failed, if it did (the machine has been told with `Failed`).
    pub error: Option<(JobEntry, FsError)>,
    /// What the effect changed, for the undo journal: only a Trash and a rename are undoable.
    pub done: Option<Done>,
}

/// An effect the undo journal can take back, with what the port returned for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Done {
    Trashed(crate::TrashItem),
    Renamed {
        from: Path,
        to: Path,
        stamp: crate::Stamp,
    },
    /// A rename that replaced a file under a permit: it cannot be taken back, and an undo that
    /// took back what the job created says so (#738).
    Replaced {
        to: Path,
    },
    /// A folder the job made (not one that was already there).
    MadeFolder {
        path: Path,
        stamp: crate::Stamp,
    },
}

fn outcome(entry: JobEntry, done: Event, result: Result<(), FsError>) -> Executed {
    outcome_with(entry, done, result.map(|()| None))
}

fn outcome_with(entry: JobEntry, done: Event, result: Result<Option<Done>, FsError>) -> Executed {
    match result {
        Ok(what) => Executed {
            event: done,
            error: None,
            done: what,
        },
        Err(e) => Executed {
            event: Event::Failed(entry),
            error: Some((entry, e)),
            done: None,
        },
    }
}

/// Carries out one command through the ports, with no progress watcher: see [`execute_with`].
pub fn execute<F: Tree + Trash>(fs: &mut F, command: &JobCommand) -> Option<Executed> {
    execute_with(fs, command, &mut |_, _| true)
}

/// Carries out one command through the ports. A copy is [`Tree::copy`]: streamed, staged beside
/// its destination and renamed into place, keeping the mode and times, a link copied as a link,
/// so a failure or a cancellation leaves the destination absent or, when replacing, as it was
/// (#1163). `watch` is called with the entry and the bytes of it copied so far, after each
/// chunk; returning `false` cancels that copy, which then fails with [`FsError::Interrupted`].
pub fn execute_with<F: Tree + Trash>(
    fs: &mut F,
    command: &JobCommand,
    watch: &mut dyn FnMut(JobEntry, Size) -> bool,
) -> Option<Executed> {
    Some(match command {
        JobCommand::Copy {
            entry,
            from,
            to,
            replace,
        } => {
            let result = fs
                .copy(from, to, *replace, &mut |bytes| watch(*entry, bytes))
                .map(|_| ());
            outcome(*entry, Event::Completed(*entry), result)
        }
        JobCommand::Rename {
            entry,
            from,
            to,
            replace,
        } => {
            let mode = if *replace {
                RenameMode::ReplaceFile
            } else {
                RenameMode::NoReplace
            };
            outcome_with(
                *entry,
                Event::Completed(*entry),
                fs.rename(from, to, mode).map(|stamp| {
                    // A rename that replaced a file cannot be taken back.
                    Some(if *replace {
                        Done::Replaced { to: to.clone() }
                    } else {
                        Done::Renamed {
                            from: from.clone(),
                            to: to.clone(),
                            stamp,
                        }
                    })
                }),
            )
        }
        JobCommand::MakeFolder { entry, to } => outcome_with(
            *entry,
            Event::Completed(*entry),
            fs.create_folder(to).map(|made| {
                Some(Done::MadeFolder {
                    path: to.clone(),
                    stamp: made.stamp,
                })
            }),
        ),
        JobCommand::Sync { entry, path } => outcome(*entry, Event::Synced(*entry), fs.sync(path)),
        JobCommand::RemoveSource { entry, path } | JobCommand::Unlink { entry, path } => {
            outcome(*entry, Event::Completed(*entry), fs.remove(path))
        }
        JobCommand::Trash { entry, path } => outcome_with(
            *entry,
            Event::Completed(*entry),
            fs.trash(path).map(|item| Some(Done::Trashed(item))),
        ),
        JobCommand::Ask(_) | JobCommand::Idle | JobCommand::Finished => return None,
    })
}

/// A recorded run: every event given and the command it produced. Replaying the events on a
/// fresh machine gives the same commands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tape {
    pub steps: Vec<(Event, JobCommand)>,
}

/// Runs the same events through a fresh machine and returns the commands.
pub fn replay(machine: JobMachine, events: &[Event]) -> Vec<JobCommand> {
    let mut machine = machine;
    let mut out = Vec::with_capacity(events.len());
    for event in events {
        let (next, command) = step(machine, *event);
        machine = next;
        out.push(command);
    }
    out
}

/// What [`run`] returns.
#[derive(Debug)]
pub struct Run {
    pub machine: JobMachine,
    pub tape: Tape,
    pub errors: Vec<(JobEntry, FsError)>,
    /// The undoable effects, in the order they happened.
    pub done: Vec<Done>,
    /// Whether every entry was resolved (false if a conflict was left unanswered).
    pub finished: bool,
    /// The one reason the run stopped early because its place was gone: the entry that found
    /// out, and why. The entries after it were skipped, not tried.
    pub place_lost: Option<(JobEntry, FsError)>,
}

/// The dialog's answer to a [`Question`]: the answer, and "do the same for the rest" if ticked.
pub type Reply = Option<(Answer, Option<Rest>)>;

/// Drives a machine to the end through the ports. `ask` is the dialog: `None` leaves the
/// conflict unanswered, and the run ends when nothing else can go on.
pub fn run<F: Tree + Trash>(
    machine: JobMachine,
    fs: &mut F,
    ask: impl FnMut(&Question) -> Reply,
) -> Run {
    run_with(machine, fs, ask, &mut |_, _| true)
}

/// [`run`] with a watcher of the bytes copied: `watch(entry, bytes_of_it_so_far)` after each
/// chunk of each file, and `false` cancels the file in flight (it fails with
/// [`FsError::Interrupted`], and the run goes on to the next entry like any failed entry).
pub fn run_with<F: Tree + Trash>(
    mut machine: JobMachine,
    fs: &mut F,
    mut ask: impl FnMut(&Question) -> Reply,
    watch: &mut dyn FnMut(JobEntry, Size) -> bool,
) -> Run {
    let mut tape = Tape::default();
    let mut errors = Vec::new();
    let mut done_log = Vec::new();
    let mut event = Event::Pump;
    let mut idle_in_a_row = 0u32;
    let mut finished = false;
    let mut place_lost = None;
    let mut streak = Streak::default();
    // Every entry takes a bounded number of events: a transfer, a sync, a removal, a failure, an
    // answer or two and the pumps between them.
    let budget = machine.info.len().saturating_mul(12).saturating_add(16);
    for _ in 0..budget {
        let (next, mut command) = step(machine, event);
        machine = next;
        tape.steps.push((event, command.clone()));
        // A conflict is put to the dialog; the answer's own command is then carried out.
        if let JobCommand::Ask(question) = &command {
            idle_in_a_row = 0;
            if let Some((answer, rest)) = ask(question) {
                let answered = Event::Answered(question.entry, answer);
                let (next, after) = step(machine, answered);
                machine = next;
                tape.steps.push((answered, after.clone()));
                command = after;
                if let Some(rest) = rest {
                    // "Do the same for the rest" follows the answer. While the answer's effect
                    // is in flight this changes nothing but the plan of what is waiting.
                    let told = Event::AnsweredRest(rest);
                    let (next, later) = step(machine, told);
                    machine = next;
                    tape.steps.push((told, later.clone()));
                    if matches!(
                        command,
                        JobCommand::Ask(_) | JobCommand::Idle | JobCommand::Finished
                    ) {
                        command = later;
                    }
                }
            }
        }
        event = match &command {
            JobCommand::Finished => {
                finished = true;
                break;
            }
            JobCommand::Idle => {
                idle_in_a_row = idle_in_a_row.saturating_add(1);
                if idle_in_a_row > 1 {
                    break;
                }
                Event::Pump
            }
            JobCommand::Ask(_) => Event::Pump,
            other @ (JobCommand::Copy { .. }
            | JobCommand::Rename { .. }
            | JobCommand::MakeFolder { .. }
            | JobCommand::Sync { .. }
            | JobCommand::RemoveSource { .. }
            | JobCommand::Trash { .. }
            | JobCommand::Unlink { .. }) => {
                idle_in_a_row = 0;
                match execute_with(fs, other, watch) {
                    Some(done) => {
                        let mut event = done.event;
                        let streak_says = streak.saw(done.error.as_ref().map(|e| &e.1));
                        if let Some(e) = done.error {
                            if place_lost.is_none()
                                && (streak_says || machine.place_gone(fs, e.0, &e.1))
                            {
                                event = Event::Lost(e.0);
                                place_lost = Some(e.clone());
                            }
                            errors.push(e);
                        }
                        if let Some(what) = done.done {
                            done_log.push(what);
                        }
                        event
                    }
                    None => Event::Pump,
                }
            }
        };
    }
    Run {
        machine,
        tape,
        errors,
        done: done_log,
        finished,
        place_lost,
    }
}

fn label(text: &str) -> Result<view::Label, view::ViewError> {
    view::Label::new(text)
}

fn action(
    id: &str,
    text: &str,
    label_text: &str,
    emphasis: view::Emphasis,
) -> Result<view::Action, view::ViewError> {
    let mut a = view::Action::new(
        view::ActionId::new(id)?,
        view::Text::new(text),
        label(label_text)?,
    );
    a.emphasis = emphasis;
    Ok(a)
}

/// The ids of the three answers, which the app's `update` receives.
pub const ACTION_SKIP: &str = "conflict-skip";
pub const ACTION_REPLACE: &str = "conflict-replace";
pub const ACTION_KEEP_BOTH: &str = "conflict-keep-both";

fn side(heading: &str, size: Size) -> view::Side {
    view::Side {
        heading: view::Text::new(heading),
        detail: view::Text::new(format!("{} bytes", size.bytes())),
    }
}

/// The conflict dialog for a question. Its choices are the answers the kernel accepts for the
/// entry, in the order Keep both (suggested), Replace, Skip; Replace is drawn as destructive.
/// The size text is plain bytes until the shared quantity formatting (`alder-domain::quantity`)
/// replaces it.
pub fn question_view(question: &Question) -> Result<view::Conflict, view::ViewError> {
    let mut choices = Vec::new();
    if question.offered.keep_both {
        let mut keep = action(
            ACTION_KEEP_BOTH,
            "Keep both",
            "Keep both files",
            view::Emphasis::Primary,
        )?;
        keep.enabled = true;
        choices.push(keep);
    }
    if question.offered.replace {
        choices.push(action(
            ACTION_REPLACE,
            "Replace",
            "Replace the existing file",
            view::Emphasis::Danger,
        )?);
    }
    if question.offered.skip {
        choices.push(action(
            ACTION_SKIP,
            "Skip",
            "Skip this file",
            view::Emphasis::Plain,
        )?);
    }
    view::Conflict::new(
        view::Text::new(format!("{} already exists", question.name)),
        side("Already here", question.existing.0),
        side("Copying", question.incoming.0),
        choices,
        question
            .more
            .then(|| label("Do this for the remaining conflicts"))
            .transpose()?,
    )
}

/// The answer a pressed action means, if the kernel accepts it for `question`. This is the
/// only place a [`ReplacePermit`] is made. With `apply_to_rest` the same answer is also the
/// rest's.
pub fn decision(question: &Question, pressed: &view::ActionId, apply_to_rest: bool) -> Reply {
    let (answer, rest) = match pressed.as_str() {
        ACTION_SKIP if question.offered.skip => (Answer::Skip, Rest::Skip),
        ACTION_KEEP_BOTH if question.offered.keep_both => (Answer::KeepBoth, Rest::KeepBoth),
        ACTION_REPLACE if question.offered.replace => (
            Answer::Replace(ReplacePermit::Entry(question.entry)),
            Rest::Replace(ReplacePermit::Rest),
        ),
        _ => return None,
    };
    Some((answer, (apply_to_rest && question.more).then_some(rest)))
}

/// The progress ring for a job: how far by bytes (by entries when there are no bytes), with the
/// warning dot while a conflict waits.
pub fn progress_view(op: JobOp, progress: &Progress) -> Result<view::Progress, view::ViewError> {
    let verb = match op {
        JobOp::Copy => "Copying",
        JobOp::Move => "Moving",
        JobOp::Trash => "Moving to Trash",
        JobOp::Delete(_) => "Deleting",
    };
    let fraction = if progress.bytes_total > 0 {
        view::Permille::of(progress.bytes_done, progress.bytes_total)
    } else {
        let done =
            u64::try_from(progress.done.saturating_add(progress.skipped)).unwrap_or(u64::MAX);
        let total = u64::try_from(progress.total).unwrap_or(u64::MAX);
        view::Permille::of(done, total)
    };
    let state = match (fraction, progress.awaiting > 0) {
        (Some(f), true) => view::ProgressState::Attention(f),
        (None, true) => view::ProgressState::Attention(view::Permille::ZERO),
        (Some(f), false) => view::ProgressState::Running(f),
        (None, false) => view::ProgressState::Indeterminate,
    };
    Ok(view::Progress {
        label: label(&format!("{verb} {} items", progress.total))?,
        state,
        detail: Some(view::Text::new(format!(
            "{} of {}",
            progress.done.saturating_add(progress.skipped),
            progress.total
        ))),
    })
}

impl Prepared {
    /// The progress the job starts with, for a ring drawn before the first step.
    pub fn conflicts(&self) -> usize {
        self.conflicts
    }
}
