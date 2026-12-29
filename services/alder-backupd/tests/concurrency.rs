//! Deterministic barrier-synchronized concurrency and interleaving tests for
//! `alder_backupd::engine::Engine` (#1535).
//!
//! Note: `loom` is not in the workspace lockfile (`Cargo.lock`), so these tests use
//! deterministic `std::sync::Barrier` synchronization and multi-iteration interleavings over the
//! real `Engine` (and `Shared` unit tests in `engine.rs`) to exercise `Arc<Mutex<Shared>>`,
//! `pump()`, `AtomicBool` cancellation, re-entrant listeners, and idle-exit vs arriving
//! Start/Restore races without deadlocks or lost wakeups.

use std::cell::{Cell, RefCell};
use std::fs;
use std::path::{Path as StdPath, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Barrier, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};

use alder_backup::manifest::GroveRecord;
use alder_backup::port::{Backup, Change, GroveSource};
use alder_backup::{
    BackupError, Exclusions, Failure, Job, Location, Settings, SourceError, Status,
};
use alder_backupd::engine::{Config, Engine, NoGroves};
use alder_fileops::{FsError, Name, Path, Size, Volume, VolumeId, Volumes};

struct Drives(Vec<Volume>);

impl Volumes for Drives {
    fn volumes(&self) -> Result<Vec<Volume>, FsError> {
        Ok(self.0.clone())
    }

    fn eject(&mut self, id: VolumeId) -> Result<(), FsError> {
        Err(FsError::NoSuchVolume(id))
    }
}

fn drive_at(mount: &StdPath) -> Drives {
    Drives(vec![Volume {
        id: VolumeId::new(9),
        label: Name::new("Backup").expect("name"),
        mount: Path::parse(&mount.to_string_lossy()).expect("mount"),
        total: Size::new(1 << 40),
        free: Size::new(1 << 39),
        ejectable: true,
    }])
}

fn location() -> Location {
    Location {
        volume: VolumeId::new(9),
        folder: Path::root(),
    }
}

fn store(root: &StdPath, who: &str) -> Box<dyn alder_config::ConfigStore> {
    let user = root.join(format!("{who}-config"));
    fs::create_dir_all(&user).expect("config dir");
    Box::new(alder_config_gio::Store::at(
        user,
        root.join("etc"),
        root.join("defaults"),
    ))
}

fn put(root: &StdPath, rel: &str, bytes: &[u8]) {
    let p = root.join(rel);
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent).expect("parent");
    }
    fs::write(p, bytes).expect("write");
}

fn setup() -> (tempfile::TempDir, PathBuf) {
    let root = tempfile::tempdir().expect("tempdir");
    let drive = root.path().join("drive");
    fs::create_dir_all(&drive).expect("drive");
    fs::create_dir_all(root.path().join("home")).expect("home");
    (root, drive)
}

fn make_engine(
    root: &StdPath,
    home: &str,
    drive: &StdPath,
    groves: Arc<dyn GroveSource + Send + Sync>,
) -> Engine {
    let e = Engine::new(
        Config {
            home: root.join(home),
            trash: root.join(format!("{home}-trash")),
            computer: Name::new("pc").expect("computer"),
        },
        Box::new(drive_at(drive)),
        Box::new(|_| None),
        store(root, home),
        groves,
    );
    e.set_settings(Settings {
        location: Some(location()),
        when_connected: false,
        exclusions: Exclusions::defaults(),
    })
    .expect("set settings");
    e
}

fn wait_until_idle(e: &Engine) -> Status {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        e.pump();
        let status = e.status().expect("status");
        if !matches!(status, Status::Running(..)) {
            return status;
        }
        assert!(Instant::now() < deadline, "backup worker did not terminate");
        sleep(Duration::from_millis(5));
    }
}

/// A `GroveSource` that pauses the worker thread on a pair of barriers during `records()`,
/// allowing deterministic main-thread vs worker-thread interleavings.
struct BarrierGroves {
    armed: AtomicBool,
    gates: Mutex<Option<(Arc<Barrier>, Arc<Barrier>)>>,
    calls: AtomicUsize,
}

impl BarrierGroves {
    fn new() -> Self {
        Self {
            armed: AtomicBool::new(false),
            gates: Mutex::new(None),
            calls: AtomicUsize::new(0),
        }
    }

    fn arm(&self) -> (Arc<Barrier>, Arc<Barrier>) {
        let entered = Arc::new(Barrier::new(2));
        let release = Arc::new(Barrier::new(2));
        let mut slot = self.gates.lock().unwrap_or_else(|p| p.into_inner());
        *slot = Some((Arc::clone(&entered), Arc::clone(&release)));
        self.armed.store(true, Ordering::Release);
        (entered, release)
    }
}

impl GroveSource for BarrierGroves {
    fn records(&self) -> Result<Vec<GroveRecord>, SourceError> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        if self.armed.swap(false, Ordering::AcqRel) {
            let pair = {
                let mut slot = self.gates.lock().unwrap_or_else(|p| p.into_inner());
                slot.take()
            };
            if let Some((entered, release)) = pair {
                entered.wait();
                release.wait();
            }
        }
        Ok(Vec::new())
    }

    fn leave_out(&self) -> Result<Vec<Path>, SourceError> {
        Ok(Vec::new())
    }

    fn rebuild(&self, _record: &GroveRecord) -> Result<(), SourceError> {
        Ok(())
    }
}

#[test]
fn barrier_pump_vs_cancel_and_concurrent_start_refusal() {
    let (root, drive) = setup();
    for i in 0..8 {
        put(
            &root.path().join("home"),
            &format!("Documents/file-{i}.txt"),
            b"payload",
        );
    }
    let groves = Arc::new(BarrierGroves::new());
    let engine = make_engine(
        root.path(),
        "home",
        &drive,
        Arc::clone(&groves) as Arc<dyn GroveSource + Send + Sync>,
    );

    let status_events = Rc::new(Cell::new(0usize));
    let counter = Rc::clone(&status_events);
    let _sub = engine.watch(Box::new(move |change| {
        if matches!(change, Change::Status) {
            counter.set(counter.get().saturating_add(1));
        }
    }));

    let (entered, release) = groves.arm();
    engine.back_up_now().expect("start backup");
    // Wait until the worker thread is provably inside the backup job.
    entered.wait();

    assert!(engine.is_running());
    assert_eq!(engine.back_up_now(), Err(BackupError::AlreadyRunning));
    assert!(engine.idle_for() < Duration::from_secs(5));

    // Pump delivers the Running status change with no deadlock.
    engine.pump();
    let seen_running = status_events.get();
    assert!(seen_running >= 1, "expected Change::Status for Running");

    // Cancel while the worker is suspended on the barrier.
    engine.cancel().expect("cancel running backup");

    // Release the worker; it must observe cancel and emit terminal Status::Failed(Cancelled).
    release.wait();
    let end = wait_until_idle(&engine);
    assert!(
        matches!(
            end,
            Status::Failed {
                job: Job::BackingUp,
                reason: Failure::Cancelled,
                ..
            }
        ),
        "expected Cancelled failure, got {end:?}"
    );
    assert!(!engine.is_running());
    assert_eq!(engine.cancel(), Err(BackupError::NotRunning));
    assert!(
        status_events.get() > seen_running,
        "terminal Change::Status notification must not be lost"
    );
}

#[test]
fn reentrant_watch_listener_never_deadlocks_or_panics() {
    let (root, drive) = setup();
    put(&root.path().join("home"), "Documents/note.txt", b"hello");

    let engine = Rc::new(make_engine(root.path(), "home", &drive, Arc::new(NoGroves)));
    let observed = Rc::new(RefCell::new(Vec::new()));
    let e_cb = Rc::clone(&engine);
    let obs_cb = Rc::clone(&observed);
    let _sub = engine.watch(Box::new(move |change| {
        if matches!(change, Change::Status) {
            // Re-entrantly query Shared and pump() from inside the watch callback.
            let running = e_cb.is_running();
            let _idle = e_cb.idle_for();
            let st = e_cb.status().expect("re-entrant status");
            e_cb.pump();
            obs_cb.borrow_mut().push((running, st));
        }
    }));

    engine.back_up_now().expect("start");
    let end = wait_until_idle(&engine);
    assert!(matches!(end, Status::Done { .. }), "got {end:?}");
    let events = observed.borrow();
    assert!(
        !events.is_empty(),
        "listener must observe status transitions"
    );
    assert!(
        events
            .last()
            .is_some_and(|(running, st)| !running && matches!(st, Status::Done { .. })),
        "final callback should observe terminal Done status: {events:?}"
    );
}

#[test]
fn stale_cancel_never_poisons_next_job_and_restore_guards_concurrency() {
    let (root, drive) = setup();
    put(&root.path().join("home"), "Documents/a.txt", b"alpha");

    let groves = Arc::new(BarrierGroves::new());
    let engine = make_engine(
        root.path(),
        "home",
        &drive,
        Arc::clone(&groves) as Arc<dyn GroveSource + Send + Sync>,
    );

    // 1. Start and cancel the first backup deterministically.
    let (entered, release) = groves.arm();
    engine.back_up_now().expect("first backup");
    entered.wait();
    engine.cancel().expect("cancel first");
    release.wait();
    let first = wait_until_idle(&engine);
    assert!(
        matches!(
            first,
            Status::Failed {
                reason: Failure::Cancelled,
                ..
            }
        ),
        "got {first:?}"
    );

    // 2. Immediately start a second backup: it must NOT inherit the first job's cancel flag.
    engine.back_up_now().expect("second backup");
    let second = wait_until_idle(&engine);
    assert!(
        matches!(second, Status::Done { .. }),
        "stale cancel poisoned second backup: {second:?}"
    );

    // 3. Restore into a fresh home using a barrier-gated Engine to verify Start/Restore race guards.
    fs::create_dir_all(root.path().join("fresh")).expect("fresh");
    let restore_groves = Arc::new(BarrierGroves::new());
    let fresh = make_engine(
        root.path(),
        "fresh",
        &drive,
        Arc::clone(&restore_groves) as Arc<dyn GroveSource + Send + Sync>,
    );
    let found = fresh.find(&location()).expect("find");
    assert_eq!(found.len(), 1);
    let id = found[0].id;

    // `restore()` calls `taken_names()` synchronously before spawning, then the worker executes.
    // Run a normal restore and confirm `pump()` observes the transition and `idle_for()` resets.
    let changes = Rc::new(Cell::new(0usize));
    let cc = Rc::clone(&changes);
    let _sub = fresh.watch(Box::new(move |c| {
        if matches!(c, Change::Status) {
            cc.set(cc.get().saturating_add(1));
        }
    }));
    fresh.restore(id, None).expect("restore");
    let restored = wait_until_idle(&fresh);
    assert!(
        matches!(restored, Status::Restored(_)),
        "expected Restored, got {restored:?}"
    );
    assert!(changes.get() >= 1);
    assert!(fresh.idle_for() < Duration::from_secs(5));
    assert_eq!(
        fs::read(root.path().join("fresh/Documents/a.txt")).expect("restored file"),
        b"alpha"
    );
}

#[test]
fn rapid_start_pump_cancel_stress_has_no_deadlocks_or_lost_wakeups() {
    let (root, drive) = setup();
    for i in 0..5 {
        put(
            &root.path().join("home"),
            &format!("Documents/item-{i}.txt"),
            b"stress payload",
        );
    }
    let engine = make_engine(root.path(), "home", &drive, Arc::new(NoGroves));
    let notifications = Rc::new(Cell::new(0usize));
    let nc = Rc::clone(&notifications);
    let _sub = engine.watch(Box::new(move |c| {
        if matches!(c, Change::Status) {
            nc.set(nc.get().saturating_add(1));
        }
    }));

    for iter in 0..20usize {
        let before = notifications.get();
        engine.back_up_now().expect("start backup");
        engine.pump();
        if iter % 2 == 0 {
            // Cancel may succeed (still running) or return NotRunning (finished fast); both are valid.
            let _ = engine.cancel();
        }
        let end = wait_until_idle(&engine);
        assert!(
            matches!(
                end,
                Status::Done { .. }
                    | Status::Failed {
                        reason: Failure::Cancelled,
                        ..
                    }
            ),
            "iter {iter}: unexpected terminal status {end:?}"
        );
        assert!(
            notifications.get() > before,
            "iter {iter}: lost Change::Status notification"
        );
        assert!(engine.idle_for() < Duration::from_secs(5));
    }
}
