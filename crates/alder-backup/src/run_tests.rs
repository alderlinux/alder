use std::cell::Cell;
use std::collections::BTreeMap;

use alder_fileops::{Mtime, Name, Path};
use proptest::prelude::*;
use serde_json::json;

use crate::fake::FakeGroveSource;
use crate::listing::{Listing, NodeKind};
use crate::manifest::{self, GroveRecord, GroveSettings};
use crate::memstore::{Content, Entry, MemStore, Tree};
use crate::plan::{self, BackupStep};
use crate::run::{self, BackupCommand, Command, Event, Fault, Meta, Place, State};
use crate::store::{Driven, Store, Walk, drive};
use crate::*;

fn p(text: &str) -> Path {
    Path::parse(text).unwrap()
}

fn n(text: &str) -> Name {
    Name::new(text).unwrap()
}

fn meta(at: u64) -> Meta {
    Meta {
        created: Mtime::new(at),
        computer: n("pc"),
        home: p("/home/u"),
        groves: Vec::new(),
        exclusions: Exclusions::defaults(),
    }
}

fn start_backup(store: &MemStore, at: u64) -> Event {
    let plan = plan::backup(
        &store.home().unwrap(),
        &store.last().unwrap(),
        &Exclusions::defaults(),
    );
    Event::StartBackup {
        plan,
        meta: meta(at),
    }
}

fn back_up(store: &mut MemStore, at: u64, limit: Option<usize>) -> Driven {
    let start = start_backup(store, at);
    drive(store, &FakeGroveSource::default(), start, &|| false, limit)
}

fn restore_into_empty(from: &MemStore, choice: Option<Choice>) -> MemStore {
    let mut fresh = MemStore {
        current: from.current.clone(),
        ..MemStore::default()
    };
    let plan = plan::restore(&fresh.backup_listing(), &fresh.home().unwrap(), choice).unwrap();
    let start = Event::StartRestore {
        plan,
        groves: vec![],
        taken: vec![],
    };
    drive(
        &mut fresh,
        &FakeGroveSource::default(),
        start,
        &|| false,
        None,
    );
    fresh
}

const WORDS: &[&str] = &["a", "b", "c", ".cache", "node_modules", "web"];

fn home_strategy() -> impl Strategy<Value = BTreeMap<Path, Entry>> {
    prop::collection::vec(
        (
            prop::collection::vec(prop::sample::select(WORDS), 1..4),
            0u8..5,
            prop::collection::vec(any::<u8>(), 0..4),
            0u64..3,
        ),
        0..10,
    )
    .prop_map(|items| {
        items
            .into_iter()
            .map(|(names, kind, bytes, mtime)| {
                let path = names.iter().fold(Path::root(), |q, w| q.join(&n(w)));
                let entry = match kind {
                    0..=2 => Entry::file(&bytes, mtime),
                    3 => Entry::folder(),
                    _ => Entry {
                        content: Content::Link("t".to_owned()),
                        mode: 0o777,
                        mtime: 0,
                        ctime: 0,
                        inode: 0,
                    },
                };
                (path, entry)
            })
            .collect()
    })
}

/// What a correct backup keeps of `home`: the entries the plan has a step for.
fn kept(store: &MemStore) -> BTreeMap<Path, Entry> {
    let plan = plan::backup(
        &store.home().unwrap(),
        &Listing::default(),
        &Exclusions::defaults(),
    );
    plan.steps
        .iter()
        .filter_map(|s| {
            store
                .home
                .get(s.path())
                .map(|e| (s.path().clone(), e.clone()))
        })
        .collect()
}

/// HB3: the tree and the manifest beside it agree.
fn complete(tree: &Tree) -> bool {
    let Some(text) = &tree.manifest else {
        return false;
    };
    let Ok(m) = manifest::parse(text.as_bytes()) else {
        return false;
    };
    let files = tree
        .entries
        .values()
        .filter(|e| matches!(e.content, Content::File(_)))
        .count() as u64;
    m.outcome.copied.files + m.outcome.unchanged.files == files
}

/// HB3: after a cut, the location holds the earlier backup or the new one, whole.
fn holds_a_good_backup(store: &MemStore, old: &Option<Tree>, new: &Option<Tree>) -> bool {
    let tree = &store.current;
    (tree == old || tree == new) && tree.as_ref().is_none_or(complete)
}

proptest! {
    #[test]
    fn hb3_last_good_survives(home1 in home_strategy(), home2 in home_strategy()) {
        let mut store = MemStore::new(home1);
        back_up(&mut store, 100, None);
        let old = store.current.clone();
        prop_assert!(old.as_ref().is_some_and(complete));
        store.home = home2;
        let mut whole = store.clone();
        let total = back_up(&mut whole, 200, None).effects;
        let new = whole.current.clone();
        for k in 0..=total {
            let mut cut = store.clone();
            back_up(&mut cut, 200, Some(k));
            prop_assert!(holds_a_good_backup(&cut, &old, &new), "cut after {k}");
            // The next run starts from whatever was left and finishes the job.
            back_up(&mut cut, 200, None);
            // Same files: a rerun after the commit links what the cut run had copied.
            prop_assert_eq!(cut.current.as_ref().map(|t| &t.entries), new.as_ref().map(|t| &t.entries));
        }
    }

    #[test]
    fn hb4_back_up_then_restore_gives_the_same_tree(home in home_strategy()) {
        let mut store = MemStore::new(home);
        back_up(&mut store, 1, None);
        prop_assert_eq!(restore_into_empty(&store, None).home, kept(&store));
    }

    #[test]
    fn hb5_a_backup_writes_nothing_under_home_and_a_restore_nothing_to_the_backup(home in home_strategy()) {
        let mut store = MemStore::new(home.clone());
        let mut recorder = Recorder { inner: &mut store, places: vec![] };
        let start = {
            let h = recorder.inner.home().unwrap();
            let plan = plan::backup(&h, &Listing::default(), &Exclusions::defaults());
            Event::StartBackup { plan, meta: meta(1) }
        };
        drive(&mut recorder, &FakeGroveSource::default(), start, &|| false, None);
        prop_assert!(recorder.places.iter().all(|p| *p == Place::Incoming));
        prop_assert_eq!(&store.home, &home);
        let backup_before = store.current.clone();
        let mut fresh = MemStore { current: store.current.clone(), ..MemStore::default() };
        let plan = plan::restore(&fresh.backup_listing(), &fresh.home().unwrap(), None).unwrap();
        let start = Event::StartRestore { plan, groves: vec![], taken: vec![] };
        let mut recorder = Recorder { inner: &mut fresh, places: vec![] };
        drive(&mut recorder, &FakeGroveSource::default(), start, &|| false, None);
        prop_assert!(recorder.places.iter().all(|p| matches!(p, Place::Home | Place::Trash)));
        prop_assert_eq!(&fresh.current, &backup_before);
    }

    #[test]
    fn hb6_a_second_run_over_an_unchanged_home_copies_nothing(home in home_strategy()) {
        let mut store = MemStore::new(home);
        back_up(&mut store, 1, None);
        let first = store.current.clone();
        let end = back_up(&mut store, 2, None).state;
        let Some(Status::Done { outcome, .. }) = end.status() else { panic!("not done") };
        prop_assert_eq!(outcome.copied.files, 0);
        let files = store.current.as_ref().map_or(0, |t| t.entries.values().filter(|e| matches!(e.content, Content::File(_))).count()) as u64;
        prop_assert_eq!(outcome.unchanged.files, files);
        prop_assert_eq!(store.current.as_ref().map(|t| &t.entries), first.as_ref().map(|t| &t.entries));
    }

    #[test]
    fn hb7_groves_are_rebuilt_only_under_names_nobody_has(
        records in prop::collection::vec("[a-d]", 0..6),
        taken in prop::collection::vec("[a-d]", 0..4),
    ) {
        let record = |s: &String| GroveRecord { name: n(s), image: "i".to_owned(), settings: GroveSettings::new(json!({})) };
        let existing: Vec<GroveRecord> = taken.iter().map(record).collect();
        let source = FakeGroveSource::new(existing, vec![]);
        let mut store = MemStore::default();
        let start = Event::StartRestore {
            plan: RestorePlanEmpty::plan(),
            groves: records.iter().map(record).collect(),
            taken: taken.iter().map(|t| n(t)).collect(),
        };
        let end = drive(&mut store, &source, start, &|| false, None).state;
        let rebuilt: Vec<Name> = source.rebuilt().into_iter().map(|r| r.name).collect();
        prop_assert!(rebuilt.iter().all(|r| !taken.iter().any(|t| t == r.as_str())));
        let mut sorted = rebuilt.clone();
        sorted.sort();
        sorted.dedup();
        prop_assert_eq!(sorted.len(), rebuilt.len());
        let Some(Status::Restored(out)) = end.status() else { panic!("not restored") };
        prop_assert_eq!(out.groves.len(), records.len());
    }

    #[test]
    fn the_machine_is_total_and_has_one_effect_in_flight(
        events in prop::collection::vec(0u8..8, 0..40), home in home_strategy(),
    ) {
        let store = MemStore::new(home);
        let mut state = State::Idle;
        for e in events {
            let event = match e {
                0 => start_backup(&store, 1),
                1 | 2 => Event::Finished,
                3 => Event::Failed(Fault::WriteFailed),
                4 => Event::Failed(Fault::Unreadable(p("/a"))),
                5 => Event::Rebuilt(GroveState::Running),
                6 => Event::Cancel,
                _ => Event::Failed(Fault::LocationFull),
            };
            let (next, commands) = run::step(state, event);
            prop_assert!(commands.len() <= 1);
            state = next;
        }
    }
}

struct RestorePlanEmpty;
impl RestorePlanEmpty {
    fn plan() -> crate::plan::RestorePlan {
        crate::plan::RestorePlan::default()
    }
}

struct Recorder<'a> {
    inner: &'a mut MemStore,
    places: Vec<Place>,
}

impl Store for Recorder<'_> {
    fn backup(&mut self, c: &BackupCommand) -> Result<(), Fault> {
        self.places.push(Command::Backup(c.clone()).writes());
        self.inner.backup(c)
    }
    fn restore(&mut self, s: &crate::plan::RestoreStep) -> Result<(), Fault> {
        self.places
            .push(Command::Restore(run::RestoreCommand::Step(s.clone())).writes());
        self.inner.restore(s)
    }
}

/// The mutant for HB3: a run that updates the live backup in place instead of building a new tree.
struct InPlace(MemStore);

impl Store for InPlace {
    fn backup(&mut self, c: &BackupCommand) -> Result<(), Fault> {
        match c {
            BackupCommand::Prepare => {
                self.0.current.get_or_insert_with(Tree::default);
                Ok(())
            }
            BackupCommand::Step(_) => {
                self.0.incoming.get_or_insert_with(Tree::default);
                let r = self.0.backup(c);
                if let (Some(inc), Some(cur)) = (self.0.incoming.take(), self.0.current.as_mut()) {
                    cur.entries.extend(inc.entries);
                }
                r
            }
            BackupCommand::WriteManifest { text } => {
                if let Some(cur) = self.0.current.as_mut() {
                    cur.manifest = Some(text.clone());
                }
                Ok(())
            }
            BackupCommand::Commit | BackupCommand::RemoveOld | BackupCommand::Discard => Ok(()),
        }
    }
    fn restore(&mut self, s: &crate::plan::RestoreStep) -> Result<(), Fault> {
        self.0.restore(s)
    }
}

#[test]
fn hb3_the_property_catches_a_run_that_updates_in_place() {
    let mut store = MemStore::new(BTreeMap::from([(p("/a"), Entry::file(b"one", 1))]));
    back_up(&mut store, 100, None);
    let old = store.current.clone();
    store.home = BTreeMap::from([
        (p("/a"), Entry::file(b"two", 2)),
        (p("/b"), Entry::file(b"x", 1)),
    ]);
    let mut whole = store.clone();
    back_up(&mut whole, 200, None);
    let new = whole.current.clone();
    let mut caught = false;
    for k in 0..12 {
        let mut mutant = InPlace(store.clone());
        let start = start_backup(&store, 200);
        drive(
            &mut mutant,
            &FakeGroveSource::default(),
            start,
            &|| false,
            Some(k),
        );
        caught |= !holds_a_good_backup(&mutant.0, &old, &new);
    }
    assert!(caught, "an in-place update must be seen to break the claim");
    // The real run is never caught.
    for k in 0..12 {
        let mut cut = store.clone();
        back_up(&mut cut, 200, Some(k));
        assert!(holds_a_good_backup(&cut, &old, &new), "cut after {k}");
    }
}

#[test]
fn hb4_the_property_catches_a_copier_that_loses_the_time() {
    let mut store = MemStore::new(BTreeMap::from([(p("/a"), Entry::file(b"one", 5))]));
    back_up(&mut store, 1, None);
    let mut restored = restore_into_empty(&store, None).home;
    assert_eq!(restored, kept(&store));
    if let Some(e) = restored.get_mut(&p("/a")) {
        e.mtime = 0;
    }
    assert_ne!(restored, kept(&store));
}

#[test]
fn an_unreadable_file_is_counted_and_named_and_the_run_goes_on() {
    let mut store = MemStore::new(BTreeMap::from([
        (p("/a"), Entry::file(b"1", 1)),
        (p("/secret"), Entry::file(b"2", 1)),
        (p("/z"), Entry::file(b"3", 1)),
    ]));
    store.unreadable.insert(p("/secret"));
    let end = back_up(&mut store, 7, None).state;
    let Some(Status::Done { at, outcome }) = end.status() else {
        panic!("not done")
    };
    assert_eq!(at, Mtime::new(7));
    assert_eq!(outcome.unreadable, vec![p("/secret")]);
    assert_eq!(outcome.copied.files, 2);
    let tree = store.current.unwrap();
    assert!(tree.entries.contains_key(&p("/z")) && !tree.entries.contains_key(&p("/secret")));
}

#[test]
fn a_full_location_stops_the_run_and_leaves_the_last_backup() {
    let mut store = MemStore::new(BTreeMap::from([(p("/a"), Entry::file(b"1", 1))]));
    back_up(&mut store, 1, None);
    let old = store.current.clone();
    store.home.insert(p("/big"), Entry::file(&[0; 100], 1));
    store.location_room = Some(10);
    let end = back_up(&mut store, 2, None).state;
    assert!(matches!(
        end.status(),
        Some(Status::Failed {
            job: Job::BackingUp,
            reason: Failure::LocationFull,
            ..
        })
    ));
    assert_eq!(store.current, old);
}

#[test]
fn a_removed_drive_stops_the_run_and_the_next_run_recovers() {
    let mut store = MemStore::new(BTreeMap::from([
        (p("/a"), Entry::file(b"1", 1)),
        (p("/b"), Entry::file(b"1", 1)),
    ]));
    back_up(&mut store, 1, None);
    let old = store.current.clone();
    store.home.insert(p("/c"), Entry::file(b"1", 1));
    store.fail_after = Some(store.effects + 3);
    let end = back_up(&mut store, 2, None).state;
    assert!(matches!(
        end.status(),
        Some(Status::Failed {
            reason: Failure::LocationRemoved,
            ..
        })
    ));
    assert_eq!(store.current, old);
    store.fail_after = None;
    back_up(&mut store, 2, None);
    assert!(
        store
            .current
            .as_ref()
            .is_some_and(|t| t.entries.contains_key(&p("/c")))
    );
}

#[test]
fn cancel_is_taken_between_effects_and_leaves_the_last_backup() {
    let mut store = MemStore::new(BTreeMap::from([
        (p("/a"), Entry::file(b"1", 1)),
        (p("/b"), Entry::file(b"1", 1)),
    ]));
    back_up(&mut store, 1, None);
    let old = store.current.clone();
    store.home.insert(p("/c"), Entry::file(b"1", 1));
    let calls = Cell::new(0);
    let cancel = || {
        calls.set(calls.get() + 1);
        calls.get() > 2
    };
    let start = start_backup(&store, 2);
    let end = drive(
        &mut store,
        &FakeGroveSource::default(),
        start,
        &cancel,
        None,
    )
    .state;
    assert!(matches!(
        end.status(),
        Some(Status::Failed {
            job: Job::BackingUp,
            reason: Failure::Cancelled,
            ..
        })
    ));
    assert_eq!(store.current, old);
    assert!(store.incoming.is_none(), "the discard ran");
}

#[test]
fn a_cancel_after_the_commit_has_nothing_left_to_cancel() {
    let mut store = MemStore::new(BTreeMap::from([(p("/a"), Entry::file(b"1", 1))]));
    let seen = Cell::new(0);
    let cancel = || {
        seen.set(seen.get() + 1);
        seen.get() >= 6
    };
    let start = start_backup(&store, 2);
    let end = drive(
        &mut store,
        &FakeGroveSource::default(),
        start,
        &cancel,
        None,
    )
    .state;
    assert!(matches!(
        end.status(),
        Some(Status::Done { .. }) | Some(Status::Failed { .. })
    ));
    assert!(store.current.as_ref().is_some_and(complete) || store.current.is_none());
}

#[test]
fn a_restore_keeps_what_is_here_or_replaces_it_into_the_trash() {
    let mut source = MemStore::new(BTreeMap::from([(p("/a"), Entry::file(b"backup", 9))]));
    back_up(&mut source, 1, None);
    let mine = || {
        BTreeMap::from([
            (p("/a"), Entry::file(b"mine", 3)),
            (p("/keep"), Entry::file(b"k", 1)),
        ])
    };
    for (answer, expect_a) in [
        (Answer::KeepMine, &b"mine"[..]),
        (Answer::UseBackup, &b"backup"[..]),
    ] {
        let mut here = MemStore {
            home: mine(),
            current: source.current.clone(),
            ..MemStore::default()
        };
        let choice = Some(choose(answer));
        let plan = plan::restore(&here.backup_listing(), &here.home().unwrap(), choice).unwrap();
        let start = Event::StartRestore {
            plan,
            groves: vec![],
            taken: vec![],
        };
        let end = drive(
            &mut here,
            &FakeGroveSource::default(),
            start,
            &|| false,
            None,
        )
        .state;
        let Some(Status::Restored(out)) = end.status() else {
            panic!("not restored")
        };
        assert_eq!(
            here.home.get(&p("/a")).map(|e| e.content.clone()),
            Some(Content::File(expect_a.to_vec()))
        );
        assert!(here.home.contains_key(&p("/keep")), "nothing is removed");
        assert_eq!(here.trash.len(), usize::from(answer == Answer::UseBackup));
        assert_eq!(out.kept.files, u64::from(answer == Answer::KeepMine));
        assert_eq!(out.replaced.files, u64::from(answer == Answer::UseBackup));
    }
}

#[test]
fn a_grove_that_fails_does_not_undo_the_files() {
    struct Failing;
    impl GroveSource for Failing {
        fn records(&self) -> Result<Vec<GroveRecord>, SourceError> {
            Ok(vec![])
        }
        fn leave_out(&self) -> Result<Vec<Path>, SourceError> {
            Ok(vec![])
        }
        fn rebuild(&self, _: &GroveRecord) -> Result<(), SourceError> {
            Err(SourceError::Failed("no such image".to_owned()))
        }
    }
    let mut source = MemStore::new(BTreeMap::from([(p("/a"), Entry::file(b"x", 1))]));
    back_up(&mut source, 1, None);
    let mut fresh = MemStore {
        current: source.current.clone(),
        ..MemStore::default()
    };
    let plan = plan::restore(&fresh.backup_listing(), &fresh.home().unwrap(), None).unwrap();
    let record = GroveRecord {
        name: n("web"),
        image: "i".to_owned(),
        settings: GroveSettings::new(json!({})),
    };
    let start = Event::StartRestore {
        plan,
        groves: vec![record],
        taken: vec![],
    };
    let end = drive(&mut fresh, &Failing, start, &|| false, None).state;
    let Some(Status::Restored(out)) = end.status() else {
        panic!("not restored")
    };
    assert_eq!(
        out.groves,
        vec![(n("web"), GroveState::Failed("no such image".to_owned()))]
    );
    assert_eq!(out.added.files, 1);
    assert!(fresh.home.contains_key(&p("/a")));
    let _ = NodeKind::File;
    let _ = BackupStep::MakeFolder {
        path: p("/x"),
        mode: 0,
    };
}
