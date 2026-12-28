//! The real filesystem: a backup and a restore on a temporary directory, the probe, and the kill
//! test (HB3 on real files). `ALDER_BACKUP_TEST_DIR` names the filesystem under test (default:
//! the build's own temporary directory); the kill test runs a child process and exits it without
//! cleanup after the Nth effect of a run.

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path as StdPath, PathBuf};
use std::process::Command;
use std::time::{Duration, UNIX_EPOCH};

use alder_backup::fake::FakeGroveSource;
use alder_backup::layout::{CURRENT, HOME, INCOMING, MANIFEST, ROOT};
use alder_backup::listing::{Listing, NodeKind};
use alder_backup::run::{BackupCommand, Event, Fault, Meta};
use alder_backup::store::{Store, Walk, drive};
use alder_backup::{Exclusions, Reason, Status, Suitability, manifest, plan};
use alder_backupd::fs::{DestinationLock, FsStore, LockError, find, free_space, probe};
use alder_fileops::{Mtime, Name, Path};

fn scratch(label: &str) -> PathBuf {
    let base = std::env::var_os("ALDER_BACKUP_TEST_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_TARGET_TMPDIR")));
    let dir = base.join(format!("alder-backup-{label}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(root: &StdPath, rel: &str, bytes: &[u8], mode: u32, mtime_s: u64) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(&p, bytes).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(mode)).unwrap();
    let f = fs::File::options().write(true).open(&p).unwrap();
    f.set_modified(UNIX_EPOCH + Duration::from_secs(mtime_s))
        .unwrap();
}

fn make_home(home: &StdPath) {
    put(home, "Documents/a.txt", b"alpha", 0o644, 1_700_000_000);
    put(
        home,
        "Documents/run.sh",
        b"#!/bin/sh\n",
        0o755,
        1_700_000_100,
    );
    put(home, "src/main.rs", b"fn main() {}", 0o640, 1_700_000_200);
    put(home, "src/target/out.o", b"object", 0o644, 1_700_000_300);
    put(
        home,
        "src/target/CACHEDIR.TAG",
        b"Signature: 8a477f597d28d172789f06886806bc55\n",
        0o644,
        1,
    );
    put(home, "web/node_modules/x/index.js", b"x", 0o644, 1);
    put(home, ".cache/junk", b"junk", 0o644, 1);
    put(
        home,
        ".local/share/containers/storage/layer",
        b"big",
        0o644,
        1,
    );
    symlink("Documents/a.txt", home.join("link")).unwrap();
}

fn computer() -> Name {
    Name::new("pc").unwrap()
}

fn meta(at: u64) -> Meta {
    Meta {
        created: Mtime::new(at),
        computer: computer(),
        home: Path::parse("/home/u").unwrap(),
        groves: vec![],
        exclusions: Exclusions::defaults(),
    }
}

struct Place {
    home: PathBuf,
    backup: PathBuf,
    trash: PathBuf,
}

impl Place {
    fn new(label: &str) -> Self {
        let root = scratch(label);
        let home = root.join("home");
        fs::create_dir_all(&home).unwrap();
        let backup = root.join("drive").join(ROOT).join("pc");
        fs::create_dir_all(&backup).unwrap();
        Self {
            home,
            backup,
            trash: root.join("trash"),
        }
    }
    fn store(&self) -> FsStore {
        FsStore::new(
            self.home.clone(),
            self.backup.clone(),
            self.trash.clone(),
            Exclusions::defaults(),
        )
    }
}

fn back_up(place: &Place, at: u64) -> Status {
    let mut store = place.store();
    let plan = plan::backup(
        &store.home().unwrap(),
        &store.last().unwrap(),
        &Exclusions::defaults(),
    );
    let start = Event::StartBackup {
        plan,
        meta: meta(at),
    };
    drive(
        &mut store,
        &FakeGroveSource::default(),
        start,
        &|| false,
        None,
    )
    .state
    .status()
    .unwrap()
}

fn tree(root: &StdPath) -> Vec<(String, String)> {
    let l = walk_all(root);
    l.nodes()
        .iter()
        .map(|n| {
            let abs = root.join(n.path.to_string().trim_start_matches('/'));
            let what = match &n.kind {
                NodeKind::File => format!(
                    "file {:?} {:o} {}",
                    fs::read(&abs).unwrap(),
                    n.mode,
                    n.mtime.millis()
                ),
                NodeKind::Folder => "dir".to_owned(),
                NodeKind::Link(t) => format!("link {t}"),
                NodeKind::Special => "special".to_owned(),
            };
            (n.path.to_string(), what)
        })
        .collect()
}

fn walk_all(root: &StdPath) -> Listing {
    // A store whose Home is `root` and which prunes nothing but the always-excluded containers.
    FsStore::new(
        root.to_path_buf(),
        PathBuf::new(),
        PathBuf::new(),
        Exclusions::from_rules([]),
    )
    .home()
    .unwrap()
}

#[test]
fn a_backup_lands_in_the_layout_and_restores_to_the_same_tree() {
    let place = Place::new("round");
    make_home(&place.home);
    let Status::Done { outcome, .. } = back_up(&place, 5_000) else {
        panic!("not done")
    };
    assert_eq!(
        outcome.copied.files, 3,
        "a.txt, run.sh and main.rs; the link is stored, not copied"
    );
    assert!(place.backup.join(CURRENT).join(MANIFEST).is_file());
    assert!(
        !place.backup.join(INCOMING).exists(),
        "the replaced tree is gone"
    );
    assert_eq!(
        fs::read(place.backup.join(HOME).join("Documents/a.txt")).unwrap(),
        b"alpha",
        "the stable name"
    );
    let held = place.backup.join(CURRENT).join(HOME);
    assert!(!held.join(".cache").exists() && !held.join("web/node_modules").exists());
    assert!(!held.join("src/target").exists() && !held.join(".local/share/containers").exists());
    // The manifest agrees with the folder beside it, and `find` sees the backup.
    let drive_root = place.backup.parent().unwrap().parent().unwrap();
    let found = find(drive_root);
    assert_eq!(found.len(), 1);
    assert_eq!(found.first().map(|f| f.0.computer.as_str()), Some("pc"));

    // Restore into an empty Home.
    let fresh = Place::new("fresh");
    let mut store = FsStore::new(
        fresh.home.clone(),
        place.backup.clone(),
        fresh.trash.clone(),
        Exclusions::defaults(),
    );
    let plan = plan::restore(&store.last().unwrap(), &store.home().unwrap(), None).unwrap();
    let start = Event::StartRestore {
        plan,
        groves: vec![],
        taken: vec![],
    };
    let end = drive(
        &mut store,
        &FakeGroveSource::default(),
        start,
        &|| false,
        None,
    )
    .state;
    assert!(matches!(end.status(), Some(Status::Restored(_))));
    assert_eq!(tree(&fresh.home), tree(&held));
}

#[test]
fn a_second_run_links_what_did_not_change() {
    let place = Place::new("links");
    make_home(&place.home);
    back_up(&place, 1);
    let before = fs::metadata(
        place
            .backup
            .join(CURRENT)
            .join(HOME)
            .join("Documents/a.txt"),
    )
    .unwrap()
    .ino();
    put(
        &place.home,
        "Documents/new.txt",
        b"new",
        0o644,
        1_700_000_999,
    );
    let Status::Done { outcome, .. } = back_up(&place, 2) else {
        panic!("not done")
    };
    assert_eq!(outcome.copied.files, 1);
    let after = fs::metadata(
        place
            .backup
            .join(CURRENT)
            .join(HOME)
            .join("Documents/a.txt"),
    )
    .unwrap()
    .ino();
    assert_eq!(before, after, "a hard link, not a copy");
}

#[test]
fn a_restore_moves_what_it_replaces_to_the_trash() {
    let place = Place::new("trash");
    make_home(&place.home);
    back_up(&place, 1);
    let fresh = Place::new("trashed");
    put(&fresh.home, "Documents/a.txt", b"mine", 0o644, 5);
    put(&fresh.home, "other.txt", b"keep", 0o644, 5);
    let mut store = FsStore::new(
        fresh.home.clone(),
        place.backup.clone(),
        fresh.trash.clone(),
        Exclusions::defaults(),
    );
    let choice = Some(alder_backup::choose(alder_backup::Answer::UseBackup));
    let plan = plan::restore(&store.last().unwrap(), &store.home().unwrap(), choice).unwrap();
    let start = Event::StartRestore {
        plan,
        groves: vec![],
        taken: vec![],
    };
    drive(
        &mut store,
        &FakeGroveSource::default(),
        start,
        &|| false,
        None,
    );
    assert_eq!(
        fs::read(fresh.home.join("Documents/a.txt")).unwrap(),
        b"alpha"
    );
    assert_eq!(fs::read(fresh.home.join("other.txt")).unwrap(), b"keep");
    assert_eq!(fs::read(fresh.trash.join("files/a.txt")).unwrap(), b"mine");
    let info = fs::read_to_string(fresh.trash.join("info/a.txt.trashinfo")).unwrap();
    assert!(info.starts_with("[Trash Info]\nPath=") && info.contains("DeletionDate=20"));
}

#[test]
fn the_probe_accepts_this_filesystem_and_refuses_a_place_inside_home() {
    let place = Place::new("probe");
    let drive_root = place
        .backup
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    assert_eq!(probe(&drive_root, &place.home), Ok(Suitability::Suitable));
    assert!(
        !drive_root.join(ROOT).join(".alder-probe").exists(),
        "the probe cleans up"
    );
    assert_eq!(
        probe(&place.home.join("Backups"), &place.home),
        Ok(Suitability::Unsuitable(Reason::InsideHome))
    );
    assert!(free_space(&drive_root).unwrap().bytes() > 0);
}

#[test]
fn a_folder_that_cannot_be_written_is_read_only() {
    let place = Place::new("ro");
    let ro = place.home.parent().unwrap().join("ro");
    fs::create_dir_all(&ro).unwrap();
    fs::set_permissions(&ro, fs::Permissions::from_mode(0o555)).unwrap();
    let got = probe(&ro, &place.home);
    fs::set_permissions(&ro, fs::Permissions::from_mode(0o755)).unwrap();
    // Root can write anywhere; everyone else gets the refusal.
    if fs::metadata("/proc/self").map(|m| m.uid()).unwrap_or(1) != 0 {
        assert_eq!(got, Ok(Suitability::Unsuitable(Reason::ReadOnly)));
    }
}

/// The child of the kill test: it runs one backup and exits without cleanup after N effects.
#[test]
fn kill_child() {
    let (Some(at), Some(home), Some(backup)) = (
        std::env::var("ALDER_KILL_AT")
            .ok()
            .and_then(|v| v.parse::<usize>().ok()),
        std::env::var_os("ALDER_KILL_HOME"),
        std::env::var_os("ALDER_KILL_BACKUP"),
    ) else {
        return;
    };
    struct Killer {
        inner: FsStore,
        left: usize,
    }
    impl Store for Killer {
        fn backup(&mut self, c: &BackupCommand) -> Result<(), Fault> {
            if self.left == 0 {
                std::process::exit(137);
            }
            self.left -= 1;
            self.inner.backup(c)
        }
        fn restore(&mut self, s: &alder_backup::plan::RestoreStep) -> Result<(), Fault> {
            self.inner.restore(s)
        }
    }
    let inner = FsStore::new(
        home.into(),
        backup.into(),
        PathBuf::new(),
        Exclusions::defaults(),
    );
    let plan = plan::backup(
        &inner.home().unwrap(),
        &inner.last().unwrap(),
        &Exclusions::defaults(),
    );
    let mut killer = Killer { inner, left: at };
    let start = Event::StartBackup {
        plan,
        meta: meta(9_000),
    };
    drive(
        &mut killer,
        &FakeGroveSource::default(),
        start,
        &|| false,
        None,
    );
}

fn files_of(root: &StdPath) -> Vec<(String, String)> {
    tree(root).into_iter().filter(|(_, w)| w != "dir").collect()
}

fn kept_of_home(home: &StdPath) -> Vec<(String, String)> {
    let store = FsStore::new(
        home.to_path_buf(),
        PathBuf::new(),
        PathBuf::new(),
        Exclusions::defaults(),
    );
    let l = store.home().unwrap();
    let p = plan::backup(&l, &Listing::default(), &Exclusions::defaults());
    let keep: Vec<String> = p.steps.iter().map(|s| s.path().to_string()).collect();
    tree(home)
        .into_iter()
        .filter(|(path, w)| keep.contains(path) && w != "dir")
        .collect()
}

#[test]
fn hb3_a_killed_run_leaves_the_earlier_backup_or_the_new_one() {
    let exe = std::env::current_exe().unwrap();
    let mut finished = false;
    let mut seen_old = false;
    let mut seen_new = false;
    for k in 0..200 {
        let place = Place::new("kill");
        make_home(&place.home);
        back_up(&place, 100);
        let held = place.backup.join(CURRENT).join(HOME);
        let old_files = files_of(&held);
        let old_manifest = fs::read_to_string(place.backup.join(CURRENT).join(MANIFEST)).unwrap();
        put(
            &place.home,
            "Documents/a.txt",
            b"alpha two",
            0o644,
            1_700_001_000,
        );
        put(
            &place.home,
            "Documents/added.txt",
            b"added",
            0o600,
            1_700_001_001,
        );
        let new_files = kept_of_home(&place.home);

        let out = Command::new(&exe)
            .args(["--exact", "kill_child", "--nocapture", "--test-threads=1"])
            .env("ALDER_KILL_AT", k.to_string())
            .env("ALDER_KILL_HOME", &place.home)
            .env("ALDER_KILL_BACKUP", &place.backup)
            .output()
            .unwrap();
        let completed = out.status.success();
        let manifest_text = fs::read_to_string(place.backup.join(CURRENT).join(MANIFEST)).unwrap();
        let now = files_of(&held);
        let m = manifest::parse(manifest_text.as_bytes()).unwrap();
        let files_in_tree = now.iter().filter(|(_, w)| w.starts_with("file")).count() as u64;
        assert_eq!(
            m.outcome.copied.files + m.outcome.unchanged.files,
            files_in_tree,
            "k={k}: manifest and tree agree"
        );
        if manifest_text == old_manifest {
            assert_eq!(now, old_files, "k={k}: the earlier backup, untouched");
            seen_old = true;
        } else {
            assert_eq!(now, new_files, "k={k}: the new backup, whole");
            seen_new = true;
        }
        // The next run finishes the job whatever was left.
        assert!(
            matches!(back_up(&place, 9_100), Status::Done { .. }),
            "k={k}"
        );
        assert_eq!(files_of(&held), new_files, "k={k}: after the rerun");
        assert!(!place.backup.join(INCOMING).exists());
        let _ = fs::remove_dir_all(place.home.parent().unwrap());
        if completed {
            finished = true;
            break;
        }
    }
    assert!(
        finished && seen_old && seen_new,
        "the cuts must cover before and after the commit"
    );
}

#[test]
fn fh2_backup_dedup_sound_detects_same_size_same_mtime_edit() {
    let place = Place::new("fh2-dedup");
    let fixed_mtime = 1_700_000_000u64;
    put(&place.home, "Documents/a.txt", b"alpha", 0o644, fixed_mtime);

    let Status::Done { outcome: first, .. } = back_up(&place, 1) else {
        panic!("first backup not done")
    };
    assert_eq!(first.copied.files, 1);
    let backed = place
        .backup
        .join(CURRENT)
        .join(HOME)
        .join("Documents/a.txt");
    assert_eq!(fs::read(&backed).unwrap(), b"alpha");
    let backup_ino_1 = fs::metadata(&backed).unwrap().ino();
    let src_path = place.home.join("Documents/a.txt");
    let ctime_before = {
        let m = fs::metadata(&src_path).unwrap();
        (m.ctime(), m.ctime_nsec())
    };

    // Wait briefly so the kernel's coarse clock advances ctime on the overwrite.
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    loop {
        std::thread::sleep(Duration::from_millis(15));
        // Overwrite with exact same byte length (5 bytes), same mode, and restored mtime.
        put(&place.home, "Documents/a.txt", b"omega", 0o644, fixed_mtime);
        let m = fs::metadata(&src_path).unwrap();
        if (m.ctime(), m.ctime_nsec()) != ctime_before || std::time::Instant::now() >= deadline {
            break;
        }
    }
    let m_after = fs::metadata(&src_path).unwrap();
    assert_ne!(
        (m_after.ctime(), m_after.ctime_nsec()),
        ctime_before,
        "kernel must advance ctime after modifying the file"
    );

    let Status::Done {
        outcome: second, ..
    } = back_up(&place, 2)
    else {
        panic!("second backup not done")
    };
    assert_eq!(
        second.copied.files, 1,
        "same-size same-mtime edit must be copied, never hard-linked"
    );
    assert_eq!(second.unchanged.files, 0);
    assert_eq!(fs::read(&backed).unwrap(), b"omega");
    assert_ne!(fs::metadata(&backed).unwrap().ino(), backup_ino_1);

    // A third run with no further edits hard-links again.
    let backup_ino_2 = fs::metadata(&backed).unwrap().ino();
    let Status::Done { outcome: third, .. } = back_up(&place, 3) else {
        panic!("third backup not done")
    };
    assert_eq!(third.copied.files, 0);
    assert_eq!(third.unchanged.files, 1);
    assert_eq!(fs::metadata(&backed).unwrap().ino(), backup_ino_2);
}

#[test]
fn fh3_backup_dest_exclusive_rejects_concurrent_lock() {
    let place = Place::new("fh3-lock");
    make_home(&place.home);
    assert!(matches!(back_up(&place, 1), Status::Done { .. }));
    let current_manifest_before =
        fs::read_to_string(place.backup.join(CURRENT).join(MANIFEST)).unwrap();
    let current_file_before = fs::read(
        place
            .backup
            .join(CURRENT)
            .join(HOME)
            .join("Documents/a.txt"),
    )
    .unwrap();

    // First contender acquires the exclusive destination lock.
    let held = DestinationLock::acquire(&place.backup).expect("first lock succeeds");
    assert!(held.path().ends_with(alder_backup::layout::LOCK));

    // A second DestinationLock on the same folder fails immediately with LockError::Busy.
    assert!(matches!(
        DestinationLock::acquire(&place.backup),
        Err(LockError::Busy(_))
    ));

    // A contending FsStore cannot Prepare or touch `.incoming` or `current`.
    let mut contender = place.store();
    assert_eq!(contender.backup(&BackupCommand::Prepare), Err(Fault::Busy));
    assert!(!place.backup.join(INCOMING).exists());
    assert_eq!(
        fs::read_to_string(place.backup.join(CURRENT).join(MANIFEST)).unwrap(),
        current_manifest_before
    );
    assert_eq!(
        fs::read(
            place
                .backup
                .join(CURRENT)
                .join(HOME)
                .join("Documents/a.txt")
        )
        .unwrap(),
        current_file_before
    );

    // Releasing the first lock allows a subsequent backup to proceed cleanly.
    drop(held);
    put(
        &place.home,
        "Documents/after-unlock.txt",
        b"ok",
        0o644,
        1_700_002_000,
    );
    assert!(matches!(back_up(&place, 2), Status::Done { .. }));
    assert_eq!(
        fs::read(
            place
                .backup
                .join(CURRENT)
                .join(HOME)
                .join("Documents/after-unlock.txt")
        )
        .unwrap(),
        b"ok"
    );
}
