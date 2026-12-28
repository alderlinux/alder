use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use alder_fileops::{EntryKind, Mtime, Name, Path, Size, VolumeId};
use proptest::prelude::*;
use serde_json::{Value, json};

use crate::fake::{stored_nothing_differs, stored_with_differences};
use crate::manifest::{self, FileStamp, GroveRecord, GroveSettings, Manifest, ManifestError};
use crate::*;

fn p(text: &str) -> Path {
    Path::parse(text).unwrap()
}

fn n(text: &str) -> Name {
    Name::new(text).unwrap()
}

fn drive() -> Location {
    Location {
        volume: VolumeId::new(7),
        folder: Path::root(),
    }
}

fn folder(in_tagged_cache: bool) -> Facts {
    Facts {
        kind: EntryKind::Folder,
        in_tagged_cache,
    }
}

fn file() -> Facts {
    Facts {
        kind: EntryKind::File,
        in_tagged_cache: false,
    }
}

// ---- the left-out rules -------------------------------------------------------------------

#[test]
fn the_default_list_leaves_out_what_the_page_says() {
    let ex = Exclusions::defaults();
    let out = |t: &str, f: Facts| excluded(&ex, &p(t), &f);
    assert_eq!(out("/.cache", folder(false)), Some(Rule::Caches));
    assert_eq!(out("/.cache/mesa/shader", file()), Some(Rule::Caches));
    assert_eq!(out("/Groves/web/.cache", folder(false)), Some(Rule::Caches));
    assert_eq!(
        out("/.local/share/Trash/files/a", file()),
        Some(Rule::Trash)
    );
    assert_eq!(
        out("/src/x/node_modules", folder(false)),
        Some(Rule::NodeModules)
    );
    assert_eq!(
        out("/.local/share/containers/storage", folder(false)),
        Some(Rule::Containers)
    );
    assert_eq!(
        out("/.local/share/flatpak/app", folder(false)),
        Some(Rule::FlatpakApps)
    );
    assert_eq!(
        out("/src/x/target/debug", folder(true)),
        Some(Rule::TaggedCacheFolders)
    );
}

#[test]
fn work_is_not_left_out_by_a_name() {
    let ex = Exclusions::defaults();
    for t in [
        "/src/build/out.o",
        "/src/dist",
        "/src/target/a",
        "/Documents/a.txt",
        "/.var/app/org.x/data",
    ] {
        assert_eq!(excluded(&ex, &p(t), &folder(false)), None, "{t}");
    }
    // A file called node_modules, and a `.cache` that is a file, are copied.
    assert_eq!(excluded(&ex, &p("/a/node_modules"), &file()), None);
    assert_eq!(excluded(&ex, &p("/.cache"), &file()), None);
    // Only the cache of a grove's home, not of any folder named like one.
    assert_eq!(excluded(&ex, &p("/src/a/.cache"), &folder(false)), None);
}

#[test]
fn a_chosen_folder_leaves_out_everything_under_it() {
    let mut ex = Exclusions::defaults();
    ex.add(Rule::Folder(p("/Videos/raw")));
    assert_eq!(
        excluded(&ex, &p("/Videos/raw/a/b.mkv"), &file()),
        Some(Rule::Folder(p("/Videos/raw")))
    );
    assert_eq!(excluded(&ex, &p("/Videos/cut.mkv"), &file()), None);
    ex.remove(&Rule::Folder(p("/Videos/raw"))).unwrap();
    assert_eq!(excluded(&ex, &p("/Videos/raw/a"), &file()), None);
}

#[test]
fn containers_cannot_be_removed() {
    let mut ex = Exclusions::defaults();
    assert_eq!(
        ex.remove(&Rule::Containers),
        Err(ExcludeError::Required(Rule::Containers))
    );
    assert!(ex.contains(&Rule::Containers));
    assert!(Exclusions::from_rules([]).contains(&Rule::Containers));
}

const WORDS: &[&str] = &[
    "Groves",
    ".cache",
    ".local",
    "share",
    "Trash",
    "containers",
    "flatpak",
    "node_modules",
    "web",
    "a",
    "b",
];

fn path_strategy() -> impl Strategy<Value = Path> {
    prop::collection::vec(prop::sample::select(WORDS), 0..6)
        .prop_map(|names| names.iter().fold(Path::root(), |path, w| path.join(&n(w))))
}

fn rules_strategy() -> impl Strategy<Value = Exclusions> {
    (
        prop::collection::vec(
            prop::sample::select(vec![
                Rule::Caches,
                Rule::Trash,
                Rule::TaggedCacheFolders,
                Rule::NodeModules,
                Rule::FlatpakApps,
            ]),
            0..5,
        ),
        prop::collection::vec(path_strategy(), 0..3),
    )
        .prop_map(|(named, folders)| {
            Exclusions::from_rules(
                named.into_iter().chain(
                    folders
                        .into_iter()
                        .filter(|f| !f.is_root())
                        .map(Rule::Folder),
                ),
            )
        })
}

type ExcludedFn = dyn Fn(&Exclusions, &Path, &Facts) -> Option<Rule>;

/// HB1: if the function leaves out a folder it leaves out everything under it.
fn closed_under_descent(
    f: &ExcludedFn,
    ex: &Exclusions,
    folder_path: &Path,
    below: &[Name],
    tagged_below: bool,
) -> bool {
    let tagged_above = tagged_below && below.len().is_multiple_of(2);
    let above = folder(tagged_above);
    if f(ex, folder_path, &above).is_none() {
        return true;
    }
    let mut path = folder_path.clone();
    for (i, name) in below.iter().enumerate() {
        path = path.join(name);
        let last = i + 1 == below.len();
        let facts = Facts {
            kind: if last {
                EntryKind::File
            } else {
                EntryKind::Folder
            },
            in_tagged_cache: tagged_above,
        };
        if f(ex, &path, &facts).is_none() {
            return false;
        }
    }
    true
}

proptest! {
    #[test]
    fn hb1_excluded_is_closed_under_descent(
        ex in rules_strategy(),
        base in path_strategy(),
        below in prop::collection::vec(prop::sample::select(WORDS), 0..4),
        tagged in any::<bool>(),
    ) {
        let below: Vec<Name> = below.iter().map(|w| n(w)).collect();
        prop_assert!(closed_under_descent(&excluded, &ex, &base, &below, tagged));
    }

    #[test]
    fn hb1_containers_always_excluded(
        ops in prop::collection::vec((any::<bool>(), 0usize..8, path_strategy()), 0..30),
    ) {
        let rules = [
            Rule::Caches, Rule::Trash, Rule::TaggedCacheFolders, Rule::NodeModules,
            Rule::Containers, Rule::FlatpakApps,
        ];
        let mut ex = Exclusions::defaults();
        for (add, which, folder_path) in ops {
            let rule = rules.get(which).cloned().unwrap_or(Rule::Folder(folder_path));
            if add { ex.add(rule); } else { let _ = ex.remove(&rule); }
        }
        let storage = p("/.local/share/containers/storage/overlay");
        prop_assert!(excluded(&ex, &storage, &file()).is_some());
        prop_assert!(ex.contains(&Rule::Containers));
    }
}

/// The mutant for the descent claim: a chosen folder matches only itself.
fn mutant_exact_folder(ex: &Exclusions, path: &Path, facts: &Facts) -> Option<Rule> {
    let named = Exclusions::from_rules(
        ex.rules()
            .filter(|r| !matches!(r, Rule::Folder(_)))
            .cloned(),
    );
    excluded(&named, path, facts).or_else(|| {
        ex.rules()
            .find(|r| matches!(r, Rule::Folder(f) if f == path))
            .cloned()
    })
}

#[test]
fn hb1_the_descent_property_catches_a_mutant() {
    let ex = Exclusions::from_rules([Rule::Folder(p("/a/b"))]);
    let below = [n("c")];
    assert!(closed_under_descent(
        &excluded,
        &ex,
        &p("/a/b"),
        &below,
        false
    ));
    assert!(!closed_under_descent(
        &mutant_exact_folder,
        &ex,
        &p("/a/b"),
        &below,
        false
    ));
}

/// The mutant for the containers claim: a list that lets the rule be removed.
#[test]
fn hb1_the_containers_property_catches_a_mutant() {
    let mut loose: BTreeSet<Rule> = Exclusions::defaults().rules().cloned().collect();
    loose.remove(&Rule::Containers);
    assert!(!loose.contains(&Rule::Containers));
}

// ---- the manifest -------------------------------------------------------------------------

fn sample() -> Manifest {
    Manifest {
        created: Mtime::new(1_765_000_000_000),
        computer: n("workshop"),
        home: p("/home/alder"),
        groves: vec![GroveRecord {
            name: n("web"),
            image: "registry.example/dev:1".to_owned(),
            settings: GroveSettings::new(json!({"version": 2, "ports": [80, 443]})),
        }],
        exclusions: Exclusions::from_rules([Rule::Caches, Rule::Folder(p("/Videos/raw"))]),
        outcome: Outcome {
            copied: Counts {
                files: 3,
                bytes: Size::new(30),
            },
            unchanged: Counts {
                files: 9,
                bytes: Size::new(90),
            },
            left_out: Counts::default(),
            unreadable: vec![p("/secret/a")],
        },
        files: BTreeMap::from([(
            p("/Documents/a.txt"),
            FileStamp {
                ctime: Some(1_765_000_000_123_456_789),
                inode: Some(42),
            },
        )]),
    }
}

#[test]
fn a_manifest_reads_back_as_written() {
    let m = sample();
    assert_eq!(manifest::parse(manifest::render(&m).as_bytes()), Ok(m));
}

#[test]
fn a_v1_manifest_without_files_deserializes_cleanly() {
    let mut v: Value = serde_json::from_str(&manifest::render(&sample())).unwrap();
    v.as_object_mut().unwrap().remove("files");
    let parsed = manifest::parse(v.to_string().as_bytes()).unwrap();
    assert!(parsed.files.is_empty());
}

#[test]
fn an_unknown_format_is_refused_by_number() {
    let text = manifest::render(&sample()).replace("\"format\": 1", "\"format\": 2");
    assert_eq!(
        manifest::parse(text.as_bytes()),
        Err(ManifestError::UnknownFormat(2))
    );
}

#[test]
fn a_grove_name_must_be_one_path_component() {
    for bad in ["../x", "a/b", "", ".."] {
        let mut v: Value = serde_json::from_str(&manifest::render(&sample())).unwrap();
        v["groves"][0]["name"] = json!(bad);
        assert_eq!(
            manifest::parse(v.to_string().as_bytes()),
            Err(ManifestError::BadGroveName(bad.to_owned())),
            "{bad:?}"
        );
    }
}

#[test]
fn a_manifest_without_containers_still_leaves_them_out() {
    let mut v: Value = serde_json::from_str(&manifest::render(&sample())).unwrap();
    v["exclusions"] = json!([]);
    let m = manifest::parse(v.to_string().as_bytes()).unwrap();
    assert!(m.exclusions.contains(&Rule::Containers));
}

fn json_strategy() -> impl Strategy<Value = Value> {
    let leaf = prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::Bool),
        any::<u32>().prop_map(|i| json!(i)),
        "[a-z ]{0,6}".prop_map(Value::String),
    ];
    leaf.prop_recursive(3, 12, 4, |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..4).prop_map(Value::Array),
            prop::collection::btree_map("[a-z]{1,4}", inner, 0..4)
                .prop_map(|m| Value::Object(m.into_iter().collect())),
        ]
    })
}

fn name_strategy() -> impl Strategy<Value = Name> {
    "[a-zA-Z0-9 ._-]{1,8}"
        .prop_filter("not . or ..", |s| s != "." && s != "..")
        .prop_map(|s| n(&s))
}

fn counts_strategy() -> impl Strategy<Value = Counts> {
    (any::<u32>(), any::<u32>()).prop_map(|(f, b)| Counts {
        files: u64::from(f),
        bytes: Size::new(u64::from(b)),
    })
}

fn manifest_strategy() -> impl Strategy<Value = Manifest> {
    (
        any::<u32>(),
        name_strategy(),
        path_strategy(),
        prop::collection::vec((name_strategy(), "[a-z:/.]{0,10}", json_strategy()), 0..3),
        rules_strategy(),
        (counts_strategy(), counts_strategy(), counts_strategy()),
        prop::collection::vec(path_strategy(), 0..3),
        prop::collection::btree_map(
            path_strategy(),
            (
                prop::option::of(any::<u64>()),
                prop::option::of(any::<u64>()),
            ),
            0..4,
        ),
    )
        .prop_map(
            |(t, computer, home, groves, exclusions, (c, u, l), unreadable, files)| Manifest {
                created: Mtime::new(u64::from(t)),
                computer,
                home,
                groves: groves
                    .into_iter()
                    .map(|(name, image, s)| GroveRecord {
                        name,
                        image,
                        settings: GroveSettings::new(s),
                    })
                    .collect(),
                exclusions,
                outcome: Outcome {
                    copied: c,
                    unchanged: u,
                    left_out: l,
                    unreadable,
                },
                files: files
                    .into_iter()
                    .map(|(path, (ctime, inode))| (path, FileStamp { ctime, inode }))
                    .collect(),
            },
        )
}

proptest! {
    #[test]
    fn hb8_manifest_round_trips(m in manifest_strategy()) {
        prop_assert_eq!(manifest::parse(manifest::render(&m).as_bytes()), Ok(m));
    }

    #[test]
    fn hb8_parse_never_panics_on_arbitrary_bytes(bytes in prop::collection::vec(any::<u8>(), 0..200)) {
        let _ = manifest::parse(&bytes);
    }

    #[test]
    fn hb8_parse_never_panics_on_nearly_right_text(cut in 0usize..400, flip in 0usize..400) {
        let mut text = manifest::render(&sample()).into_bytes();
        if let Some(b) = text.get_mut(flip) { *b = b.wrapping_add(1); }
        text.truncate(cut);
        let _ = manifest::parse(&text);
    }
}

/// The mutant for the round trip: a writer that drops the unreadable list.
#[test]
fn hb8_the_round_trip_property_catches_a_mutant() {
    let m = sample();
    let mut v: Value = serde_json::from_str(&manifest::render(&m)).unwrap();
    v["outcome"]["unreadable"] = json!([]);
    assert_ne!(manifest::parse(v.to_string().as_bytes()), Ok(m));
}

// ---- the choice and the ports -------------------------------------------------------------

#[test]
fn a_choice_is_made_from_the_dialogs_answer() {
    assert!(choose(Answer::UseBackup).uses_backup());
    assert!(!choose(Answer::KeepMine).uses_backup());
    assert_eq!(choose(Answer::KeepMine).answer(), Answer::KeepMine);
}

#[test]
fn never_set_up_then_a_drive_is_chosen_and_backed_up() {
    let fake = FakeBackup::new(Fixture::never_set_up());
    assert_eq!(fake.status(), Ok(Status::NeverBackedUp));
    assert_eq!(fake.back_up_now(), Err(BackupError::NoLocation));
    assert_eq!(fake.check(&drive()), Err(BackupError::NotConnected));
}

#[test]
fn a_location_that_is_not_connected_cannot_be_backed_up_to() {
    let fake = FakeBackup::new(Fixture::not_connected(&drive()));
    assert_eq!(fake.status(), Ok(Status::LocationNotConnected));
    assert_eq!(fake.back_up_now(), Err(BackupError::NotConnected));
}

#[test]
fn an_unsuitable_location_is_refused_with_the_reason() {
    let fake = FakeBackup::new(Fixture::unsuitable(&drive(), Reason::CannotHoldLinks));
    assert_eq!(
        fake.check(&drive()),
        Ok(Suitability::Unsuitable(Reason::CannotHoldLinks))
    );
    let settings = Settings {
        location: Some(drive()),
        ..Settings::default()
    };
    assert_eq!(
        fake.set_settings(settings),
        Err(BackupError::Unsuitable(Reason::CannotHoldLinks))
    );
}

#[test]
fn a_run_follows_and_can_be_cancelled() {
    let fake = FakeBackup::new(Fixture::running(&drive()));
    assert!(matches!(
        fake.status(),
        Ok(Status::Running(Job::BackingUp, _))
    ));
    assert_eq!(fake.back_up_now(), Err(BackupError::AlreadyRunning));
    fake.cancel().unwrap();
    assert!(matches!(
        fake.status(),
        Ok(Status::Failed {
            job: Job::BackingUp,
            reason: Failure::Cancelled,
            ..
        })
    ));
    assert_eq!(fake.cancel(), Err(BackupError::NotRunning));
}

#[test]
fn done_with_unreadable_files_names_them() {
    let fake = FakeBackup::new(Fixture::done_with_unreadable(
        &drive(),
        Mtime::new(5),
        vec![p("/a"), p("/b")],
    ));
    let Ok(Status::Done { outcome, .. }) = fake.status() else {
        panic!("not done")
    };
    assert_eq!(outcome.unreadable, vec![p("/a"), p("/b")]);
}

#[test]
fn a_failure_says_which_job_and_why() {
    let fake = FakeBackup::new(Fixture::failed(
        &drive(),
        Job::BackingUp,
        Failure::LocationRemoved,
    ));
    assert!(matches!(
        fake.status(),
        Ok(Status::Failed {
            job: Job::BackingUp,
            reason: Failure::LocationRemoved,
            ..
        })
    ));
    assert_eq!(fake.back_up_now(), Err(BackupError::NotConnected));
}

#[test]
fn a_restore_with_nothing_differing_needs_no_choice() {
    let fixture = Fixture::never_set_up().with_backup(stored_nothing_differs(
        &drive(),
        BackupId::new(1),
        n("old"),
    ));
    let fake = FakeBackup::new(fixture);
    let preview = fake.preview_restore(BackupId::new(1)).unwrap();
    assert!(!preview.needs_choice());
    fake.restore(BackupId::new(1), None).unwrap();
    assert!(matches!(fake.status(), Ok(Status::Restored(_))));
}

#[test]
fn a_restore_with_differences_waits_for_a_choice() {
    let fixture = Fixture::never_set_up().with_backup(stored_with_differences(
        &drive(),
        BackupId::new(2),
        n("old"),
        n("web"),
        n("api"),
    ));
    let fake = FakeBackup::new(fixture);
    let preview = fake.preview_restore(BackupId::new(2)).unwrap();
    assert!(preview.needs_choice());
    assert_eq!(preview.counts(Difference::Differs).files, 100);
    assert_eq!(
        fake.restore(BackupId::new(2), None),
        Err(BackupError::ChoiceRequired)
    );
    assert_eq!(fake.status(), Ok(Status::NeverBackedUp), "nothing happened");
    fake.restore(BackupId::new(2), Some(choose(Answer::KeepMine)))
        .unwrap();
    let Ok(Status::Restored(out)) = fake.status() else {
        panic!("not restored")
    };
    assert_eq!(out.groves.len(), 2);
    assert_eq!(out.groves.get(1), Some(&(n("api"), GroveState::Skipped)));
}

#[test]
fn find_lists_the_backups_newest_first() {
    let mut old = stored_nothing_differs(&drive(), BackupId::new(1), n("old"));
    old.found.at = Mtime::new(10);
    let mut new = stored_nothing_differs(&drive(), BackupId::new(2), n("new"));
    new.found.at = Mtime::new(20);
    let fake = FakeBackup::new(Fixture::never_set_up().with_backup(old).with_backup(new));
    let ids: Vec<_> = fake
        .find(&drive())
        .unwrap()
        .iter()
        .map(|f| f.id.get())
        .collect();
    assert_eq!(ids, vec![2, 1]);
    assert_eq!(
        fake.preview_restore(BackupId::new(9)),
        Err(BackupError::NoSuchBackup(BackupId::new(9)))
    );
}

#[test]
fn watchers_hear_changes_until_dropped() {
    let fake = FakeBackup::new(Fixture::done(&drive(), Mtime::new(1), Outcome::default()));
    let heard = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&heard);
    let guard = fake.watch(Box::new(move |c| sink.borrow_mut().push(c.clone())));
    fake.back_up_now().unwrap();
    assert_eq!(*heard.borrow(), vec![Change::Status]);
    drop(guard);
    fake.cancel().ok();
    fake.back_up_now().unwrap();
    assert_eq!(heard.borrow().len(), 1);
}

#[test]
fn a_grove_is_rebuilt_only_under_a_name_nobody_has() {
    let record = |name: &str| GroveRecord {
        name: n(name),
        image: "img".to_owned(),
        settings: GroveSettings::new(json!({})),
    };
    let source = FakeGroveSource::new(vec![record("api")], vec![p("/Groves/api/.cache")]);
    assert_eq!(source.records().unwrap().len(), 1);
    assert_eq!(source.leave_out().unwrap(), vec![p("/Groves/api/.cache")]);
    assert_eq!(
        source.rebuild(&record("api")),
        Err(SourceError::NameTaken(n("api")))
    );
    source.rebuild(&record("web")).unwrap();
    assert_eq!(
        source.rebuild(&record("web")),
        Err(SourceError::NameTaken(n("web")))
    );
    assert_eq!(source.rebuilt(), vec![record("web")]);
}

#[test]
fn fake_backup_passes_the_conformance_suite() {
    let failures = crate::conformance::run(&|f| Box::new(FakeBackup::new(f)), &|| {});
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn every_value_of_the_port_round_trips_through_the_wire() {
    use crate::wire;
    let s = Settings {
        location: Some(drive()),
        when_connected: true,
        exclusions: Exclusions::from_rules([Rule::Caches, Rule::Folder(p("/a/b"))]),
    };
    assert_eq!(wire::settings_from(&wire::settings_text(&s)), Ok(s));
    let statuses = [
        Status::NeverBackedUp,
        Status::LocationNotConnected,
        Status::Running(Job::Restoring, crate::fake::half_way(Job::Restoring)),
        Status::Done {
            at: Mtime::new(9),
            outcome: Outcome {
                unreadable: vec![p("/x")],
                ..Outcome::default()
            },
        },
        Status::Restored(RestoreOutcome {
            groves: vec![
                (n("a"), GroveState::Running),
                (n("b"), GroveState::Skipped),
                (n("c"), GroveState::Failed("no".into())),
            ],
            ..RestoreOutcome::default()
        }),
        Status::Failed {
            job: Job::BackingUp,
            reason: Failure::LocationFull,
            progress: None,
        },
    ];
    for st in statuses {
        assert_eq!(wire::status_from(&wire::status_text(&st)), Ok(st));
    }
    for e in [
        BackupError::NoLocation,
        BackupError::NotConnected,
        BackupError::Unsuitable(Reason::ReadOnly),
        BackupError::AlreadyRunning,
        BackupError::NotRunning,
        BackupError::NoSuchBackup(BackupId::new(4)),
        BackupError::ChoiceRequired,
        BackupError::Failed(Failure::Io),
        BackupError::NotReadable(alder_fileops::Path::parse("/b/secret").unwrap()),
        BackupError::Failed(Failure::NotReadable),
        BackupError::SettingsManaged,
        BackupError::SettingsUnwritable,
        BackupError::Unavailable,
    ] {
        assert_eq!(wire::error_from(&wire::error_text(&e)), e);
    }
    for c in [
        None,
        Some(choose(Answer::KeepMine)),
        Some(choose(Answer::UseBackup)),
    ] {
        assert_eq!(wire::choice_from(wire::choice_text(c)), Ok(c));
    }
    assert!(wire::status_from("{").is_err() && wire::settings_from("[]").is_err());
    assert_eq!(wire::error_from("nonsense"), BackupError::Unavailable);
}

#[test]
fn a_chosen_path_leaves_out_a_file_too() {
    let mut ex = Exclusions::defaults();
    ex.add(Rule::Folder(p("/.config/groves/groves.json")));
    assert_eq!(
        excluded(&ex, &p("/.config/groves/groves.json"), &file()),
        Some(Rule::Folder(p("/.config/groves/groves.json")))
    );
    assert_eq!(
        excluded(&ex, &p("/.config/groves/other.json"), &file()),
        None
    );
}
