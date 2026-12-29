//! Ending what a row names (14e). End asks the windows of the row's processes
//! to close, as their title bars' buttons do, so that an app can put up its own
//! question about unsaved work. Only where those processes have no window is
//! each asked to terminate by signal. Force quit is offered only for processes
//! still running ten seconds after they were asked. A sans-IO machine over one
//! [`alder_proc`] end machine per process.
//!
//! A row with windows sends no signal to its other processes: they are the
//! app's own helpers, and terminating them under it would lose the work the
//! question is about.
//!
//! A row is turned into processes once, at the press, and they are carried as
//! [`ProcessRef`]s (pid and start time). Nothing here looks a row up again, so a
//! refresh, a sort, a search or a reused pid cannot retarget a signal.
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};

use alder_proc::end::{self, EndCommand, EndEvent, EndState, ForceQuitPermit, offered};
use alder_proc::machine::Uid;
use alder_proc::{Delivery, Millis, ProcessRef, Signal};
use alder_view::{
    Action, ActionId, Chip, Confirm, Emphasis, Label, Text, Tone, UsageRow, ViewError,
};

use crate::ProcessGroup;

/// Which row of the tree or flat process list: a group, a command row, or one process.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct RowKey {
    /// The app, grove, unnamed containers or system.
    pub group: ProcessGroup,
    /// The whole command of a child row, never shown.
    pub command: Option<String>,
    /// Exact process identity for a row in All processes (`14m`).
    pub process: Option<ProcessRef>,
}

/// What End on one row would act on, as of the reading that drew it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    /// The row.
    pub row: RowKey,
    /// The row's name, for the dialog.
    pub title: String,
    /// Each process and its owner, where known.
    pub processes: Vec<(ProcessRef, Option<Uid>)>,
    /// Monitor's own user, without whom nothing is signalled.
    pub viewer: Option<Uid>,
}

/// Who delivers a signal (MN5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    /// The user's own process: no password.
    User,
    /// Anyone else's: the administrator's service, which asks for a password.
    Admin,
}

/// One press of End.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct JobId(u64);

/// What a delivery came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Sent, or the process was already gone.
    Delivered(Delivery),
    /// Refused, cancelled at the password, or the sender failed. Nothing was sent.
    Refused,
}

/// Input to the machine. Times are on a monotonic clock.
#[derive(Clone, Debug)]
pub enum Event {
    /// The person pressed End on a row: what it named when it was pressed.
    End(Target),
    /// The app finished one [`Command::CloseWindows`].
    Asked {
        /// Its job.
        job: JobId,
        /// How many windows were asked to close, or nothing where the window
        /// list could not be read, and so nothing was asked.
        windows: Option<usize>,
        /// When.
        now: Millis,
    },
    /// The app finished one [`Command::Look`].
    Looked {
        /// Its job.
        job: JobId,
        /// Windows its processes still have, where it could be read.
        windows: Option<usize>,
    },
    /// The app finished one [`Command::Send`].
    Delivered {
        /// Its job.
        job: JobId,
        /// Its process.
        process: ProcessRef,
        /// The signal that was sent for.
        signal: Signal,
        /// How it went.
        outcome: Outcome,
        /// When.
        now: Millis,
    },
    /// A reading of the process table.
    Observed {
        /// When.
        now: Millis,
        /// Every process in it.
        alive: BTreeSet<ProcessRef>,
    },
    /// The person pressed the row's Force quit, after keeping waiting.
    Review(JobId),
    /// The dialog's Force quit, the only place a permit is made.
    ForceQuit {
        /// The job the dialog was about.
        job: JobId,
        /// One permit for each process the dialog counted.
        permits: Vec<ForceQuitPermit>,
        /// When.
        now: Millis,
    },
}

/// Work for the app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Ask every window of these processes to close and report
    /// [`Event::Asked`].
    CloseWindows {
        /// The job.
        job: JobId,
        /// Whose windows.
        processes: Vec<ProcessRef>,
    },
    /// Count these processes' windows and report [`Event::Looked`].
    Look {
        /// The job.
        job: JobId,
        /// Whose windows.
        processes: Vec<ProcessRef>,
    },
    /// Deliver one signal and report [`Event::Delivered`].
    Send {
        /// The job.
        job: JobId,
        /// Exactly this process.
        process: ProcessRef,
        /// By whom.
        route: Route,
        /// Terminate, or Kill after the dialog.
        signal: Signal,
    },
    /// Show [`Ending::offer`].
    Offer(JobId),
    /// Say that something could not be ended.
    Refused(String),
}

/// How a row being ended is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    /// Its job.
    pub job: JobId,
    /// Whole seconds since it was last asked, once it has been.
    pub asked: Option<u64>,
    /// Processes of the job still running.
    pub processes: usize,
    /// Force quit may be asked for.
    pub force_quit: bool,
}

/// What the row's one button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowAction {
    /// Ask the row's processes to terminate.
    End,
    /// Asked, and not yet ten seconds ago.
    Waiting,
    /// Show the dialog again.
    ForceQuit(JobId),
}

impl RowAction {
    /// The button's words.
    pub fn text(self) -> &'static str {
        match self {
            Self::End => "End",
            Self::Waiting => "Ending",
            Self::ForceQuit(_) => "Force quit…",
        }
    }
}

/// The dialog of `14e`, and the processes its Force quit permits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    /// "Keep waiting" first, then "Force quit".
    pub confirm: Confirm,
    /// What the dialog counted.
    pub processes: Vec<ProcessRef>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Process {
    route: Route,
    end: EndState,
    /// A signal waiting to be delivered, and whether the app has it.
    send: Option<(Signal, bool)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Job {
    row: RowKey,
    title: String,
    processes: BTreeMap<ProcessRef, Process>,
    asked: Option<Millis>,
    offered: bool,
    /// Asked by closing windows, not by signal.
    windowed: bool,
    /// Windows left at the last look.
    open: Option<usize>,
}

/// Every End in progress.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ending {
    jobs: BTreeMap<JobId, Job>,
    next: u64,
    now: Millis,
}

impl Job {
    /// The user's own go at once. The administrator's go one at a time, so a
    /// cancelled password stops the rest.
    fn pump(&mut self, id: JobId) -> Vec<Command> {
        let mut admin_busy = self
            .processes
            .values()
            .any(|p| p.route == Route::Admin && p.send.is_some_and(|(_, sent)| sent));
        let mut commands = Vec::new();
        for (&process, p) in &mut self.processes {
            let Some((signal, false)) = p.send else {
                continue;
            };
            if p.route == Route::Admin {
                if admin_busy {
                    continue;
                }
                admin_busy = true;
            }
            p.send = Some((signal, true));
            commands.push(Command::Send {
                job: id,
                process,
                route: p.route,
                signal,
            });
        }
        commands
    }

    /// What to do before showing the dialog.
    fn look(&self, id: JobId) -> Command {
        if self.windowed {
            Command::Look {
                job: id,
                processes: self.processes.keys().copied().collect(),
            }
        } else {
            Command::Offer(id)
        }
    }

    fn may_force(&self) -> bool {
        self.processes.values().all(|p| p.send.is_none())
            && self
                .processes
                .iter()
                .any(|(&r, p)| offered(p.end, r).force_quit)
    }
}

impl Ending {
    /// Advance the machine.
    pub fn step(&mut self, event: Event) -> Vec<Command> {
        match event {
            Event::End(target) => self.end(target),
            Event::Asked { job, windows, now } => self.asked(job, windows, now),
            Event::Looked { job, windows } => self.looked(job, windows),
            Event::Delivered {
                job,
                process,
                signal,
                outcome,
                now,
            } => self.delivered(job, process, signal, outcome, now),
            Event::Observed { now, alive } => self.observed(now, &alive),
            Event::Review(job) => self
                .jobs
                .get(&job)
                .filter(|j| j.may_force())
                .map(|j| vec![j.look(job)])
                .unwrap_or_default(),
            Event::ForceQuit { job, permits, now } => self.force(job, &permits, now),
        }
    }

    fn end(&mut self, target: Target) -> Vec<Command> {
        let Some(viewer) = target.viewer else {
            return vec![Command::Refused(target.title)];
        };
        let taken: BTreeSet<ProcessRef> = self
            .jobs
            .values()
            .flat_map(|j| j.processes.keys().copied())
            .collect();
        let processes: BTreeMap<ProcessRef, Process> = target
            .processes
            .into_iter()
            .filter(|(r, _)| !taken.contains(r))
            .filter_map(|(r, owner)| {
                let route = if owner? == viewer {
                    Route::User
                } else {
                    Route::Admin
                };
                Some((
                    r,
                    Process {
                        route,
                        end: EndState::Idle,
                        send: None,
                    },
                ))
            })
            .collect();
        if processes.is_empty() {
            return Vec::new();
        }
        let id = JobId(self.next);
        self.next = self.next.saturating_add(1);
        let asked = processes.keys().copied().collect();
        self.jobs.insert(
            id,
            Job {
                row: target.row,
                title: target.title,
                processes,
                asked: None,
                offered: false,
                windowed: false,
                open: None,
            },
        );
        vec![Command::CloseWindows {
            job: id,
            processes: asked,
        }]
    }

    fn asked(&mut self, id: JobId, windows: Option<usize>, now: Millis) -> Vec<Command> {
        self.now = self.now.max(now);
        let Some(job) = self.jobs.get_mut(&id) else {
            return Vec::new();
        };
        let unasked = |p: &Process| p.end == EndState::Idle && p.send.is_none();
        if job.windowed || !job.processes.values().all(unasked) {
            return Vec::new();
        }
        match windows {
            // Without the list it is unknown whether a signal would lose work.
            None => {
                let title = job.title.clone();
                self.jobs.remove(&id);
                vec![Command::Refused(title)]
            }
            Some(0) => {
                for p in job.processes.values_mut() {
                    p.send = Some((Signal::Terminate, false));
                }
                job.pump(id)
            }
            Some(_) => {
                job.windowed = true;
                job.asked = Some(now);
                for (&process, p) in &mut job.processes {
                    let request = EndEvent::EndRequested { process, now };
                    p.end = end::step(p.end, request).0;
                }
                Vec::new()
            }
        }
    }

    fn looked(&mut self, id: JobId, windows: Option<usize>) -> Vec<Command> {
        let Some(job) = self.jobs.get_mut(&id).filter(|j| j.may_force()) else {
            return Vec::new();
        };
        job.open = windows;
        vec![Command::Offer(id)]
    }

    fn delivered(
        &mut self,
        id: JobId,
        process: ProcessRef,
        signal: Signal,
        outcome: Outcome,
        now: Millis,
    ) -> Vec<Command> {
        self.now = self.now.max(now);
        let Some(job) = self.jobs.get_mut(&id) else {
            return Vec::new();
        };
        let Some(p) = job.processes.get_mut(&process) else {
            return job.pump(id);
        };
        if p.send != Some((signal, true)) {
            return Vec::new();
        }
        p.send = None;
        let mut commands = Vec::new();
        match outcome {
            Outcome::Delivered(Delivery::Sent) => {
                if signal == Signal::Terminate {
                    // The ten seconds run from delivery, not from the press:
                    // a password may have been typed in between.
                    let request = EndEvent::EndRequested { process, now };
                    p.end = end::step(p.end, request).0;
                    job.asked = Some(now);
                }
            }
            Outcome::Delivered(Delivery::Gone) => {
                job.processes.remove(&process);
            }
            Outcome::Refused => {
                let route = p.route;
                job.processes.remove(&process);
                if route == Route::Admin {
                    job.processes
                        .retain(|_, p| p.route != Route::Admin || p.send.is_none());
                }
                commands.push(Command::Refused(job.title.clone()));
            }
        }
        commands.extend(job.pump(id));
        if job.processes.is_empty() {
            self.jobs.remove(&id);
        }
        commands
    }

    fn observed(&mut self, now: Millis, alive: &BTreeSet<ProcessRef>) -> Vec<Command> {
        self.now = self.now.max(now);
        let mut commands = Vec::new();
        for (&id, job) in &mut self.jobs {
            job.processes.retain(|r, _| alive.contains(r));
            for p in job.processes.values_mut() {
                let seen = EndEvent::Observed { now, present: true };
                p.end = end::step(p.end, seen).0;
            }
            commands.extend(job.pump(id));
            if !job.offered && job.may_force() {
                job.offered = true;
                commands.push(job.look(id));
            }
        }
        self.jobs.retain(|_, j| !j.processes.is_empty());
        commands
    }

    fn force(&mut self, id: JobId, permits: &[ForceQuitPermit], now: Millis) -> Vec<Command> {
        self.now = self.now.max(now);
        let Some(job) = self.jobs.get_mut(&id) else {
            return Vec::new();
        };
        for (&process, p) in &mut job.processes {
            let permit = permits
                .iter()
                .copied()
                .find(|g| *g == ForceQuitPermit::confirmed(process));
            let request = EndEvent::ForceQuitRequested {
                process,
                now,
                permit,
            };
            let (end, command) = end::step(p.end, request);
            p.end = end;
            if let Some(command @ EndCommand::Kill(_)) = command {
                p.send = Some((command.signal().1, false));
            }
        }
        job.pump(id)
    }

    /// Mark a row being ended ("Ending · asked to close 10 s ago") and say what
    /// its button does.
    pub fn decorate(&self, row: &RowKey, view: &mut UsageRow) -> RowAction {
        let Some(status) = self.status(row) else {
            return RowAction::End;
        };
        view.chip = Some(Chip::Pill {
            tone: Tone::Warn,
            text: Text::new("Ending"),
        });
        let count = match status.processes {
            1 => "1 process".to_owned(),
            n => format!("{n} processes"),
        };
        view.detail = Some(Text::new(match status.asked {
            Some(seconds) => format!("asked to close {seconds} s ago · {count}"),
            None => format!("being asked to close · {count}"),
        }));
        if status.force_quit {
            RowAction::ForceQuit(status.job)
        } else {
            RowAction::Waiting
        }
    }

    /// A job whose Force quit may be asked for.
    pub fn offerable(&self) -> Option<JobId> {
        self.jobs
            .iter()
            .find(|(_, j)| j.may_force())
            .map(|(&id, _)| id)
    }

    /// The job ending this row, if one is.
    pub fn job_of(&self, row: &RowKey) -> Option<JobId> {
        self.status(row).map(|s| s.job)
    }

    /// How the row is being ended, if it is.
    pub fn status(&self, row: &RowKey) -> Option<Status> {
        let (&id, job) = self.jobs.iter().find(|(_, j)| &j.row == row)?;
        Some(Status {
            job: id,
            asked: job
                .asked
                .map(|at| self.now.saturating_sub(at).get().div_euclid(1_000)),
            processes: job.processes.len(),
            force_quit: job.may_force(),
        })
    }

    /// How one process is being ended (whether started from its own row or its group).
    pub fn status_of_process(&self, process: ProcessRef) -> Option<Status> {
        let (&id, job) = self
            .jobs
            .iter()
            .find(|(_, j)| j.processes.contains_key(&process))?;
        Some(Status {
            job: id,
            asked: job
                .asked
                .map(|at| self.now.saturating_sub(at).get().div_euclid(1_000)),
            processes: job.processes.len(),
            force_quit: job.may_force(),
        })
    }

    /// The dialog for a job whose Force quit may be asked for.
    ///
    /// # Errors
    /// Returns a [`ViewError`] if the words do not make a valid dialog.
    pub fn offer(&self, id: JobId) -> Result<Option<Offer>, ViewError> {
        let Some(job) = self.jobs.get(&id).filter(|j| j.may_force()) else {
            return Ok(None);
        };
        let processes: Vec<ProcessRef> = job
            .processes
            .iter()
            .filter(|&(&r, p)| offered(p.end, r).force_quit)
            .map(|(&r, _)| r)
            .collect();
        let seconds = job
            .asked
            .map_or(0, |at| self.now.saturating_sub(at).get().div_euclid(1_000));
        let title = &job.title;
        let stops = match processes.len() {
            1 => "its process".to_owned(),
            n => format!("its {n} processes"),
        };
        let action = |id: &str, text: &str| -> Result<Action, ViewError> {
            Ok(Action::new(
                ActionId::new(id)?,
                Text::new(text),
                Label::new(text)?,
            ))
        };
        // A window still there may be the app's own question, not a hang.
        let question = if job.windowed && job.open != Some(0) {
            " It may be asking you something, such as whether to save: look at its window first."
        } else {
            ""
        };
        let confirm = Confirm::new(
            Text::new(format!("{title} isn’t closing")),
            Text::new(format!(
                "It was asked to close {seconds} seconds ago and is still running.{question} \
                 Force quit stops {stops} at once; anything unsaved in {title} is lost."
            )),
            action("force", "Force quit")?.with_emphasis(Emphasis::Danger),
            action("keep", "Keep waiting")?,
        )?;
        Ok(Some(Offer { confirm, processes }))
    }
}
