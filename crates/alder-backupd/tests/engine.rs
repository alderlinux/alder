//! The engine end to end on real directories: set up a drive, back up Home, change it, back up
//! again, restore into a fresh Home, and refuse what must be refused.

use std::fs;
use std::path::{Path as StdPath, PathBuf};
use std::sync::Arc;
use std::thread::sleep;
use std::time::{Duration, Instant};

use alder_backup::{
    Answer, Backup, BackupError, Exclusions, Location, Reason, Settings, Status, Suitability,
    choose,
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
        id: VolumeId::new(7),
        label: Name::new("Backup").unwrap(),
        mount: Path::parse(&mount.to_string_lossy()).unwrap(),
        total: Size::new(1 << 40),
        free: Size::new(1 << 39),
        ejectable: true,
    }])
}

fn location() -> Location {
    Location {
        volume: VolumeId::new(7),
        folder: Path::root(),
    }
}

fn engine(root: &StdPath, home: &str, drive: &StdPath) -> Engine {
    Engine::new(
        Config {
            home: root.join(home),
            trash: root.join(format!("{home}-trash")),
            computer: Name::new("pc").unwrap(),
            settings_file: root.join(format!("{home}-settings/backup.json")),
        },
        Box::new(drive_at(drive)),
        Arc::new(NoGroves),
    )
}

fn wait_for_end(e: &Engine) -> Status {
    let until = Instant::now() + Duration::from_secs(30);
    loop {
        let s = e.status().unwrap();
        if !matches!(s, Status::Running(..)) {
            return s;
        }
        assert!(Instant::now() < until, "the run did not end");
        sleep(Duration::from_millis(20));
    }
}

fn put(root: &StdPath, rel: &str, bytes: &[u8]) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, bytes).unwrap();
}

fn setup() -> (tempfile::TempDir, PathBuf) {
    let root = tempfile::tempdir().unwrap();
    let drive = root.path().join("drive");
    fs::create_dir_all(&drive).unwrap();
    fs::create_dir_all(root.path().join("home")).unwrap();
    (root, drive)
}

#[test]
fn back_up_change_back_up_and_restore_into_a_fresh_home() {
    let (root, drive) = setup();
    let e = engine(root.path(), "home", &drive);
    assert_eq!(e.status(), Ok(Status::NeverBackedUp));
    assert_eq!(e.back_up_now(), Err(BackupError::NoLocation));
    assert_eq!(e.check(&location()), Ok(Suitability::Suitable));
    e.set_settings(Settings {
        location: Some(location()),
        when_connected: false,
        exclusions: Exclusions::defaults(),
    })
    .unwrap();

    put(&root.path().join("home"), "Documents/a.txt", b"alpha");
    put(&root.path().join("home"), ".cache/x", b"junk");
    e.back_up_now().unwrap();
    let Status::Done { outcome, .. } = wait_for_end(&e) else {
        panic!("not done")
    };
    assert_eq!(outcome.copied.files, 1);
    assert_eq!(
        e.back_up_now().is_ok(),
        true,
        "a finished run can be repeated"
    );
    wait_for_end(&e);

    put(&root.path().join("home"), "Documents/b.txt", b"beta");
    e.back_up_now().unwrap();
    let Status::Done { outcome, .. } = wait_for_end(&e) else {
        panic!("not done")
    };
    assert_eq!((outcome.copied.files, outcome.unchanged.files), (1, 1));

    // A new Settings session reads the same file, and a restarted engine knows the last backup.
    let again = engine(root.path(), "home", &drive);
    assert_eq!(again.settings().unwrap().location, Some(location()));
    assert!(matches!(again.status(), Ok(Status::Done { .. })));

    // Restore on a fresh account.
    let fresh = engine(root.path(), "fresh", &drive);
    fs::create_dir_all(root.path().join("fresh")).unwrap();
    let found = fresh.find(&location()).unwrap();
    assert_eq!(found.len(), 1);
    let preview = fresh.preview_restore(found[0].id).unwrap();
    assert_eq!(preview.new.files, 2);
    assert!(!preview.needs_choice());
    fresh.restore(found[0].id, None).unwrap();
    let Status::Restored(out) = wait_for_end(&fresh) else {
        panic!("not restored")
    };
    assert_eq!(out.added.files, 2);
    assert_eq!(
        fs::read(root.path().join("fresh/Documents/b.txt")).unwrap(),
        b"beta"
    );
    assert!(!root.path().join("fresh/.cache").exists());
}

#[test]
fn a_restore_asks_when_files_differ_and_replaces_only_when_told() {
    let (root, drive) = setup();
    let e = engine(root.path(), "home", &drive);
    e.set_settings(Settings {
        location: Some(location()),
        ..Settings::default()
    })
    .unwrap();
    put(&root.path().join("home"), "a.txt", b"backup");
    e.back_up_now().unwrap();
    wait_for_end(&e);

    let other = engine(root.path(), "other", &drive);
    put(&root.path().join("other"), "a.txt", b"mine!!");
    let id = other.find(&location()).unwrap()[0].id;
    assert!(other.preview_restore(id).unwrap().needs_choice());
    assert_eq!(other.restore(id, None), Err(BackupError::ChoiceRequired));
    assert_eq!(
        fs::read(root.path().join("other/a.txt")).unwrap(),
        b"mine!!",
        "nothing was written"
    );
    other.restore(id, Some(choose(Answer::UseBackup))).unwrap();
    wait_for_end(&other);
    assert_eq!(
        fs::read(root.path().join("other/a.txt")).unwrap(),
        b"backup"
    );
    assert_eq!(
        fs::read(root.path().join("other-trash/files/a.txt")).unwrap(),
        b"mine!!"
    );
}

#[test]
fn a_location_inside_home_and_a_missing_drive_are_refused() {
    let (root, drive) = setup();
    let inside = root.path().join("home/Backups");
    let e = Engine::new(
        Config {
            home: root.path().join("home"),
            trash: root.path().join("t"),
            computer: Name::new("pc").unwrap(),
            settings_file: root.path().join("s/backup.json"),
        },
        Box::new(drive_at(&root.path().join("home"))),
        Arc::new(NoGroves),
    );
    let _ = inside;
    assert_eq!(
        e.check(&location()),
        Ok(Suitability::Unsuitable(Reason::InsideHome))
    );
    let refused = Settings {
        location: Some(location()),
        ..Settings::default()
    };
    assert_eq!(
        e.set_settings(refused),
        Err(BackupError::Unsuitable(Reason::InsideHome))
    );
    let gone = Engine::new(
        Config {
            home: root.path().join("home"),
            trash: root.path().join("t"),
            computer: Name::new("pc").unwrap(),
            settings_file: root.path().join("g/backup.json"),
        },
        Box::new(Drives(vec![])),
        Arc::new(NoGroves),
    );
    assert_eq!(gone.check(&location()), Err(BackupError::NotConnected));
    assert_eq!(gone.find(&location()), Err(BackupError::NotConnected));
    let _ = drive;
}

#[test]
fn a_run_that_would_not_fit_is_refused_before_it_copies() {
    let (root, drive) = setup();
    let e = engine(root.path(), "home", &drive);
    e.set_settings(Settings {
        location: Some(location()),
        ..Settings::default()
    })
    .unwrap();
    // More than any filesystem has free: the plan's bytes exceed the room.
    let big = fs::File::create(root.path().join("home/big")).unwrap();
    big.set_len(1 << 43).unwrap();
    e.back_up_now().unwrap();
    let end = wait_for_end(&e);
    assert!(
        matches!(
            end,
            Status::Failed {
                reason: alder_backup::Failure::LocationFull,
                ..
            }
        ),
        "{end:?}"
    );
    assert!(!drive.join("Alder Backup/pc/current").exists());
}
