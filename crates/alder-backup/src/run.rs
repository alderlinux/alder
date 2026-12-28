//! The run machine: one backup or restore as a pure function from the state and an event to the
//! next state and the commands to carry out. One effect is in flight at a time, and Cancel is
//! accepted between any two effects. The caller (`store::drive`) performs each command and feeds
//! back [`Event::Finished`] or [`Event::Failed`].
//!
//! The commands are typed by what they may write (HB5): a backup's commands write only the new
//! tree on the location; a restore's write only Home, the Trash and, through Groves, groves.

use std::collections::{BTreeMap, VecDeque};

use alder_fileops::{Mtime, Name, Path};

use crate::exclude::Exclusions;
use crate::manifest::{self, FileStamp, GroveRecord, Manifest};
use crate::plan::{BackupPlan, BackupStep, RestorePlan, RestoreStep, SkipWhy};
use crate::types::{
    Counts, Failure, GroveState, Job, Outcome, Phase, Progress, RestoreOutcome, Status,
};

/// What the manifest of a run records besides its outcome.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Meta {
    pub created: Mtime,
    pub computer: Name,
    pub home: Path,
    pub groves: Vec<GroveRecord>,
    pub exclusions: Exclusions,
}

/// Why an effect failed, as the caller classifies it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    /// The drive went away. The run stops.
    LocationRemoved,
    /// The location is full. The run stops.
    LocationFull,
    /// Home has no room for what a restore adds. The run stops.
    HomeFull,
    /// One file could not be read: counted and named, and the run goes on.
    Unreadable(Path),
    /// The backup holds something this user cannot read (a file or folder owned by another account
    /// and closed to this one). Found before a restore writes anything; the path is inside the backup's `Home`.
    NotReadable(Path),
    /// Another process already holds the backup destination's exclusive lock (FH3).
    Busy,
    /// Something could not be written, or any other failure. The run stops.
    WriteFailed,
}

/// Where a command writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// `.incoming` on the location: the tree being built.
    Incoming,
    Home,
    Trash,
    /// A grove, created by Groves.
    Groves,
}

/// An effect of a backup run. Nothing in it names Home as a place to write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BackupCommand {
    /// Remove a stale `.incoming` and make an empty one.
    Prepare,
    Step(BackupStep),
    /// Write `backup.json` into the new tree. The text is the finished manifest.
    WriteManifest {
        text: String,
    },
    /// Sync the new tree and make it the backup in one step (the old one swaps into `.incoming`).
    Commit,
    /// Remove the replaced tree.
    RemoveOld,
    /// Remove `.incoming` after a cancel.
    Discard,
}

/// An effect of a restore run. Nothing in it names the backup as a place to write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RestoreCommand {
    Step(RestoreStep),
    /// Ask Groves to create the grove; only for a name no grove has.
    Rebuild(GroveRecord),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Backup(BackupCommand),
    Restore(RestoreCommand),
}

impl Command {
    /// What the command writes.
    pub fn writes(&self) -> Place {
        match self {
            Command::Backup(_) => Place::Incoming,
            Command::Restore(RestoreCommand::Rebuild(_)) => Place::Groves,
            Command::Restore(RestoreCommand::Step(RestoreStep::MoveToTrash { .. })) => Place::Trash,
            Command::Restore(RestoreCommand::Step(_)) => Place::Home,
        }
    }
}

/// What happened, or what to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    StartBackup {
        plan: BackupPlan,
        meta: Meta,
    },
    /// `groves` are the manifest's records, and `taken` the names of the groves that exist now.
    StartRestore {
        plan: RestorePlan,
        groves: Vec<GroveRecord>,
        taken: Vec<Name>,
    },
    /// The command in flight succeeded.
    Finished,
    Failed(Fault),
    /// Groves answered a `Rebuild`.
    Rebuilt(GroveState),
    Cancel,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupRun {
    queue: VecDeque<BackupStep>,
    in_flight: BackupCommand,
    meta: Meta,
    outcome: Outcome,
    files: BTreeMap<Path, FileStamp>,
    done: Counts,
    expected: Counts,
    committed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestoreRun {
    queue: VecDeque<RestoreStep>,
    groves: VecDeque<GroveRecord>,
    taken: Vec<Name>,
    in_flight: Option<RestoreCommand>,
    outcome: RestoreOutcome,
    done: Counts,
    expected: Counts,
    after_trash: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Idle,
    Backup(Box<BackupRun>),
    Restore(Box<RestoreRun>),
    /// The last job ended: this is its status.
    Ended(Status),
}

impl State {
    /// The status the port reports, once there is one.
    pub fn status(&self) -> Option<Status> {
        match self {
            State::Idle => None,
            State::Backup(r) => Some(Status::Running(Job::BackingUp, r.progress())),
            State::Restore(r) => Some(Status::Running(Job::Restoring, r.progress())),
            State::Ended(s) => Some(s.clone()),
        }
    }

    pub fn is_running(&self) -> bool {
        matches!(self, State::Backup(_) | State::Restore(_))
    }
}

fn add(c: &mut Counts, files: u64, bytes: alder_fileops::Size) {
    c.files = c.files.saturating_add(files);
    c.bytes = c
        .bytes
        .checked_add(bytes)
        .unwrap_or(alder_fileops::Size::new(u64::MAX));
}

fn reason(fault: &Fault) -> Failure {
    match fault {
        Fault::LocationRemoved => Failure::LocationRemoved,
        Fault::LocationFull => Failure::LocationFull,
        Fault::HomeFull => Failure::HomeFull,
        Fault::NotReadable(_) => Failure::NotReadable,
        Fault::Busy | Fault::Unreadable(_) | Fault::WriteFailed => Failure::Io,
    }
}

impl BackupRun {
    fn progress(&self) -> Progress {
        let phase = match self.in_flight {
            BackupCommand::Prepare => Phase::Scanning,
            BackupCommand::Step(_) => Phase::Copying,
            BackupCommand::WriteManifest { .. }
            | BackupCommand::Commit
            | BackupCommand::RemoveOld
            | BackupCommand::Discard => Phase::Finishing,
        };
        Progress {
            phase,
            done: self.done,
            expected: Some(self.expected),
        }
    }

    fn failed(&self, fault: &Fault) -> State {
        State::Ended(Status::Failed {
            job: Job::BackingUp,
            reason: reason(fault),
            progress: Some(self.progress()),
        })
    }

    /// Starts the next effect, or the manifest when the steps are done.
    fn advance(mut self) -> (State, Vec<Command>) {
        let next = match self.queue.pop_front() {
            Some(step) => BackupCommand::Step(step),
            None => BackupCommand::WriteManifest {
                text: manifest::render(&Manifest {
                    created: self.meta.created,
                    computer: self.meta.computer.clone(),
                    home: self.meta.home.clone(),
                    groves: self.meta.groves.clone(),
                    exclusions: self.meta.exclusions.clone(),
                    outcome: self.outcome.clone(),
                    files: self.files.clone(),
                }),
            },
        };
        self.in_flight = next.clone();
        (State::Backup(Box::new(self)), vec![Command::Backup(next)])
    }

    fn account(&mut self) {
        if let BackupCommand::Step(step) = &self.in_flight {
            match step {
                BackupStep::Copy {
                    path,
                    size,
                    ctime,
                    inode,
                    ..
                } => {
                    add(&mut self.outcome.copied, 1, *size);
                    add(&mut self.done, 1, *size);
                    if ctime.is_some() || inode.is_some() {
                        self.files.insert(
                            path.clone(),
                            FileStamp {
                                ctime: *ctime,
                                inode: *inode,
                            },
                        );
                    }
                }
                BackupStep::Link {
                    path,
                    size,
                    ctime,
                    inode,
                } => {
                    add(&mut self.outcome.unchanged, 1, *size);
                    add(&mut self.done, 1, *size);
                    if ctime.is_some() || inode.is_some() {
                        self.files.insert(
                            path.clone(),
                            FileStamp {
                                ctime: *ctime,
                                inode: *inode,
                            },
                        );
                    }
                }
                BackupStep::MakeFolder { .. } | BackupStep::StoreLink { .. } => {}
            }
        }
    }

    fn on(mut self, event: Event) -> (State, Vec<Command>) {
        match event {
            Event::Cancel if self.committed => (State::Backup(Box::new(self)), vec![]),
            Event::Cancel => (
                State::Ended(Status::Failed {
                    job: Job::BackingUp,
                    reason: Failure::Cancelled,
                    progress: Some(self.progress()),
                }),
                vec![Command::Backup(BackupCommand::Discard)],
            ),
            Event::Finished => match self.in_flight.clone() {
                BackupCommand::Prepare | BackupCommand::Step(_) => {
                    self.account();
                    self.advance()
                }
                BackupCommand::WriteManifest { .. } => {
                    self.in_flight = BackupCommand::Commit;
                    (
                        State::Backup(Box::new(self)),
                        vec![Command::Backup(BackupCommand::Commit)],
                    )
                }
                BackupCommand::Commit => {
                    self.committed = true;
                    self.in_flight = BackupCommand::RemoveOld;
                    (
                        State::Backup(Box::new(self)),
                        vec![Command::Backup(BackupCommand::RemoveOld)],
                    )
                }
                BackupCommand::RemoveOld | BackupCommand::Discard => self.done_state(),
            },
            Event::Failed(fault) => match (&self.in_flight, fault) {
                (
                    BackupCommand::Step(BackupStep::Copy { path, size, .. }),
                    Fault::Unreadable(_),
                ) => {
                    let (path, size) = (path.clone(), *size);
                    self.outcome.unreadable.push(path);
                    add(&mut self.done, 1, size);
                    self.advance()
                }
                // The new backup is in place; what is left over is removed by the next run.
                (BackupCommand::RemoveOld, _) => self.done_state(),
                (_, fault) => (self.failed(&fault), vec![]),
            },
            Event::StartBackup { .. } | Event::StartRestore { .. } | Event::Rebuilt(_) => {
                (State::Backup(Box::new(self)), vec![])
            }
        }
    }

    fn done_state(self) -> (State, Vec<Command>) {
        (
            State::Ended(Status::Done {
                at: self.meta.created,
                outcome: self.outcome,
            }),
            vec![],
        )
    }
}

impl RestoreRun {
    fn progress(&self) -> Progress {
        let phase = if matches!(self.in_flight, Some(RestoreCommand::Rebuild(_))) {
            Phase::Rebuilding
        } else {
            Phase::Restoring
        };
        Progress {
            phase,
            done: self.done,
            expected: Some(self.expected),
        }
    }

    fn failed(&self, reason: Failure) -> State {
        State::Ended(Status::Failed {
            job: Job::Restoring,
            reason,
            progress: Some(self.progress()),
        })
    }

    fn advance(mut self) -> (State, Vec<Command>) {
        while let Some(step) = self.queue.pop_front() {
            if let RestoreStep::Skip { size, why, .. } = &step {
                if let (Some(size), SkipWhy::Kept) = (size, why) {
                    add(&mut self.outcome.kept, 1, *size);
                }
                continue;
            }
            let cmd = RestoreCommand::Step(step);
            self.in_flight = Some(cmd.clone());
            return (State::Restore(Box::new(self)), vec![Command::Restore(cmd)]);
        }
        while let Some(record) = self.groves.pop_front() {
            if self.taken.contains(&record.name) {
                self.outcome.groves.push((record.name, GroveState::Skipped));
                continue;
            }
            self.taken.push(record.name.clone());
            let cmd = RestoreCommand::Rebuild(record);
            self.in_flight = Some(cmd.clone());
            return (State::Restore(Box::new(self)), vec![Command::Restore(cmd)]);
        }
        self.in_flight = None;
        (State::Ended(Status::Restored(self.outcome)), vec![])
    }

    fn account(&mut self) {
        let Some(RestoreCommand::Step(step)) = &self.in_flight else {
            return;
        };
        match step {
            RestoreStep::MoveToTrash { .. } => self.after_trash = true,
            RestoreStep::Add { size, .. } => {
                let (size, replaced) = (*size, self.after_trash);
                add(&mut self.done, 1, size);
                if replaced {
                    add(&mut self.outcome.replaced, 1, size);
                } else {
                    add(&mut self.outcome.added, 1, size);
                }
                self.after_trash = false;
            }
            RestoreStep::MakeFolder { .. }
            | RestoreStep::AddLink { .. }
            | RestoreStep::Skip { .. } => self.after_trash = false,
        }
    }

    fn on(mut self, event: Event) -> (State, Vec<Command>) {
        match event {
            Event::Cancel => (self.failed(Failure::Cancelled), vec![]),
            Event::Finished => match self.in_flight.clone() {
                Some(RestoreCommand::Rebuild(r)) => {
                    self.outcome.groves.push((r.name, GroveState::Running));
                    self.advance()
                }
                _ => {
                    self.account();
                    self.advance()
                }
            },
            Event::Rebuilt(state) => match self.in_flight.clone() {
                Some(RestoreCommand::Rebuild(r)) => {
                    self.outcome.groves.push((r.name, state));
                    self.advance()
                }
                _ => (State::Restore(Box::new(self)), vec![]),
            },
            Event::Failed(fault) => match (self.in_flight.clone(), fault) {
                (Some(RestoreCommand::Step(RestoreStep::Add { .. })), Fault::Unreadable(_)) => {
                    self.advance()
                }
                (Some(RestoreCommand::Rebuild(r)), fault) => {
                    self.outcome
                        .groves
                        .push((r.name, GroveState::Failed(format!("{fault:?}"))));
                    self.advance()
                }
                (_, fault) => (self.failed(reason(&fault)), vec![]),
            },
            Event::StartBackup { .. } | Event::StartRestore { .. } => {
                (State::Restore(Box::new(self)), vec![])
            }
        }
    }
}

/// The run machine. Total: an event that makes no sense in the state changes nothing.
pub fn step(state: State, event: Event) -> (State, Vec<Command>) {
    match (state, event) {
        (State::Idle | State::Ended(_), Event::StartBackup { plan, meta }) => {
            let (copied, linked) = plan.expected();
            let mut expected = copied;
            add(&mut expected, linked.files, linked.bytes);
            let outcome = Outcome {
                left_out: plan.left_out,
                ..Outcome::default()
            };
            let run = BackupRun {
                queue: plan.steps.into(),
                in_flight: BackupCommand::Prepare,
                meta,
                outcome,
                files: BTreeMap::new(),
                done: Counts::default(),
                expected,
                committed: false,
            };
            (
                State::Backup(Box::new(run)),
                vec![Command::Backup(BackupCommand::Prepare)],
            )
        }
        (
            State::Idle | State::Ended(_),
            Event::StartRestore {
                plan,
                groves,
                taken,
            },
        ) => {
            let mut expected = Counts::default();
            for s in &plan.steps {
                if let RestoreStep::Add { size, .. } = s {
                    add(&mut expected, 1, *size);
                }
            }
            RestoreRun {
                queue: plan.steps.into(),
                groves: groves.into(),
                taken,
                in_flight: None,
                outcome: RestoreOutcome::default(),
                done: Counts::default(),
                expected,
                after_trash: false,
            }
            .advance()
        }
        (State::Backup(run), event) => run.on(event),
        (State::Restore(run), event) => run.on(event),
        (state, _) => (state, vec![]),
    }
}
