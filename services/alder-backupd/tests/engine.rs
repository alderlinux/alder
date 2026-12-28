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

fn store(root: &StdPath, who: &str) -> Box<dyn alder_config::ConfigStore> {
    let user = root.join(format!("{who}-config"));
    fs::create_dir_all(&user).unwrap();
    Box::new(alder_config_gio::Store::at(
        user,
        root.join("etc"),
        root.join("defaults"),
    ))
}

fn engine(root: &StdPath, home: &str, drive: &StdPath) -> Engine {
    Engine::new(
        Config {
            home: root.join(home),
            trash: root.join(format!("{home}-trash")),
            computer: Name::new("pc").unwrap(),
        },
        Box::new(drive_at(drive)),
        Box::new(|_| None),
        store(root, home),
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
    assert!(e.back_up_now().is_ok(), "a finished run can be repeated");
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
fn a_backups_id_is_the_same_after_the_service_restarts_and_names_it_without_a_find() {
    let (root, drive) = setup();
    put(&root.path().join("home"), "Documents/a.txt", b"alpha");
    let e = engine(root.path(), "home", &drive);
    e.set_settings(Settings {
        location: Some(location()),
        when_connected: false,
        exclusions: Exclusions::defaults(),
    })
    .unwrap();
    e.back_up_now().unwrap();
    wait_for_end(&e);

    fs::create_dir_all(root.path().join("fresh")).unwrap();
    let first = engine(root.path(), "fresh", &drive);
    let id = first.find(&location()).unwrap()[0].id;
    // The service exited when idle and came back: no find has been made, and the id still works.
    let second = engine(root.path(), "fresh", &drive);
    assert_eq!(second.preview_restore(id).unwrap().new.files, 1);
    assert_eq!(second.find(&location()).unwrap()[0].id, id);
    // An id that names no backup is still refused.
    assert_eq!(
        second.preview_restore(alder_backup::BackupId::new(7)),
        Err(BackupError::NoSuchBackup(alder_backup::BackupId::new(7)))
    );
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
        },
        Box::new(drive_at(&root.path().join("home"))),
        Box::new(|_| None),
        store(root.path(), "inside"),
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
        },
        Box::new(Drives(vec![])),
        Box::new(|_| None),
        store(root.path(), "gone"),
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

#[test]
fn settings_live_in_backup_toml_and_follow_the_file() {
    let (root, drive) = setup();
    let e = engine(root.path(), "home", &drive);
    let file = root.path().join("home-config/backup.toml");
    let mut s = Settings {
        location: Some(location()),
        when_connected: true,
        ..Settings::default()
    };
    s.exclusions
        .add(alder_backup::Rule::Folder(Path::parse("/Videos").unwrap()));
    e.set_settings(s.clone()).unwrap();
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains("when_connected = true"), "{text}");
    assert!(text.contains("/Videos"), "{text}");
    assert!(!root.path().join("home-config/backup.json").exists());
    assert_eq!(e.settings().unwrap(), s);

    // An edit by hand shows at once, and is announced.
    let seen = std::rc::Rc::new(std::cell::Cell::new(0));
    let counter = std::rc::Rc::clone(&seen);
    let _watch = e.watch(Box::new(move |c| {
        if *c == alder_backup::Change::Settings {
            counter.set(counter.get() + 1);
        }
    }));
    sleep(Duration::from_millis(600));
    fs::write(
        &file,
        text.replace("when_connected = true", "when_connected = false"),
    )
    .unwrap();
    assert!(!e.settings().unwrap().when_connected);
    let until = Instant::now() + Duration::from_secs(10);
    while seen.get() == 0 && Instant::now() < until {
        // The change arrives through the main loop in the service; here the test turns it.
        glib::MainContext::default().iteration(false);
        e.pump();
        sleep(Duration::from_millis(50));
    }
    assert!(seen.get() > 0, "no announcement of the edit");
}

#[test]
fn a_settings_file_kept_by_another_tool_is_refused_and_untouched() {
    let (root, drive) = setup();
    let e = engine(root.path(), "home", &drive);
    // A link into a folder that is not there: a dotfiles tool's store that is not mounted.
    let link = root.path().join("home-config/backup.toml");
    std::os::unix::fs::symlink(root.path().join("no-such-store/backup.toml"), &link).unwrap();
    let r = e.set_settings(Settings {
        when_connected: true,
        ..Settings::default()
    });
    assert!(
        matches!(
            r,
            Err(BackupError::SettingsManaged | BackupError::SettingsUnwritable)
        ),
        "{r:?}"
    );
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert!(!root.path().join("no-such-store").exists());
    assert!(!e.settings().unwrap().when_connected);
}

fn two_drives(mount: &StdPath) -> Drives {
    let one = |id: u64, label: &str, at: &str| Volume {
        id: VolumeId::new(id),
        label: Name::new(label).unwrap(),
        mount: Path::parse(&format!("{}/{at}", mount.to_string_lossy())).unwrap(),
        total: Size::new(1 << 40),
        free: Size::new(1 << 39),
        ejectable: true,
    };
    Drives(vec![one(7, "A", "a"), one(7 | (1 << 63), "B", "b")])
}

fn with(root: &StdPath, who: &str, drives: Drives, uuid: fn(&StdPath) -> Option<String>) -> Engine {
    Engine::new(
        Config {
            home: root.join("home"),
            trash: root.join("trash"),
            computer: Name::new("pc").unwrap(),
        },
        Box::new(drives),
        Box::new(uuid),
        store(root, who),
        Arc::new(NoGroves),
    )
}

fn at(id: u64) -> Location {
    Location {
        volume: VolumeId::new(id),
        folder: Path::root(),
    }
}

#[test]
fn the_drive_is_named_by_its_uuid_and_two_drives_never_match() {
    let (root, _drive) = setup();
    fn uuid(m: &StdPath) -> Option<String> {
        m.ends_with("a").then(|| "3f2a-aaaa".to_owned())
    }
    let e = with(root.path(), "u", two_drives(root.path()), uuid);
    let file = root.path().join("u-config/backup.toml");
    // Drive A has a UUID: the file holds it, and it reads back as drive A.
    e.set_settings(Settings {
        location: Some(at(7)),
        ..Settings::default()
    })
    .unwrap();
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains("drive = \"3f2a-aaaa\""), "{text}");
    assert!(!text.contains("volume"), "{text}");
    assert_eq!(e.settings().unwrap().location, Some(at(7)));
    // Drive B differs from A only in the top bit and has no UUID: its own hex, not A.
    e.set_settings(Settings {
        location: Some(at(7 | (1 << 63))),
        ..Settings::default()
    })
    .unwrap();
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains("drive = \"id:8000000000000007\""), "{text}");
    assert_eq!(e.settings().unwrap().location, Some(at(7 | (1 << 63))));
}

#[test]
fn an_old_numbered_volume_is_read_once_and_rewritten() {
    let (root, _drive) = setup();
    let e = with(root.path(), "m", two_drives(root.path()), |_| None);
    let file = root.path().join("m-config/backup.toml");
    fs::write(
        &file,
        "when_connected = true\n\n[location]\nvolume = 7\nfolder = \"/\"\n",
    )
    .unwrap();
    let read = e.settings().unwrap();
    assert!(read.when_connected);
    assert_eq!(
        read.location.as_ref().map(|l| l.volume),
        Some(VolumeId::new(7))
    );
    // Reading does not rewrite; the next write does, and the old key is gone.
    assert!(fs::read_to_string(&file).unwrap().contains("volume = 7"));
    e.set_settings(read).unwrap();
    let text = fs::read_to_string(&file).unwrap();
    assert!(
        text.contains("drive = \"id:7\"") && !text.contains("volume"),
        "{text}"
    );
}

#[test]
fn a_drive_that_is_not_connected_keeps_its_text() {
    let (root, _drive) = setup();
    let e = with(root.path(), "d", Drives(vec![]), |_| None);
    let file = root.path().join("d-config/backup.toml");
    fs::write(&file, "[location]\ndrive = \"3f2a-gone\"\nfolder = \"/\"\n").unwrap();
    let s = e.settings().unwrap();
    let l = s.location.clone().expect("a location");
    assert_eq!(e.check(&l), Err(BackupError::NotConnected));
    e.set_settings(Settings {
        when_connected: true,
        ..s
    })
    .unwrap();
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains("drive = \"3f2a-gone\""), "{text}");
}

/// #709: a backup made with other exclusions than today's defaults holds a folder the defaults
/// skip. Restoring it into a Home that has that folder works, and fills it.
#[test]
fn a_restore_uses_the_backups_own_exclusions_and_accepts_a_folder_that_exists() {
    let (root, drive) = setup();
    let e = engine(root.path(), "home", &drive);
    e.set_settings(Settings {
        location: Some(location()),
        when_connected: false,
        exclusions: Exclusions::from_rules([]),
    })
    .unwrap();
    put(&root.path().join("home"), ".cache/x", b"kept");
    put(&root.path().join("home"), "Documents/a.txt", b"alpha");
    e.back_up_now().unwrap();
    assert!(matches!(wait_for_end(&e), Status::Done { .. }));

    let other = engine(root.path(), "other", &drive);
    fs::create_dir_all(root.path().join("other/.cache")).unwrap();
    let found = other.find(&location()).unwrap();
    other.restore(found[0].id, None).unwrap();
    assert!(matches!(wait_for_end(&other), Status::Restored(_)));
    assert_eq!(
        fs::read(root.path().join("other/.cache/x")).unwrap(),
        b"kept"
    );
    assert_eq!(
        fs::read(root.path().join("other/Documents/a.txt")).unwrap(),
        b"alpha"
    );
}

#[test]
fn fh3_engine_rejects_locked_destination() {
    let (root, drive) = setup();
    let e = engine(root.path(), "home", &drive);
    e.set_settings(Settings {
        location: Some(location()),
        ..Settings::default()
    })
    .unwrap();
    put(&root.path().join("home"), "Documents/a.txt", b"alpha");
    e.back_up_now().unwrap();
    assert!(matches!(wait_for_end(&e), Status::Done { .. }));

    let backup_dir = drive.join("Alder Backup/pc");
    let _held = alder_backupd::fs::DestinationLock::acquire(&backup_dir).unwrap();

    // Another engine/process cannot start a backup or restore while the lock is held.
    assert_eq!(e.back_up_now(), Err(BackupError::AlreadyRunning));
    assert!(!backup_dir.join(".incoming").exists());

    let other = engine(root.path(), "other", &drive);
    fs::create_dir_all(root.path().join("other")).unwrap();
    let id = other.find(&location()).unwrap()[0].id;
    assert_eq!(other.restore(id, None), Err(BackupError::AlreadyRunning));
}
