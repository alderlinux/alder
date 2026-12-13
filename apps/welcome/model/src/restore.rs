//! "Restore from a backup" (#573): the four steps of the dialog the mockups `m2-2b`, `m2-2c` and
//! `13f` draw, as a reducer over what `alder-backup`'s port answers. Choose the backup, see what
//! will happen, watch it, read the result.
//!
//! Nothing is written until the person has answered the one question that files which differ ask
//! (HB2): [`Restore::can_restore`] is false until they have, and the [`Choice`] the command carries
//! is made by `alder_backup::choose` from that answer and from nothing else.

use alder_backup::{
    Answer, BackupError, BackupId, Choice, Failure, Found, GroveState, Job, Progress,
    RestoreOutcome, RestorePreview, Status, choose,
};

/// Which of the four steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// 1 of 4: the backups found on the connected drives.
    Choose,
    /// 2 of 4: what will happen, and the one question.
    Review,
    /// 3 of 4: the files, then each grove.
    Running,
    /// 4 of 4: the result.
    Done,
}

/// What a look at the connected drives found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scan {
    /// How many drives were looked at.
    pub drives: usize,
    /// The backups on them, newest first.
    pub found: Vec<Found>,
}

/// How a run ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ending {
    /// It finished, with this outcome.
    Restored(RestoreOutcome),
    /// It did not, and how far it got.
    Failed(Failure, Option<Progress>),
}

/// The dialog's state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Restore {
    /// The step shown.
    pub step: Step,
    /// What the last look at the drives found, or `None` while it is under way.
    pub scan: Option<Scan>,
    /// The backup chosen in step 1.
    pub selected: Option<BackupId>,
    /// What a restore of it would do, once asked for.
    pub preview: Option<RestorePreview>,
    /// The answer to the one question, once given. Never preselected.
    pub answer: Option<Answer>,
    /// A refusal to show: a backup that cannot be read, a start that failed.
    pub problem: Option<BackupError>,
    /// How far the run is.
    pub progress: Option<Progress>,
    /// How it ended.
    pub ending: Option<Ending>,
    /// The restore was started and its status is now followed.
    pub started: bool,
}

impl Default for Restore {
    fn default() -> Self {
        Self {
            step: Step::Choose,
            scan: None,
            selected: None,
            preview: None,
            answer: None,
            problem: None,
            progress: None,
            ending: None,
            started: false,
        }
    }
}

impl Restore {
    /// The backup chosen, if it is among those found.
    pub fn chosen(&self) -> Option<&Found> {
        let id = self.selected?;
        self.scan.as_ref()?.found.iter().find(|f| f.id == id)
    }

    /// Restore may be pressed: a preview is in hand, and if files differ the question is answered.
    pub fn can_restore(&self) -> bool {
        self.step == Step::Review
            && self
                .preview
                .as_ref()
                .is_some_and(|p| !p.needs_choice() || self.answer.is_some())
    }
}

/// What happened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The dialog opened: look at the drives.
    Opened,
    /// A drive came or went: look again.
    DrivesChanged,
    /// The look at the drives is done.
    Scanned(Scan),
    /// A backup was picked in step 1.
    Selected(BackupId),
    /// Next in step 1.
    NextPressed,
    /// The service answered a preview.
    Previewed(BackupId, Result<RestorePreview, BackupError>),
    /// The person answered the question.
    Answered(Answer),
    /// Restore in step 2.
    RestorePressed,
    /// The service took the restore, or refused it.
    Started(Result<(), BackupError>),
    /// The service's status changed.
    StatusChanged(Status),
    /// Cancel.
    CancelPressed,
    /// Back from step 2 to step 1.
    BackPressed,
    /// Done in step 4.
    DonePressed,
    /// A restore that this dialog did not start is running (the dialog was closed and opened
    /// again, or Welcome was): follow it.
    Attached(Status),
    /// Open Groves, from the result.
    OpenGrovesPressed,
}

/// What the app should do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Look at the connected drives for backups.
    Scan,
    /// Ask what a restore of this backup would do.
    Preview(BackupId),
    /// Start the restore.
    Start(BackupId, Option<Choice>),
    /// Stop the running job.
    CancelJob,
    /// Ask whether a restore is already running.
    CheckRunning,
    /// Open the Groves app.
    OpenGroves,
    /// Close the dialog.
    Close,
}

/// The reducer.
pub fn step(mut s: Restore, event: Event) -> (Restore, Vec<Command>) {
    let mut out = Vec::new();
    match event {
        Event::Opened => {
            s = Restore::default();
            out.push(Command::Scan);
            out.push(Command::CheckRunning);
        }
        Event::DrivesChanged => {
            if s.step == Step::Choose {
                s.scan = None;
                out.push(Command::Scan);
            }
        }
        Event::Scanned(scan) => {
            if s.step == Step::Choose {
                // The choice stays only if that backup is still there; the newest is not
                // preselected for the person: Next waits for a pick unless there is just one.
                let keep = s
                    .selected
                    .filter(|id| scan.found.iter().any(|f| f.id == *id));
                s.selected = keep.or(match scan.found.as_slice() {
                    [only] => Some(only.id),
                    _ => None,
                });
                s.scan = Some(scan);
            }
        }
        Event::Selected(id) => {
            if s.step == Step::Choose
                && s.scan
                    .as_ref()
                    .is_some_and(|c| c.found.iter().any(|f| f.id == id))
            {
                s.selected = Some(id);
                s.problem = None;
            }
        }
        Event::NextPressed => {
            if let (Step::Choose, Some(id)) = (s.step, s.selected) {
                s.problem = None;
                s.preview = None;
                s.answer = None;
                out.push(Command::Preview(id));
            }
        }
        Event::Previewed(id, result) => {
            if s.step == Step::Choose && s.selected == Some(id) {
                match result {
                    Ok(preview) => {
                        s.preview = Some(preview);
                        s.step = Step::Review;
                    }
                    Err(e) => s.problem = Some(e),
                }
            }
        }
        Event::Answered(a) => {
            if s.step == Step::Review {
                s.answer = Some(a);
            }
        }
        Event::BackPressed => {
            if s.step == Step::Review {
                s.step = Step::Choose;
                s.preview = None;
                s.answer = None;
                s.problem = None;
            }
        }
        Event::RestorePressed => {
            if s.can_restore()
                && let Some(id) = s.selected
            {
                s.problem = None;
                s.step = Step::Running;
                s.progress = None;
                s.ending = None;
                s.started = false;
                out.push(Command::Start(id, s.answer.map(choose)));
            }
        }
        Event::Started(result) => {
            if s.step == Step::Running {
                match result {
                    Ok(()) => s.started = true,
                    Err(e) => {
                        s.problem = Some(e);
                        s.step = Step::Review;
                    }
                }
            }
        }
        Event::StatusChanged(status) => {
            if s.step == Step::Running && s.started {
                match status {
                    Status::Running(Job::Restoring, progress) => s.progress = Some(progress),
                    Status::Restored(outcome) => {
                        s.ending = Some(Ending::Restored(outcome));
                        s.step = Step::Done;
                    }
                    Status::Failed {
                        job: Job::Restoring,
                        reason,
                        progress,
                    } => {
                        s.ending = Some(Ending::Failed(reason, progress));
                        s.step = Step::Done;
                    }
                    // A backup's status is not this restore's.
                    Status::NeverBackedUp
                    | Status::LocationNotConnected
                    | Status::Done { .. }
                    | Status::Running(Job::BackingUp, _)
                    | Status::Failed {
                        job: Job::BackingUp,
                        ..
                    } => {}
                }
            }
        }
        Event::CancelPressed => match s.step {
            Step::Running => out.push(Command::CancelJob),
            Step::Choose | Step::Review => out.push(Command::Close),
            Step::Done => {}
        },
        Event::Attached(status) => {
            if s.step == Step::Choose
                && let Status::Running(Job::Restoring, progress) = status
            {
                s.step = Step::Running;
                s.started = true;
                s.progress = Some(progress);
                s.ending = None;
                s.problem = None;
            }
        }
        Event::OpenGrovesPressed => {
            if s.step == Step::Done {
                out.push(Command::OpenGroves);
            }
        }
        Event::DonePressed => {
            if s.step == Step::Done {
                out.push(Command::Close);
            }
        }
    }
    (s, out)
}

/// How a grove came out, in the words of the result list.
pub fn grove_words(state: &GroveState) -> String {
    match state {
        GroveState::Running => "Running".to_owned(),
        GroveState::Skipped => "Skipped: a grove with this name already exists.".to_owned(),
        GroveState::Failed(why) => why.clone(),
    }
}
