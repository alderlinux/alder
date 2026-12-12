//! `FakeBackup` and `FakeGroveSource`: scripted from a literal description, for app models,
//! fixtures and the claims.

use std::cell::RefCell;
use std::rc::Rc;

use alder_fileops::{Mtime, Name, Path, Size};

use crate::manifest::GroveRecord;
use crate::port::{Backup, Change, GroveSource, SourceError, Subscription};
use crate::restore::{Choice, RestorePreview};
use crate::types::{
    BackupError, BackupId, Counts, Failure, Found, GroveState, Job, Location, Outcome, Phase,
    Progress, Reason, RestoreOutcome, Settings, Status, Suitability,
};

/// One backup the fake "finds" at a location, with what its restore will do.
#[derive(Clone, Debug)]
pub struct Stored {
    pub location: Location,
    pub found: Found,
    pub preview: RestorePreview,
    /// The status `restore` leaves behind. Use [`Status::Running`] to stay in progress.
    pub after_restore: Status,
}

/// The fake's starting state: a literal description. Build with the state constructors.
#[derive(Clone, Debug)]
pub struct Fixture {
    pub settings: Settings,
    pub status: Status,
    /// What `check` answers for a location; one not listed is suitable.
    pub suitability: Vec<(Location, Suitability)>,
    /// Locations whose drive is connected; one not listed is not.
    pub connected: Vec<Location>,
    pub stored: Vec<Stored>,
    /// The status `back_up_now` leaves behind.
    pub after_back_up: Status,
}

fn counts(files: u64, bytes: u64) -> Counts {
    Counts {
        files,
        bytes: Size::new(bytes),
    }
}

/// A progress partway through the copy: a fifth done.
pub fn half_way(job: Job) -> Progress {
    Progress {
        phase: if job == Job::BackingUp {
            Phase::Copying
        } else {
            Phase::Restoring
        },
        done: counts(1_200, 6_000_000),
        expected: Some(counts(6_000, 30_000_000)),
    }
}

impl Fixture {
    /// Never set up: no location, never backed up.
    pub fn never_set_up() -> Self {
        Self {
            settings: Settings::default(),
            status: Status::NeverBackedUp,
            suitability: Vec::new(),
            connected: Vec::new(),
            stored: Vec::new(),
            after_back_up: Status::Done {
                at: Mtime::new(1_000),
                outcome: Outcome {
                    copied: counts(6_000, 30_000_000),
                    ..Outcome::default()
                },
            },
        }
    }

    fn with_location(location: &Location, connected: bool) -> Self {
        let mut f = Self::never_set_up();
        f.settings.location = Some(location.clone());
        if connected {
            f.connected.push(location.clone());
        }
        f
    }

    /// A location is set and its drive is not there.
    pub fn not_connected(location: &Location) -> Self {
        let mut f = Self::with_location(location, false);
        f.status = Status::LocationNotConnected;
        f
    }

    /// A drive is connected and cannot hold a backup; `check` says why.
    pub fn unsuitable(location: &Location, reason: Reason) -> Self {
        let mut f = Self::with_location(location, true);
        f.suitability
            .push((location.clone(), Suitability::Unsuitable(reason)));
        f
    }

    /// A backup is running.
    pub fn running(location: &Location) -> Self {
        let mut f = Self::with_location(location, true);
        f.status = Status::Running(Job::BackingUp, half_way(Job::BackingUp));
        f
    }

    /// The last backup finished.
    pub fn done(location: &Location, at: Mtime, outcome: Outcome) -> Self {
        let mut f = Self::with_location(location, true);
        f.status = Status::Done { at, outcome };
        f
    }

    /// The last backup finished, and could not read some files.
    pub fn done_with_unreadable(location: &Location, at: Mtime, unreadable: Vec<Path>) -> Self {
        let outcome = Outcome {
            copied: counts(5_990, 29_000_000),
            unreadable,
            ..Outcome::default()
        };
        Self::done(location, at, outcome)
    }

    /// The last job failed: the location was removed, or it is full.
    pub fn failed(location: &Location, job: Job, reason: Failure) -> Self {
        let mut f = Self::with_location(location, reason != Failure::LocationRemoved);
        f.status = Status::Failed {
            job,
            reason,
            progress: Some(half_way(job)),
        };
        f
    }

    /// A drive holding a backup that a restore would add to.
    pub fn with_backup(mut self, stored: Stored) -> Self {
        if !self.connected.contains(&stored.location) {
            self.connected.push(stored.location.clone());
        }
        self.stored.push(stored);
        self
    }
}

/// A backup to restore with nothing differing: the restore adds files and finishes.
pub fn stored_nothing_differs(location: &Location, id: BackupId, computer: Name) -> Stored {
    let preview = RestorePreview {
        new: counts(6_000, 30_000_000),
        ..RestorePreview::default()
    };
    Stored {
        location: location.clone(),
        found: Found {
            id,
            computer,
            at: Mtime::new(1_000),
            size: Size::new(30_000_000),
            groves: Vec::new(),
        },
        after_restore: Status::Restored(RestoreOutcome {
            added: preview.new,
            ..RestoreOutcome::default()
        }),
        preview,
    }
}

/// A backup to restore with files that differ: `restore` wants a choice. `skipped` is the grove
/// whose name is taken.
pub fn stored_with_differences(
    location: &Location,
    id: BackupId,
    computer: Name,
    rebuilt: Name,
    skipped: Name,
) -> Stored {
    let preview = RestorePreview {
        new: counts(5_000, 25_000_000),
        identical: counts(900, 4_000_000),
        differs: counts(100, 1_000_000),
        rebuilt: vec![rebuilt.clone()],
        name_taken: vec![skipped.clone()],
    };
    Stored {
        location: location.clone(),
        found: Found {
            id,
            computer,
            at: Mtime::new(1_000),
            size: Size::new(30_000_000),
            groves: vec![rebuilt.clone(), skipped.clone()],
        },
        after_restore: Status::Restored(RestoreOutcome {
            added: preview.new,
            kept: preview.differs,
            replaced: Counts::default(),
            groves: vec![
                (rebuilt, GroveState::Running),
                (skipped, GroveState::Skipped),
            ],
        }),
        preview,
    }
}

type Listener = (u64, Rc<dyn Fn(&Change)>);

struct State {
    fixture: Fixture,
    listeners: Vec<Listener>,
    next_listener: u64,
}

/// The in-memory [`Backup`]. Cloning it shares the state.
#[derive(Clone)]
pub struct FakeBackup {
    state: Rc<RefCell<State>>,
}

impl FakeBackup {
    pub fn new(fixture: Fixture) -> Self {
        Self {
            state: Rc::new(RefCell::new(State {
                fixture,
                listeners: Vec::new(),
                next_listener: 0,
            })),
        }
    }

    fn announce(&self, change: &Change) {
        let listeners: Vec<_> = self
            .state
            .borrow()
            .listeners
            .iter()
            .map(|(_, f)| Rc::clone(f))
            .collect();
        for f in listeners {
            f(change);
        }
    }

    fn set_status(&self, status: Status) {
        self.state.borrow_mut().fixture.status = status;
        self.announce(&Change::Status);
    }

    fn connected(&self, location: &Location) -> bool {
        self.state.borrow().fixture.connected.contains(location)
    }

    fn running(&self) -> bool {
        matches!(self.state.borrow().fixture.status, Status::Running(..))
    }
}

impl Backup for FakeBackup {
    fn settings(&self) -> Result<Settings, BackupError> {
        Ok(self.state.borrow().fixture.settings.clone())
    }

    fn set_settings(&self, settings: Settings) -> Result<(), BackupError> {
        if let Some(location) = &settings.location
            && let Suitability::Unsuitable(r) = self.check(location)?
        {
            return Err(BackupError::Unsuitable(r));
        }
        self.state.borrow_mut().fixture.settings = settings;
        self.announce(&Change::Settings);
        Ok(())
    }

    fn check(&self, location: &Location) -> Result<Suitability, BackupError> {
        if !self.connected(location) {
            return Err(BackupError::NotConnected);
        }
        let s = self.state.borrow();
        Ok(s.fixture
            .suitability
            .iter()
            .find(|(l, _)| l == location)
            .map_or(Suitability::Suitable, |(_, s)| *s))
    }

    fn status(&self) -> Result<Status, BackupError> {
        Ok(self.state.borrow().fixture.status.clone())
    }

    fn back_up_now(&self) -> Result<(), BackupError> {
        let location = self
            .state
            .borrow()
            .fixture
            .settings
            .location
            .clone()
            .ok_or(BackupError::NoLocation)?;
        if self.running() {
            return Err(BackupError::AlreadyRunning);
        }
        if !self.connected(&location) {
            return Err(BackupError::NotConnected);
        }
        let next = self.state.borrow().fixture.after_back_up.clone();
        self.set_status(next);
        Ok(())
    }

    fn cancel(&self) -> Result<(), BackupError> {
        let status = self.state.borrow().fixture.status.clone();
        match status {
            Status::Running(job, progress) => {
                self.set_status(Status::Failed {
                    job,
                    reason: Failure::Cancelled,
                    progress: Some(progress),
                });
                Ok(())
            }
            Status::NeverBackedUp
            | Status::LocationNotConnected
            | Status::Done { .. }
            | Status::Restored(_)
            | Status::Failed { .. } => Err(BackupError::NotRunning),
        }
    }

    fn find(&self, location: &Location) -> Result<Vec<Found>, BackupError> {
        if !self.connected(location) {
            return Err(BackupError::NotConnected);
        }
        let mut found: Vec<Found> = self
            .state
            .borrow()
            .fixture
            .stored
            .iter()
            .filter(|s| &s.location == location)
            .map(|s| s.found.clone())
            .collect();
        found.sort_by(|a, b| b.at.cmp(&a.at).then(a.id.cmp(&b.id)));
        Ok(found)
    }

    fn preview_restore(&self, id: BackupId) -> Result<RestorePreview, BackupError> {
        self.state
            .borrow()
            .fixture
            .stored
            .iter()
            .find(|s| s.found.id == id)
            .map(|s| s.preview.clone())
            .ok_or(BackupError::NoSuchBackup(id))
    }

    fn restore(&self, id: BackupId, choice: Option<Choice>) -> Result<(), BackupError> {
        let stored = self
            .state
            .borrow()
            .fixture
            .stored
            .iter()
            .find(|s| s.found.id == id)
            .cloned()
            .ok_or(BackupError::NoSuchBackup(id))?;
        if self.running() {
            return Err(BackupError::AlreadyRunning);
        }
        if choice.is_none() && stored.preview.needs_choice() {
            return Err(BackupError::ChoiceRequired);
        }
        self.set_status(stored.after_restore);
        Ok(())
    }

    fn watch(&self, on_change: Box<dyn Fn(&Change)>) -> Subscription {
        let id = {
            let mut s = self.state.borrow_mut();
            let id = s.next_listener;
            s.next_listener = s.next_listener.saturating_add(1);
            s.listeners.push((id, Rc::from(on_change)));
            id
        };
        Box::new(Guard {
            state: Rc::clone(&self.state),
            id,
        })
    }
}

struct Guard {
    state: Rc<RefCell<State>>,
    id: u64,
}

impl Drop for Guard {
    fn drop(&mut self) {
        if let Ok(mut s) = self.state.try_borrow_mut() {
            s.listeners.retain(|(id, _)| *id != self.id);
        }
    }
}

/// The in-memory [`GroveSource`]: it knows the groves it was given and records what it was asked
/// to rebuild.
#[derive(Clone, Default)]
pub struct FakeGroveSource {
    records: Vec<GroveRecord>,
    leave_out: Vec<Path>,
    rebuilt: Rc<RefCell<Vec<GroveRecord>>>,
}

impl FakeGroveSource {
    pub fn new(records: Vec<GroveRecord>, leave_out: Vec<Path>) -> Self {
        Self {
            records,
            leave_out,
            rebuilt: Rc::default(),
        }
    }

    /// The records `rebuild` accepted, in order.
    pub fn rebuilt(&self) -> Vec<GroveRecord> {
        self.rebuilt.borrow().clone()
    }
}

impl GroveSource for FakeGroveSource {
    fn records(&self) -> Result<Vec<GroveRecord>, SourceError> {
        Ok(self.records.clone())
    }

    fn leave_out(&self) -> Result<Vec<Path>, SourceError> {
        Ok(self.leave_out.clone())
    }

    fn rebuild(&self, record: &GroveRecord) -> Result<(), SourceError> {
        let taken = self.records.iter().any(|r| r.name == record.name)
            || self.rebuilt.borrow().iter().any(|r| r.name == record.name);
        if taken {
            return Err(SourceError::NameTaken(record.name.clone()));
        }
        self.rebuilt.borrow_mut().push(record.clone());
        Ok(())
    }
}
