use alder_fileops::{Mtime, Name, Path, Size};
use proptest::prelude::*;

use crate::listing::{Listing, Node, NodeKind};
use crate::plan::{self, BackupPlan, BackupStep, RestorePlan, RestoreStep};
use crate::*;

fn p(text: &str) -> Path {
    Path::parse(text).unwrap()
}

fn file(path: &str, size: u64, mtime: u64) -> Node {
    Node::new(p(path), NodeKind::File, size, mtime, 0o644).with_identity(Some(mtime), Some(1))
}

fn dir(path: &str) -> Node {
    Node::new(p(path), NodeKind::Folder, 0, 0, 0o755)
}

const WORDS: &[&str] = &["Groves", ".cache", "node_modules", "a", "b", "c", "web"];

fn node_strategy() -> impl Strategy<Value = Node> {
    (
        prop::collection::vec(prop::sample::select(WORDS), 1..4),
        0u8..5,
        0u64..4,
        0u64..3,
        0u64..3,
        1u64..4,
        any::<bool>(),
    )
        .prop_map(|(names, kind, size, mtime, ctime, inode, tag)| {
            let path = names
                .iter()
                .fold(Path::root(), |q, w| q.join(&Name::new(w).unwrap()));
            let kind = match kind {
                0 | 1 => NodeKind::File,
                2 => NodeKind::Folder,
                3 => NodeKind::Link("t".to_owned()),
                _ => NodeKind::Special,
            };
            let mut node = Node::new(path, kind, size, mtime, 0o644);
            if node.kind == NodeKind::File {
                node.ctime = Some(ctime);
                node.inode = Some(inode);
            }
            node.cache_tag = tag && node.kind == NodeKind::Folder;
            node
        })
}

fn listing_strategy() -> impl Strategy<Value = Listing> {
    prop::collection::vec(node_strategy(), 0..12).prop_map(Listing::new)
}

fn exclusions_strategy() -> impl Strategy<Value = Exclusions> {
    (
        prop::collection::vec(
            prop::sample::select(vec![
                Rule::Caches,
                Rule::NodeModules,
                Rule::TaggedCacheFolders,
            ]),
            0..3,
        ),
        prop::collection::vec(
            prop::collection::vec(prop::sample::select(WORDS), 1..3),
            0..2,
        ),
    )
        .prop_map(|(named, folders)| {
            Exclusions::from_rules(named.into_iter().chain(folders.into_iter().map(|names| {
                Rule::Folder(
                    names
                        .iter()
                        .fold(Path::root(), |q, w| q.join(&Name::new(w).unwrap())),
                )
            })))
        })
}

fn choice_strategy() -> impl Strategy<Value = Option<Choice>> {
    prop::option::of(prop::bool::ANY.prop_map(|b| {
        choose(if b {
            Answer::UseBackup
        } else {
            Answer::KeepMine
        })
    }))
}

fn has_copy(plan: &BackupPlan) -> bool {
    plan.steps
        .iter()
        .any(|s| matches!(s, BackupStep::Copy { .. }))
}

/// Whether any step of the plan is at, or under, something the rules leave out. Judged without
/// the planner: from the listing's own tags and the rules.
fn leaks(plan: &BackupPlan, home: &Listing, ex: &Exclusions) -> bool {
    let tagged: Vec<&Path> = home
        .nodes()
        .iter()
        .filter(|n| n.cache_tag)
        .map(|n| &n.path)
        .collect();
    plan.steps.iter().any(|s| {
        let node = home.get(s.path());
        let facts = Facts {
            kind: node.map_or(alder_fileops::EntryKind::File, |n| match n.kind {
                NodeKind::Folder => alder_fileops::EntryKind::Folder,
                NodeKind::Link(_) => alder_fileops::EntryKind::Link,
                _ => alder_fileops::EntryKind::File,
            }),
            in_tagged_cache: tagged.iter().any(|t| s.path().starts_with(t)),
        };
        excluded(ex, s.path(), &facts).is_some()
            // A chosen path is left out whatever it is (a file too, #689), and everything under it:
            // checked here from the rule's own text, not through `excluded`.
            || ex
                .rules()
                .any(|r| matches!(r, Rule::Folder(f) if s.path().starts_with(f)))
    })
}

proptest! {
    #[test]
    fn hb1_no_step_is_at_or_under_a_left_out_path(
        home in listing_strategy(), last in listing_strategy(), ex in exclusions_strategy(),
    ) {
        prop_assert!(!leaks(&plan::backup(&home, &last, &ex), &home, &ex));
    }

    #[test]
    fn hb6_unchanged_is_not_copied(home in listing_strategy(), ex in exclusions_strategy()) {
        let first = plan::backup(&home, &Listing::default(), &ex);
        // The backup holds what the first run made: the same files, with their sizes and times.
        let kept: Vec<Node> = first.steps.iter().filter_map(|s| match s {
            BackupStep::Copy { path, .. } => home.get(path).cloned(),
            _ => None,
        }).collect();
        let second = plan::backup(&home, &Listing::new(kept), &ex);
        prop_assert!(!has_copy(&second));
        prop_assert_eq!(second.expected().1.files, first.expected().0.files);
    }

    #[test]
    fn hb2_restore_never_overwrites_unasked(
        backup in listing_strategy(), home in listing_strategy(), choice in choice_strategy(),
    ) {
        if let Ok(plan) = plan::restore(&backup, &home, choice) {
            prop_assert!(overwrites_only_asked(&plan, &home, choice));
        }
    }

    /// #709: a restore never makes a folder that Home already has.
    #[test]
    fn restore_does_not_make_a_folder_home_has(
        backup in listing_strategy(), home in listing_strategy(), choice in choice_strategy(),
    ) {
        if let Ok(plan) = plan::restore(&backup, &home, choice) {
            for step in &plan.steps {
                if let RestoreStep::MakeFolder { path, .. } = step {
                    let there = home.get(path).is_some_and(|n| n.kind == NodeKind::Folder);
                    prop_assert!(!there, "makes {path:?}, which Home has");
                }
            }
        }
    }

    #[test]
    fn hb2_restore_with_differences_needs_the_choice(
        backup in listing_strategy(), home in listing_strategy(),
    ) {
        let differs = plan::preview(&backup, &home).differs.files > 0
            || backup.nodes().iter().any(|n| n.kind != NodeKind::Special
                && plan::difference(n, home.get(&n.path)) == Difference::Differs);
        prop_assert_eq!(plan::restore(&backup, &home, None).is_err(), differs);
    }

    #[test]
    fn fh2_backup_dedup_sound_property(
        size in 0u64..1024,
        mtime in 0u64..1000,
        ctime1 in 0u64..1000,
        ctime2 in 0u64..1000,
        inode1 in 1u64..1000,
        inode2 in 1u64..1000,
    ) {
        let before = Listing::new(vec![
            Node::new(p("/a"), NodeKind::File, size, mtime, 0o644)
                .with_identity(Some(ctime1), Some(inode1)),
        ]);
        let now = Listing::new(vec![
            Node::new(p("/a"), NodeKind::File, size, mtime, 0o644)
                .with_identity(Some(ctime2), Some(inode2)),
        ]);
        let plan = plan::backup(&now, &before, &Exclusions::defaults());
        let linked = matches!(plan.steps.first(), Some(BackupStep::Link { .. }));
        prop_assert_eq!(linked, ctime1 == ctime2 && inode1 == inode2);
    }
}

/// HB2: every write onto a path that exists in Home is an `UseBackup` write directly preceded by
/// `MoveToTrash` of that path. (There is no removal step in the type.)
fn overwrites_only_asked(plan: &RestorePlan, home: &Listing, choice: Option<Choice>) -> bool {
    plan.steps.iter().enumerate().all(|(i, step)| {
        let writes = matches!(
            step,
            RestoreStep::Add { .. } | RestoreStep::AddLink { .. } | RestoreStep::MakeFolder { .. }
        );
        if !writes || home.get(step.path()).is_none() {
            return true;
        }
        let before = i.checked_sub(1).and_then(|j| plan.steps.get(j));
        choice.is_some_and(Choice::uses_backup)
            && before
                == Some(&RestoreStep::MoveToTrash {
                    path: step.path().clone(),
                })
    })
}

#[test]
fn hb1_the_property_catches_a_planner_that_ignores_the_rules() {
    let home = Listing::new(vec![dir("/a"), file("/a/b", 1, 1)]);
    let ex = Exclusions::from_rules([Rule::Folder(p("/a"))]);
    assert!(!leaks(
        &plan::backup(&home, &Listing::default(), &ex),
        &home,
        &ex
    ));
    let blind = plan::backup(&home, &Listing::default(), &Exclusions::from_rules([]));
    assert!(leaks(&blind, &home, &ex));
}

#[test]
fn hb6_the_property_catches_a_planner_that_always_copies() {
    let home = Listing::new(vec![file("/a", 1, 1)]);
    let ex = Exclusions::defaults();
    let first = plan::backup(&home, &Listing::default(), &ex);
    let second = plan::backup(&home, &home, &ex);
    assert!(
        first
            .steps
            .iter()
            .any(|s| matches!(s, BackupStep::Copy { .. }))
    );
    assert!(
        !second
            .steps
            .iter()
            .any(|s| matches!(s, BackupStep::Copy { .. }))
    );
    // A file whose time moved is copied: the link test is not "same name".
    let later = Listing::new(vec![file("/a", 1, 2)]);
    assert!(
        plan::backup(&later, &home, &ex)
            .steps
            .iter()
            .any(|s| matches!(s, BackupStep::Copy { .. }))
    );
}

#[test]
fn hb2_the_property_catches_a_plan_without_the_trash_step() {
    let backup = Listing::new(vec![file("/a", 5, 9)]);
    let home = Listing::new(vec![file("/a", 1, 1)]);
    let use_backup = Some(choose(Answer::UseBackup));
    let good = plan::restore(&backup, &home, use_backup).unwrap();
    assert!(overwrites_only_asked(&good, &home, use_backup));
    let mutant = RestorePlan {
        steps: good
            .steps
            .iter()
            .filter(|s| !matches!(s, RestoreStep::MoveToTrash { .. }))
            .cloned()
            .collect(),
    };
    assert!(!overwrites_only_asked(&mutant, &home, use_backup));
    // And a plan that writes there under "keep mine" is caught too.
    assert!(!overwrites_only_asked(
        &good,
        &home,
        Some(choose(Answer::KeepMine))
    ));
}

#[test]
fn a_backup_plan_makes_folders_first_stores_links_and_leaves_special_files_out() {
    let mut tagged = dir("/src/target");
    tagged.cache_tag = true;
    let home = Listing::new(vec![
        dir("/src"),
        file("/src/main.rs", 10, 1),
        tagged,
        file("/src/target/out", 99, 1),
        Node::new(p("/l"), NodeKind::Link("src".to_owned()), 0, 0, 0o777),
        Node::new(p("/sock"), NodeKind::Special, 0, 0, 0o600),
        file("/.cache/x", 7, 1),
    ]);
    let plan = plan::backup(&home, &Listing::default(), &Exclusions::defaults());
    let paths: Vec<String> = plan.steps.iter().map(|s| s.path().to_string()).collect();
    assert_eq!(paths, vec!["/l", "/src", "/src/main.rs"]);
    assert!(matches!(
        plan.steps.first(),
        Some(BackupStep::StoreLink { .. })
    ));
    assert_eq!(plan.special, vec![p("/sock")]);
    assert_eq!(
        plan.left_out,
        Counts {
            files: 2,
            bytes: Size::new(106)
        }
    );
    assert_eq!(plan.bytes_to_copy(), Size::new(10));
}

#[test]
fn a_changed_mode_is_copied_not_linked() {
    let before = Listing::new(vec![file("/a", 1, 1)]);
    let mut now = file("/a", 1, 1);
    now.mode = 0o755;
    let plan = plan::backup(&Listing::new(vec![now]), &before, &Exclusions::defaults());
    assert!(matches!(plan.steps.first(), Some(BackupStep::Copy { .. })));
}

#[test]
fn fh2_missing_v1_stamps_fall_back_to_copy() {
    let old_v1 = Listing::new(vec![Node::new(p("/a"), NodeKind::File, 10, 100, 0o644)]);
    let now = Listing::new(vec![
        Node::new(p("/a"), NodeKind::File, 10, 100, 0o644).with_identity(Some(500), Some(42)),
    ]);
    let plan = plan::backup(&now, &old_v1, &Exclusions::defaults());
    assert!(matches!(plan.steps.first(), Some(BackupStep::Copy { .. })));
}

#[test]
fn a_restore_adds_what_is_new_and_skips_what_is_identical() {
    let backup = Listing::new(vec![dir("/d"), file("/d/a", 1, 1), file("/b", 2, 2)]);
    let home = Listing::new(vec![dir("/d"), file("/d/a", 1, 1)]);
    let plan = plan::restore(&backup, &home, None).unwrap();
    assert_eq!(plan.steps.len(), 3);
    assert!(matches!(plan.steps.first(), Some(RestoreStep::Add { .. })));
    assert!(matches!(plan.steps.get(2), Some(RestoreStep::Skip { .. })));
    let pre = plan::preview(&backup, &home);
    assert_eq!(
        (pre.new.files, pre.identical.files, pre.differs.files),
        (1, 1, 0)
    );
}

#[test]
fn keep_mine_keeps_the_whole_subtree_of_a_clash() {
    // The backup has a folder where Home has a file.
    let backup = Listing::new(vec![dir("/x"), file("/x/a", 1, 1)]);
    let home = Listing::new(vec![file("/x", 3, 3)]);
    let keep = plan::restore(&backup, &home, Some(choose(Answer::KeepMine))).unwrap();
    assert!(
        keep.steps
            .iter()
            .all(|s| matches!(s, RestoreStep::Skip { .. }))
    );
    let swap = plan::restore(&backup, &home, Some(choose(Answer::UseBackup))).unwrap();
    assert!(matches!(
        swap.steps.first(),
        Some(RestoreStep::MoveToTrash { .. })
    ));
    assert!(matches!(
        swap.steps.get(1),
        Some(RestoreStep::MakeFolder { .. })
    ));
    assert_eq!(plan::restore(&backup, &home, None), Err(plan::NeedsChoice));
}

#[test]
fn an_entry_that_would_land_outside_home_refuses_the_whole_listing() {
    let node = file("/x", 1, 1);
    for bad in ["../etc/passwd", "/etc/passwd", "a/../../b", "a//b", ""] {
        assert!(
            Listing::from_raw(vec![
                ("ok".to_owned(), node.clone()),
                (bad.to_owned(), node.clone())
            ])
            .is_err(),
            "{bad:?}"
        );
    }
    let ok = Listing::from_raw(vec![("a/b".to_owned(), node)]).unwrap();
    assert_eq!(
        ok.nodes().first().map(|n| n.path.to_string()),
        Some("/a/b".to_owned())
    );
}

#[test]
fn nodes_sort_and_dedup() {
    let l = Listing::new(vec![
        file("/b", 1, 1),
        dir("/a"),
        file("/a/x", 1, 1),
        file("/b", 9, 9),
    ]);
    let paths: Vec<String> = l.nodes().iter().map(|n| n.path.to_string()).collect();
    assert_eq!(paths, vec!["/a", "/a/x", "/b"]);
    let _ = (Mtime::new(0), l.is_empty());
}
