//! The engine behind the port: [`Engine`] implements `alder_backup::Backup` over the real
//! filesystem. A run goes on in its own thread, so a backup outlives the window that asked for it;
//! the service reads its status and announces changes from the main thread with [`Engine::pump`].

use std::cell::RefCell;
use std::fs;
use std::path::{Path as StdPath, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crate::fs::{DestinationLock, FsStore, LockError, find, free_space, probe};
use crate::settings;
use alder_backup::exclude::{Exclusions, Rule};
use alder_backup::layout::{CURRENT, MANIFEST, ROOT};
use alder_backup::manifest::{self, GroveRecord};
use alder_backup::plan;
use alder_backup::plan::RestoreStep;
use alder_backup::port::{Backup, Change, GroveSource, Subscription};
use alder_backup::restore::{Choice, RestorePreview};
use alder_backup::run::{BackupCommand, Event, Fault, Meta, State};
use alder_backup::store::{Store, Walk, drive_observed};
use alder_backup::{
    BackupError, BackupId, Failure, Found, Job, Location, Settings, Status, Suitability,
};
use alder_config::{ConfigStore, Subscription as ConfigChanges};
use alder_fileops::{Mtime, Name, Path, Volumes};

/// What the engine needs from the machine.
pub struct Config {
    /// Home, as a real path.
    pub home: PathBuf,
    /// The user's Trash folder (the one holding `files` and `info`).
    pub trash: PathBuf,
    /// This computer's name: the folder under `Alder Backup/`.
    pub computer: Name,
}

struct Shared {
    /// The status of the last job, while there is one.
    job: Option<Status>,
    cancel: Arc<AtomicBool>,
    generation: u64,
    /// The backups every `find` returned, by id (an id is made from where the backup is kept).
    found: std::collections::BTreeMap<u64, PathBuf>,
    last_use: Instant,
    worker: Option<thread::JoinHandle<()>>,
}

type Listener = (u64, std::rc::Rc<dyn Fn(&Change)>);

/// The real [`Backup`].
pub struct Engine {
    config: Config,
    volumes: Box<dyn Volumes>,
    identify: Box<settings::Identify>,
    store: Box<dyn ConfigStore>,
    changes: ConfigChanges,
    groves: Arc<dyn GroveSource + Send + Sync>,
    shared: Arc<Mutex<Shared>>,
    listeners: RefCell<Vec<Listener>>,
    next_listener: RefCell<u64>,
    seen: RefCell<u64>,
}

/// A `GroveSource` with no groves and nothing to rebuild: for tests, and a machine without Groves.
pub struct NoGroves;

impl GroveSource for NoGroves {
    fn records(&self) -> Result<Vec<GroveRecord>, alder_backup::SourceError> {
        Ok(Vec::new())
    }
    fn leave_out(&self) -> Result<Vec<Path>, alder_backup::SourceError> {
        Ok(Vec::new())
    }
    fn rebuild(&self, record: &GroveRecord) -> Result<(), alder_backup::SourceError> {
        Err(alder_backup::SourceError::Failed(format!(
            "Groves cannot be asked to rebuild {} yet",
            record.name
        )))
    }
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn millis_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn join(base: &StdPath, path: &Path) -> PathBuf {
    path.names()
        .iter()
        .fold(base.to_path_buf(), |p, n| p.join(n.as_str()))
}

impl Engine {
    pub fn new(
        config: Config,
        volumes: Box<dyn Volumes>,
        identify: Box<settings::Identify>,
        store: Box<dyn ConfigStore>,
        groves: Arc<dyn GroveSource + Send + Sync>,
    ) -> Self {
        let changes = settings::watch(store.as_ref());
        Self {
            config,
            volumes,
            identify,
            store,
            changes,
            groves,
            shared: Arc::new(Mutex::new(Shared {
                job: None,
                cancel: Arc::new(AtomicBool::new(false)),
                generation: 0,
                found: std::collections::BTreeMap::new(),
                last_use: Instant::now(),
                worker: None,
            })),
            listeners: RefCell::new(Vec::new()),
            next_listener: RefCell::new(0),
            seen: RefCell::new(0),
        }
    }

    fn touch(&self) {
        lock(&self.shared).last_use = Instant::now();
    }

    /// How long since a call, for the service's idle exit.
    pub fn idle_for(&self) -> std::time::Duration {
        lock(&self.shared).last_use.elapsed()
    }

    pub fn is_running(&self) -> bool {
        matches!(lock(&self.shared).job, Some(Status::Running(..)))
    }

    /// The real folder of a location, if its drive is connected.
    pub fn folder_of(&self, location: &Location) -> Option<PathBuf> {
        let volumes = self.volumes.volumes().ok()?;
        let volume = volumes.iter().find(|v| v.id == location.volume)?;
        Some(join(
            &join(StdPath::new("/"), &volume.mount),
            &location.folder,
        ))
    }

    fn backup_dir(&self, folder: &StdPath) -> PathBuf {
        folder.join(ROOT).join(self.config.computer.as_str())
    }

    /// Calls the listeners for what changed since the last call. The caller is the main thread.
    pub fn pump(&self) {
        if !self.changes.drain().is_empty() {
            self.announce(&Change::Settings);
        }
        let generation = lock(&self.shared).generation;
        let mut seen = self.seen.borrow_mut();
        if generation == *seen {
            return;
        }
        *seen = generation;
        drop(seen);
        self.announce(&Change::Status);
    }

    fn announce(&self, change: &Change) {
        let listeners: Vec<_> = self
            .listeners
            .borrow()
            .iter()
            .map(|(_, f)| std::rc::Rc::clone(f))
            .collect();
        for f in listeners {
            f(change);
        }
    }

    fn mounted(&self) -> Vec<alder_fileops::Volume> {
        self.volumes.volumes().unwrap_or_default()
    }

    fn current(&self) -> Settings {
        settings::read(self.store.as_ref(), &self.mounted(), self.identify.as_ref())
    }

    fn exclusions_with_groves(&self, base: &Exclusions) -> Exclusions {
        let mut all = base.clone();
        let left_out = self.groves.leave_out().unwrap_or_else(|e| {
            tracing::warn!("Groves could not be asked what to leave out: {e:?}");
            Vec::new()
        });
        for p in left_out {
            if !p.is_root() {
                all.add(Rule::Folder(p));
            }
        }
        all
    }

    /// What the page shows when no job has run since the service started.
    fn idle_status(&self, settings: &Settings) -> Status {
        let Some(location) = &settings.location else {
            return Status::NeverBackedUp;
        };
        let Some(folder) = self.folder_of(location) else {
            return Status::LocationNotConnected;
        };
        let manifest_file = self.backup_dir(&folder).join(CURRENT).join(MANIFEST);
        fs::read(manifest_file)
            .ok()
            .and_then(|b| manifest::parse(&b).ok())
            .map_or(Status::NeverBackedUp, |m| Status::Done {
                at: m.created,
                outcome: m.outcome,
            })
    }

    fn start<F>(&self, job: Job, work: F)
    where
        F: FnOnce(&Arc<Mutex<Shared>>, &Arc<AtomicBool>) -> Status + Send + 'static,
    {
        let previous = lock(&self.shared).worker.take();
        if let Some(handle) = previous
            && handle.join().is_err()
        {
            tracing::warn!("previous backup worker thread panicked");
        }
        let cancel = Arc::new(AtomicBool::new(false));
        {
            let mut s = lock(&self.shared);
            s.cancel = Arc::clone(&cancel);
            s.job = Some(Status::Running(
                job,
                alder_backup::Progress {
                    phase: alder_backup::Phase::Scanning,
                    done: alder_backup::Counts::default(),
                    expected: None,
                },
            ));
            s.generation = s.generation.saturating_add(1);
        }
        let shared = Arc::clone(&self.shared);
        let handle = thread::spawn(move || {
            let end = work(&shared, &cancel);
            let mut s = lock(&shared);
            s.job = Some(end);
            s.generation = s.generation.saturating_add(1);
            s.last_use = Instant::now();
        });
        let replaced = lock(&self.shared).worker.replace(handle);
        if let Some(prev) = replaced
            && prev.join().is_err()
        {
            tracing::warn!("previous backup worker thread panicked");
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let handle = {
            let mut s = lock(&self.shared);
            s.cancel.store(true, Ordering::Relaxed);
            s.worker.take()
        };
        if let Some(handle) = handle
            && handle.thread().id() != thread::current().id()
            && handle.join().is_err()
        {
            tracing::warn!("backup worker thread panicked");
        }
    }
}

fn publish(shared: &Mutex<Shared>, state: &State) {
    if let Some(status) = state.status() {
        let mut s = lock(shared);
        s.job = Some(status);
        s.generation = s.generation.saturating_add(1);
    }
}

fn failed(job: Job, reason: Failure) -> Status {
    Status::Failed {
        job,
        reason,
        progress: None,
    }
}

impl Backup for Engine {
    fn settings(&self) -> Result<Settings, BackupError> {
        self.touch();
        Ok(self.current())
    }

    fn set_settings(&self, settings: Settings) -> Result<(), BackupError> {
        self.touch();
        let changed = self.current().location != settings.location;
        if let (true, Some(location)) = (changed, &settings.location)
            && let Suitability::Unsuitable(r) = self.check(location)?
        {
            return Err(BackupError::Unsuitable(r));
        }
        settings::write(
            self.store.as_ref(),
            &settings,
            &self.mounted(),
            self.identify.as_ref(),
        )?;
        self.announce(&Change::Settings);
        Ok(())
    }

    fn check(&self, location: &Location) -> Result<Suitability, BackupError> {
        self.touch();
        let folder = self.folder_of(location).ok_or(BackupError::NotConnected)?;
        probe(&folder, &self.config.home).map_err(|f| match f {
            alder_backup::run::Fault::LocationFull => BackupError::Failed(Failure::LocationFull),
            _ => BackupError::NotConnected,
        })
    }

    fn status(&self) -> Result<Status, BackupError> {
        self.touch();
        let job = lock(&self.shared).job.clone();
        Ok(job.unwrap_or_else(|| self.idle_status(&self.current())))
    }

    fn back_up_now(&self) -> Result<(), BackupError> {
        self.touch();
        let settings = self.current();
        let location = settings.location.clone().ok_or(BackupError::NoLocation)?;
        if self.is_running() {
            return Err(BackupError::AlreadyRunning);
        }
        let folder = self.folder_of(&location).ok_or(BackupError::NotConnected)?;
        let backup_dir = self.backup_dir(&folder);
        let dest_lock = match DestinationLock::acquire(&backup_dir) {
            Ok(lock) => lock,
            Err(LockError::Busy(_)) => return Err(BackupError::AlreadyRunning),
            Err(LockError::Io(e)) => {
                tracing::warn!("cannot lock {}: {e}", backup_dir.display());
                return Err(BackupError::Failed(Failure::LocationRemoved));
            }
        };
        let home = self.config.home.clone();
        let trash = self.config.trash.clone();
        let computer = self.config.computer.clone();
        let exclusions = self.exclusions_with_groves(&settings.exclusions);
        let groves = Arc::clone(&self.groves);
        let home_path = Path::parse(&home.to_string_lossy()).unwrap_or_default();
        self.start(Job::BackingUp, move |shared, cancel| {
            let records = groves.records().unwrap_or_else(|e| {
                tracing::warn!("the groves are not in this backup: {e:?}");
                Vec::new()
            });
            let mut store =
                FsStore::new(home, backup_dir, trash, exclusions.clone()).with_lock(dest_lock);
            let (Ok(now), Ok(last)) = (store.home(), store.last()) else {
                return failed(Job::BackingUp, Failure::Io);
            };
            let plan = plan::backup(&now, &last, &exclusions);
            match free_space(&folder) {
                Ok(room) if room < plan.bytes_to_copy() => {
                    return failed(Job::BackingUp, Failure::LocationFull);
                }
                Ok(_) => {}
                Err(_) => return failed(Job::BackingUp, Failure::LocationRemoved),
            }
            let meta = Meta {
                created: Mtime::new(millis_now()),
                computer,
                home: home_path,
                groves: records,
                exclusions,
            };
            let start = Event::StartBackup { plan, meta };
            let ended = drive_observed(
                &mut Logged(&mut store),
                groves.as_ref(),
                start,
                &|| cancel.load(Ordering::Acquire),
                None,
                &mut |state| publish(shared, state),
            );
            ended
                .state
                .status()
                .unwrap_or_else(|| failed(Job::BackingUp, Failure::Io))
        });
        Ok(())
    }

    fn cancel(&self) -> Result<(), BackupError> {
        self.touch();
        let s = lock(&self.shared);
        if matches!(s.job, Some(Status::Running(..))) {
            s.cancel.store(true, Ordering::Release);
            Ok(())
        } else {
            Err(BackupError::NotRunning)
        }
    }

    fn find(&self, location: &Location) -> Result<Vec<Found>, BackupError> {
        self.touch();
        let folder = self.folder_of(location).ok_or(BackupError::NotConnected)?;
        let found = find(&folder);
        lock(&self.shared)
            .found
            .extend(found.iter().map(|(f, dir)| (f.id.get(), dir.clone())));
        Ok(found.into_iter().map(|(f, _)| f).collect())
    }

    fn preview_restore(&self, id: BackupId) -> Result<RestorePreview, BackupError> {
        self.touch();
        let dir = self.backup_of(id)?;
        let store = FsStore::new(
            self.config.home.clone(),
            dir.clone(),
            PathBuf::new(),
            manifest_exclusions(&dir),
        );
        let (backup, home) = (
            store.last().map_err(unreadable_or_io)?,
            store.home().ok().ok_or(BackupError::Failed(Failure::Io))?,
        );
        let mut preview = plan::preview(&backup, &home);
        let taken = taken_names(self.groves.as_ref());
        for record in manifest_groves(&dir) {
            if taken.contains(&record.name) {
                preview.name_taken.push(record.name);
            } else {
                preview.rebuilt.push(record.name);
            }
        }
        Ok(preview)
    }

    fn restore(&self, id: BackupId, choice: Option<Choice>) -> Result<(), BackupError> {
        self.touch();
        let dir = self.backup_of(id)?;
        if self.is_running() {
            return Err(BackupError::AlreadyRunning);
        }
        let dest_lock = match DestinationLock::acquire(&dir) {
            Ok(lock) => lock,
            Err(LockError::Busy(_)) => return Err(BackupError::AlreadyRunning),
            Err(LockError::Io(e)) => {
                tracing::warn!("cannot lock {}: {e}", dir.display());
                return Err(BackupError::Failed(Failure::LocationRemoved));
            }
        };
        let mut store = FsStore::new(
            self.config.home.clone(),
            dir.clone(),
            self.config.trash.clone(),
            manifest_exclusions(&dir),
        )
        .with_lock(dest_lock);
        let (backup, home) = (
            store.last().map_err(unreadable_or_io)?,
            store.home().ok().ok_or(BackupError::Failed(Failure::Io))?,
        );
        let plan = plan::restore(&backup, &home, choice)
            .ok()
            .ok_or(BackupError::ChoiceRequired)?;
        let records = manifest_groves(&dir);
        let groves = Arc::clone(&self.groves);
        let taken = taken_names(groves.as_ref());
        self.start(Job::Restoring, move |shared, cancel| {
            let start = Event::StartRestore {
                plan,
                groves: records,
                taken,
            };
            let ended = drive_observed(
                &mut Logged(&mut store),
                groves.as_ref(),
                start,
                &|| cancel.load(Ordering::Acquire),
                None,
                &mut |state| publish(shared, state),
            );
            ended
                .state
                .status()
                .unwrap_or_else(|| failed(Job::Restoring, Failure::Io))
        });
        Ok(())
    }

    fn watch(&self, on_change: Box<dyn Fn(&Change)>) -> Subscription {
        let id = {
            let mut n = self.next_listener.borrow_mut();
            *n = n.saturating_add(1);
            *n
        };
        self.listeners
            .borrow_mut()
            .push((id, std::rc::Rc::from(on_change)));
        Box::new(())
    }
}

impl Engine {
    fn backup_of(&self, id: BackupId) -> Result<PathBuf, BackupError> {
        let known = |this: &Self| lock(&this.shared).found.get(&id.get()).cloned();
        if let Some(dir) = known(self) {
            return Ok(dir);
        }
        // This service may have started since the id was given out (it exits when idle): look
        // where backups are kept, the configured location and the top of every drive.
        self.look_everywhere();
        known(self).ok_or(BackupError::NoSuchBackup(id))
    }

    fn look_everywhere(&self) {
        let mut folders: Vec<PathBuf> = Vec::new();
        if let Some(location) = self.current().location {
            folders.extend(self.folder_of(&location));
        }
        if let Ok(volumes) = self.volumes.volumes() {
            folders.extend(volumes.iter().map(|v| join(StdPath::new("/"), &v.mount)));
        }
        for folder in folders {
            let found = find(&folder);
            lock(&self.shared)
                .found
                .extend(found.into_iter().map(|(f, dir)| (f.id.get(), dir)));
        }
    }
}

/// A backup this user cannot read is named; any other failure to look is an I/O failure.
fn unreadable_or_io(fault: alder_backup::run::Fault) -> BackupError {
    match fault {
        alder_backup::run::Fault::NotReadable(p) => BackupError::NotReadable(p),
        alder_backup::run::Fault::Busy => BackupError::AlreadyRunning,
        alder_backup::run::Fault::LocationRemoved
        | alder_backup::run::Fault::LocationFull
        | alder_backup::run::Fault::HomeFull
        | alder_backup::run::Fault::Unreadable(_)
        | alder_backup::run::Fault::WriteFailed => BackupError::Failed(Failure::Io),
    }
}

/// The names of the groves there are. When Groves cannot be asked none are known: a rebuild then
/// asks Groves again and is refused there if the name is taken, so nothing is replaced.
fn taken_names(groves: &dyn GroveSource) -> Vec<Name> {
    groves
        .records()
        .unwrap_or_else(|e| {
            tracing::warn!("Groves could not be asked which groves there are: {e:?}");
            Vec::new()
        })
        .into_iter()
        .map(|r| r.name)
        .collect()
}

/// What the backup itself left out, from its manifest: a restore walks Home with these, not with
/// today's defaults, or what an older backup holds looks new (#709). Defaults if it has no manifest.
fn manifest_exclusions(dir: &StdPath) -> Exclusions {
    fs::read(dir.join(CURRENT).join(MANIFEST))
        .ok()
        .and_then(|b| manifest::parse(&b).ok())
        .map(|m| m.exclusions)
        .unwrap_or_else(Exclusions::defaults)
}

/// A store that says, in the log, which step failed and where: the caller only sees a reason.
struct Logged<S>(S);

impl<S: Store> Store for Logged<&mut S> {
    // (borrowing: the run keeps the store to read its walks)
    fn backup(&mut self, command: &BackupCommand) -> Result<(), Fault> {
        self.0.backup(command).inspect_err(|f| {
            tracing::warn!("backup step failed ({f:?}): {command:?}");
        })
    }
    fn restore(&mut self, step: &RestoreStep) -> Result<(), Fault> {
        self.0.restore(step).inspect_err(|f| {
            tracing::warn!("restore step failed ({f:?}) at {:?}: {step:?}", step.path());
        })
    }
    fn finish(&mut self) -> Result<(), Fault> {
        self.0.finish().inspect_err(|f| {
            tracing::warn!("restore could not finish ({f:?})");
        })
    }
}

fn manifest_groves(dir: &StdPath) -> Vec<GroveRecord> {
    fs::read(dir.join(CURRENT).join(MANIFEST))
        .ok()
        .and_then(|b| manifest::parse(&b).ok())
        .map(|m| m.groves)
        .unwrap_or_default()
}

#[cfg(test)]
mod concurrency_tests {
    use super::*;
    use std::sync::Barrier;
    use std::time::Duration;

    fn fresh_shared() -> Arc<Mutex<Shared>> {
        Arc::new(Mutex::new(Shared {
            job: None,
            cancel: Arc::new(AtomicBool::new(false)),
            generation: 0,
            found: std::collections::BTreeMap::new(),
            last_use: Instant::now(),
            worker: None,
        }))
    }

    #[test]
    fn shared_generation_and_cancel_interleavings_have_no_lost_wakeups() {
        // Exhaustively test key barrier points between a worker thread updating Shared
        // and the main thread polling generation / requesting cancel.
        for cancel_before_mid_update in [false, true] {
            let shared = fresh_shared();
            let cancel = Arc::new(AtomicBool::new(false));
            {
                let mut s = lock(&shared);
                s.cancel = Arc::clone(&cancel);
                s.job = Some(Status::Running(
                    Job::BackingUp,
                    alder_backup::Progress {
                        phase: alder_backup::Phase::Scanning,
                        done: alder_backup::Counts::default(),
                        expected: None,
                    },
                ));
                s.generation = s.generation.saturating_add(1);
            }
            let b_start = Arc::new(Barrier::new(2));
            let b_mid = Arc::new(Barrier::new(2));
            let w_shared = Arc::clone(&shared);
            let w_cancel = Arc::clone(&cancel);
            let wb_start = Arc::clone(&b_start);
            let wb_mid = Arc::clone(&b_mid);

            let handle = thread::spawn(move || {
                wb_start.wait();
                if w_cancel.load(Ordering::Acquire) {
                    let mut s = lock(&w_shared);
                    s.job = Some(failed(Job::BackingUp, Failure::Cancelled));
                    s.generation = s.generation.saturating_add(1);
                    s.last_use = Instant::now();
                    wb_mid.wait();
                    return;
                }
                {
                    let mut s = lock(&w_shared);
                    s.generation = s.generation.saturating_add(1);
                }
                wb_mid.wait();
                let terminal = if w_cancel.load(Ordering::Acquire) {
                    failed(Job::BackingUp, Failure::Cancelled)
                } else {
                    Status::Done {
                        at: Mtime::new(1),
                        outcome: alder_backup::Outcome::default(),
                    }
                };
                let mut s = lock(&w_shared);
                s.job = Some(terminal);
                s.generation = s.generation.saturating_add(1);
                s.last_use = Instant::now();
            });

            let mut seen = lock(&shared).generation;
            assert_eq!(seen, 1);
            if cancel_before_mid_update {
                lock(&shared).cancel.store(true, Ordering::Release);
            }
            b_start.wait();
            if !cancel_before_mid_update {
                lock(&shared).cancel.store(true, Ordering::Release);
            }
            b_mid.wait();
            handle.join().expect("worker joined");

            let s = lock(&shared);
            assert!(s.generation > seen, "final generation must advance");
            seen = s.generation;
            assert!(seen >= 2);
            assert_eq!(s.job, Some(failed(Job::BackingUp, Failure::Cancelled)));
        }
    }

    #[test]
    fn shared_idle_exit_race_against_arriving_call_and_worker_completion() {
        let shared = fresh_shared();
        // Back-date last_use to simulate 65s of idleness right before an arriving call.
        if let Some(old) = Instant::now().checked_sub(Duration::from_secs(65)) {
            lock(&shared).last_use = old;
        }
        let b_race = Arc::new(Barrier::new(2));
        let w_shared = Arc::clone(&shared);
        let wb = Arc::clone(&b_race);

        let worker = thread::spawn(move || {
            wb.wait();
            let mut s = lock(&w_shared);
            s.job = Some(Status::Running(
                Job::Restoring,
                alder_backup::Progress {
                    phase: alder_backup::Phase::Scanning,
                    done: alder_backup::Counts::default(),
                    expected: None,
                },
            ));
            s.last_use = Instant::now();
            s.generation = s.generation.saturating_add(1);
        });

        b_race.wait();
        worker.join().expect("worker joined");

        // After the arriving call took the mutex, idle_for is freshly reset and is_running is true.
        let s = lock(&shared);
        assert!(matches!(s.job, Some(Status::Running(Job::Restoring, _))));
        assert!(s.last_use.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn poisoned_shared_mutex_recovers_cleanly() {
        let shared = fresh_shared();
        let w = Arc::clone(&shared);
        let _ = thread::spawn(move || {
            let _guard = w.lock().expect("lock");
            panic!("simulated panic holding Shared mutex");
        })
        .join();
        assert!(shared.is_poisoned());
        let guard = lock(&shared);
        assert_eq!(guard.generation, 0);
    }
}
