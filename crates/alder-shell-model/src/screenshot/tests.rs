use super::*;
use proptest::prelude::*;
use std::collections::BTreeMap;

const AT: Stamp = Stamp {
    year: 2026,
    month: 12,
    day: 22,
    hour: 14,
    minute: 3,
    second: 5,
};

#[test]
fn a_name_is_the_date_and_time() {
    assert_eq!(file_name(AT, 1), "Screenshot 2026-12-22 14-03-05.png");
    assert_eq!(file_name(AT, 2), "Screenshot 2026-12-22 14-03-05 2.png");
}

#[test]
fn the_folder_is_under_pictures_and_home_stands_in() {
    let home = Path::new("/home/rowan");
    let fallback = PathBuf::from("/home/rowan/Pictures/Screenshots");
    assert_eq!(folder(None, home), fallback);
    assert_eq!(folder(Some(home), home), fallback);
    assert_eq!(folder(Some(Path::new("Bilder")), home), fallback);
    assert_eq!(
        folder(Some(Path::new("/home/rowan/Bilder")), home),
        PathBuf::from("/home/rowan/Bilder/Screenshots")
    );
}

/// A disk in memory, optionally failing every write.
#[derive(Default)]
struct Disk {
    folders: Vec<PathBuf>,
    files: BTreeMap<PathBuf, Vec<u8>>,
    create_fails: Option<WriteError>,
    write_fails: Option<WriteError>,
}

impl Folder for Disk {
    fn create(&mut self, folder: &Path) -> Result<(), WriteError> {
        if let Some(e) = self.create_fails {
            return Err(e);
        }
        self.folders.push(folder.to_owned());
        Ok(())
    }
    fn write_new(&mut self, path: &Path, bytes: &[u8]) -> Result<(), WriteError> {
        if !path
            .parent()
            .is_some_and(|p| self.folders.iter().any(|f| f == p))
        {
            return Err(WriteError::Other);
        }
        if let Some(e) = self.write_fails {
            return Err(e);
        }
        if self.files.contains_key(path) {
            return Err(WriteError::Exists);
        }
        self.files.insert(path.to_owned(), bytes.to_vec());
        Ok(())
    }
}

#[test]
fn a_missing_folder_is_made_and_a_full_disk_is_said() {
    let dir = Path::new("/home/rowan/Pictures/Screenshots");
    let mut disk = Disk::default();
    let path = save(&mut disk, dir, AT, b"png").unwrap();
    assert_eq!(path, dir.join("Screenshot 2026-12-22 14-03-05.png"));
    disk.write_fails = Some(WriteError::Full);
    assert_eq!(save(&mut disk, dir, AT, b"png"), Err(WriteError::Full));
    disk.create_fails = Some(WriteError::Denied);
    assert_eq!(save(&mut disk, dir, AT, b"png"), Err(WriteError::Denied));
}

proptest! {
    /// SC2: no earlier picture is ever written over, and every picture is in the folder.
    #[test]
    fn sc2_no_picture_is_written_over(n in 1usize..(MAX_PER_SECOND as usize + 5)) {
        let dir = Path::new("/p/Screenshots");
        let mut disk = Disk::default();
        let mut written = BTreeMap::new();
        for i in 0..n {
            let bytes = i.to_le_bytes();
            match save(&mut disk, dir, AT, &bytes) {
                Ok(path) => {
                    prop_assert_eq!(path.parent(), Some(dir));
                    prop_assert!(written.insert(path, bytes.to_vec()).is_none());
                }
                Err(e) => {
                    prop_assert_eq!(e, WriteError::Exists);
                    prop_assert!(i >= MAX_PER_SECOND as usize);
                }
            }
        }
        prop_assert_eq!(disk.files, written);
    }
}

fn lock() -> impl Strategy<Value = Lock> {
    prop_oneof![
        Just(Lock::Unlocked),
        Just(Lock::Locked),
        Just(Lock::Unknown)
    ]
}

fn event() -> impl Strategy<Value = Event> {
    prop_oneof![
        Just(Event::Pressed(Target::Screen)),
        Just(Event::Pressed(Target::Window)),
        lock().prop_map(Event::Lock),
        Just(Event::Locked),
        Just(Event::Captured(Ok(()))),
        Just(Event::Captured(Err(CaptureError::NoWindow))),
    ]
}

/// What SC1 says about a whole history, judged from the events alone.
fn honest(step_with: impl Fn(State, Event) -> (State, Option<Effect>), events: &[Event]) -> bool {
    let mut state = State::Idle;
    // Since the last press: unlocked answers seen, and whether anything said locked.
    let mut unlocked = 0;
    let mut locked = false;
    for &e in events {
        let was_idle = state == State::Idle;
        let asked = matches!(state, State::Asking(_) | State::Checking);
        let (next, effect) = step_with(state, e);
        state = next;
        if was_idle && matches!(e, Event::Pressed(_)) {
            unlocked = 0;
            locked = false;
        }
        match e {
            Event::Lock(Lock::Unlocked) if asked => unlocked += 1,
            Event::Lock(Lock::Locked) | Event::Locked if !was_idle => locked = true,
            _ => {}
        }
        match effect {
            Some(Effect::Capture(_)) if unlocked < 1 || locked => return false,
            Some(Effect::Deliver) if unlocked < 2 || locked => return false,
            _ => {}
        }
    }
    true
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(20_000))]
    /// SC1: nothing is captured unless the screen was said to be unlocked, and nothing is
    /// delivered unless it was said again after the capture, with no lock in between.
    #[test]
    fn sc1_nothing_from_a_locked_screen(events in prop::collection::vec(event(), 0..24)) {
        prop_assert!(honest(step, &events));
    }
}

/// The mutant SC1 must catch: the picture is delivered without asking again.
#[test]
fn sc1_catches_a_machine_that_does_not_ask_twice() {
    let careless = |s: State, e: Event| match (s, e) {
        (State::Capturing, Event::Captured(Ok(()))) => (State::Idle, Some(Effect::Deliver)),
        _ => step(s, e),
    };
    let events = [
        Event::Pressed(Target::Screen),
        Event::Lock(Lock::Unlocked),
        Event::Captured(Ok(())),
    ];
    assert!(!honest(careless, &events));
}

#[test]
fn a_run_captures_then_delivers_and_a_locked_screen_is_silent() {
    let (s, e) = step(State::Idle, Event::Pressed(Target::Window));
    assert_eq!(e, Some(Effect::QueryLock));
    let (s, e) = step(s, Event::Lock(Lock::Unlocked));
    assert_eq!(e, Some(Effect::Capture(Target::Window)));
    let (s, e) = step(s, Event::Captured(Ok(())));
    assert_eq!(e, Some(Effect::QueryLock));
    assert_eq!(
        step(s, Event::Lock(Lock::Unlocked)),
        (State::Idle, Some(Effect::Deliver))
    );
    assert_eq!(step(s, Event::Locked), (State::Idle, Some(Effect::Discard)));
    let (s, _) = step(State::Idle, Event::Pressed(Target::Screen));
    assert_eq!(step(s, Event::Lock(Lock::Locked)), (State::Idle, None));
}

#[test]
fn the_default_shortcuts_are_print_and_alt_print() {
    let table = commands().unwrap();
    let keys: Vec<_> = table
        .commands()
        .iter()
        .map(|c| {
            (
                Target::of_command(c.id().as_str()).unwrap(),
                qt_keys(c.chord().unwrap()),
            )
        })
        .collect();
    assert_eq!(
        keys,
        [
            (Target::Screen, vec![0x0100_0009]),
            (Target::Window, vec![0x0900_0009, 0x0900_000a]),
        ]
    );
}

#[test]
fn every_key_of_a_chord_the_file_can_hold_has_a_code_or_none() {
    assert_eq!(
        qt_keys(&Chord::parse("Super+Shift+S").unwrap()),
        [0x1200_0053]
    );
    assert_eq!(qt_keys(&Chord::parse("F12").unwrap()), [0x0100_003b]);
    assert!(qt_keys(&Chord::parse("Ctrl+Comma").unwrap()).is_empty());
}

#[test]
fn each_outcome_has_its_toast() {
    let saved = toast(&Outcome::Saved {
        path: "/p/Screenshots/a.png".into(),
        copied: true,
    });
    assert_eq!(saved.title, "Screenshot saved");
    assert_eq!(saved.body, "a.png. It is also copied.");
    assert!(saved.file.is_some());
    let full = toast(&Outcome::NotSaved {
        why: WriteError::Full,
        copied: true,
    });
    assert_eq!(full.title, "Screenshot not saved");
    assert!(full.body.starts_with("The disk is full.") && full.file.is_none());
    assert_eq!(
        toast(&Outcome::NotTaken(CaptureError::NoWindow)).title,
        "No screenshot taken"
    );
}
