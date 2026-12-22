use super::*;
use alloc::vec;
use alloc::vec::Vec;
use proptest::prelude::*;

fn n(s: &str) -> Name {
    Name(s.as_bytes().to_vec())
}

fn src(id: u32, parent: Option<u32>, name: &str, kind: Kind, target: Target) -> Source {
    Source {
        id: EntryId(id),
        parent: parent.map(EntryId),
        name: n(name),
        kind,
        size: 10,
        target,
        taken: Vec::new(),
    }
}

fn dest(taken: &[&str]) -> Destination {
    Destination {
        taken: taken.iter().map(|t| n(t)).collect(),
        inside_source: None,
    }
}

fn exists(kind: Kind, identical: bool) -> Target {
    Target::Exists { kind, identical }
}

fn actions(p: &Plan) -> Vec<Action> {
    p.steps.iter().map(|s| s.action.clone()).collect()
}

#[test]
fn names_for_keep_both() {
    let none: [&Name; 0] = [];
    assert_eq!(fresh_name(&n("a.txt"), false, &none), Some(n("a (2).txt")));
    let two = n("a (2).txt");
    assert_eq!(
        fresh_name(&n("a.txt"), false, &[&two]),
        Some(n("a (3).txt"))
    );
    assert_eq!(
        fresh_name(&n("README"), false, &none),
        Some(n("README (2)"))
    );
    assert_eq!(
        fresh_name(&n(".bashrc"), false, &none),
        Some(n(".bashrc (2)"))
    );
    assert_eq!(fresh_name(&n("v1.2"), true, &none), Some(n("v1.2 (2)")));
    assert_eq!(fresh_name(&n("x."), false, &none), Some(n("x. (2)")));
    assert_eq!(
        fresh_name(&n("a.tar.gz"), false, &none),
        Some(n("a.tar (2).gz"))
    );
    let ten: Vec<Name> = (2..12).map(|i| n(&alloc::format!("f ({i})"))).collect();
    let refs: Vec<&Name> = ten.iter().collect();
    assert_eq!(fresh_name(&n("f"), false, &refs), Some(n("f (12)")));
}

#[test]
fn the_three_answers_of_the_copy_conflict_dialog() {
    let s = [
        src(1, None, "a.txt", Kind::File, exists(Kind::File, false)),
        src(2, None, "b.txt", Kind::File, exists(Kind::File, false)),
        src(3, None, "c.txt", Kind::File, exists(Kind::File, false)),
        src(4, None, "same.txt", Kind::File, exists(Kind::File, true)),
        src(5, None, "new.txt", Kind::File, Target::Absent),
    ];
    let d = dest(&["a.txt", "b.txt", "c.txt", "same.txt"]);
    let asked = plan(Op::Copy, &s, &d, &Policy::default()).unwrap();
    assert_eq!(
        actions(&asked)[..4],
        [
            Action::Ask(Conflict::Differs),
            Action::Ask(Conflict::Differs),
            Action::Ask(Conflict::Differs),
            Action::Skip(SkipReason::Identical)
        ]
    );
    // The rest of the job goes on while conflicts wait.
    assert!(matches!(actions(&asked)[4], Action::Create { .. }));

    let policy = Policy {
        answers: vec![
            (EntryId(1), Answer::Skip),
            (
                EntryId(2),
                Answer::Replace(ReplacePermit::Entry(EntryId(2))),
            ),
            (EntryId(3), Answer::KeepBoth),
        ],
        rest: None,
    };
    let done = actions(&plan(Op::Copy, &s, &d, &policy).unwrap());
    assert_eq!(done[0], Action::Skip(SkipReason::Chosen));
    assert_eq!(
        done[1],
        Action::Replace {
            size: 10,
            how: Transfer::Copy,
            permit: ReplacePermit::Entry(EntryId(2))
        }
    );
    assert_eq!(
        done[2],
        Action::Create {
            name: n("c (2).txt"),
            size: 10,
            how: Transfer::Copy
        }
    );
}

#[test]
fn do_the_same_for_the_rest() {
    let s = [
        src(1, None, "a", Kind::File, exists(Kind::File, false)),
        src(2, None, "b", Kind::File, exists(Kind::File, false)),
        src(3, None, "c", Kind::Folder, exists(Kind::File, false)),
    ];
    let d = dest(&["a", "b", "c"]);
    let rest_replace = Policy {
        answers: vec![(EntryId(1), Answer::Skip)],
        rest: Some(Rest::Replace(ReplacePermit::Rest)),
    };
    let a = actions(&plan(Op::Copy, &s, &d, &rest_replace).unwrap());
    assert_eq!(a[0], Action::Skip(SkipReason::Chosen));
    assert!(matches!(
        a[1],
        Action::Replace {
            permit: ReplacePermit::Rest,
            ..
        }
    ));
    // Replace cannot apply to a folder over a file: that one is asked.
    assert_eq!(a[2], Action::Ask(Conflict::KindMismatch));
    let rest_skip = Policy {
        answers: vec![],
        rest: Some(Rest::Skip),
    };
    assert!(
        actions(&plan(Op::Copy, &s, &d, &rest_skip).unwrap())
            .iter()
            .all(|x| *x == Action::Skip(SkipReason::Chosen))
    );
}

#[test]
fn folders_merge_and_children_conflict_on_their_own() {
    let mut photos = src(1, None, "Photos", Kind::Folder, exists(Kind::Folder, false));
    photos.taken = vec![n("a.jpg")];
    let s = [
        photos,
        src(2, Some(1), "a.jpg", Kind::File, exists(Kind::File, false)),
        src(3, Some(1), "b.jpg", Kind::File, Target::Absent),
    ];
    let a = actions(&plan(Op::Copy, &s, &dest(&["Photos"]), &Policy::default()).unwrap());
    assert_eq!(a[0], Action::Merge);
    assert_eq!(a[1], Action::Ask(Conflict::Differs));
    assert!(matches!(a[2], Action::Create { .. }));
}

#[test]
fn keep_both_inside_a_merged_folder_avoids_what_is_in_it() {
    let mut photos = src(1, None, "Photos", Kind::Folder, exists(Kind::Folder, false));
    photos.taken = vec![n("a.jpg"), n("a (2).jpg")];
    let s = [
        photos,
        src(2, Some(1), "a.jpg", Kind::File, exists(Kind::File, false)),
    ];
    let policy = Policy {
        answers: vec![(EntryId(2), Answer::KeepBoth)],
        rest: None,
    };
    let a = actions(&plan(Op::Copy, &s, &dest(&["Photos"]), &policy).unwrap());
    assert_eq!(
        a[1],
        Action::Create {
            name: n("a (3).jpg"),
            size: 10,
            how: Transfer::Copy
        }
    );
}

#[test]
fn a_file_over_a_folder_and_a_folder_over_a_file_are_conflicts_even_if_flagged_identical() {
    let s = [
        src(1, None, "x", Kind::File, exists(Kind::Folder, true)),
        src(2, None, "y", Kind::Folder, exists(Kind::File, true)),
    ];
    let a = actions(&plan(Op::Copy, &s, &dest(&["x", "y"]), &Policy::default()).unwrap());
    assert_eq!(
        a,
        [
            Action::Ask(Conflict::KindMismatch),
            Action::Ask(Conflict::KindMismatch)
        ]
    );
}

#[test]
fn keep_both_on_a_folder_makes_the_inside_fresh() {
    let s = [
        src(1, None, "Photos", Kind::Folder, exists(Kind::File, false)),
        // The caller computed this against the existing thing; it no longer applies.
        src(2, Some(1), "a.jpg", Kind::File, exists(Kind::File, false)),
    ];
    let policy = Policy {
        answers: vec![(EntryId(1), Answer::KeepBoth)],
        rest: None,
    };
    let a = actions(&plan(Op::Copy, &s, &dest(&["Photos"]), &policy).unwrap());
    assert_eq!(
        a[0],
        Action::CreateFolder {
            name: n("Photos (2)"),
            how: Transfer::Copy
        }
    );
    assert_eq!(
        a[1],
        Action::Create {
            name: n("a.jpg"),
            size: 10,
            how: Transfer::Copy
        }
    );
}

#[test]
fn skipped_and_unanswered_folders_hold_their_children() {
    let s = [
        src(1, None, "d", Kind::Folder, exists(Kind::File, false)),
        src(2, Some(1), "x", Kind::File, Target::Absent),
        src(3, None, "e", Kind::Folder, exists(Kind::File, false)),
        src(4, Some(3), "y", Kind::File, Target::Absent),
    ];
    let policy = Policy {
        answers: vec![(EntryId(3), Answer::Skip)],
        rest: None,
    };
    let a = actions(&plan(Op::Copy, &s, &dest(&["d", "e"]), &policy).unwrap());
    assert_eq!(a[0], Action::Ask(Conflict::KindMismatch));
    assert_eq!(a[1], Action::Held(EntryId(1)));
    assert_eq!(a[2], Action::Skip(SkipReason::Chosen));
    assert_eq!(a[3], Action::Skip(SkipReason::Under(EntryId(3))));
}

#[test]
fn copy_into_the_same_folder_duplicates_and_move_does_nothing() {
    let s = [src(1, None, "a.txt", Kind::File, Target::Itself)];
    let d = dest(&["a.txt"]);
    assert_eq!(
        actions(&plan(Op::Copy, &s, &d, &Policy::default()).unwrap()),
        [Action::Create {
            name: n("a (2).txt"),
            size: 10,
            how: Transfer::Copy
        }]
    );
    assert_eq!(
        actions(&plan(Op::Move { same_device: true }, &s, &d, &Policy::default()).unwrap()),
        [Action::Skip(SkipReason::SameLocation)]
    );
}

#[test]
fn the_transfer_follows_the_operation() {
    let s = [src(1, None, "a", Kind::File, Target::Absent)];
    let how = |op| match &plan(op, &s, &dest(&[]), &Policy::default()).unwrap().steps[0].action {
        Action::Create { how, .. } => *how,
        other => panic!("{other:?}"),
    };
    assert_eq!(how(Op::Copy), Transfer::Copy);
    assert_eq!(how(Op::Move { same_device: true }), Transfer::Rename);
    assert_eq!(
        how(Op::Move { same_device: false }),
        Transfer::CopyThenRemove
    );
}

#[test]
fn refusals() {
    let f = |id| src(id, None, "a", Kind::File, Target::Absent);
    let d = dest(&[]);
    let p = Policy::default();
    assert_eq!(
        plan(Op::Copy, &[f(1), f(1)], &d, &p),
        Err(Refusal::DuplicateEntry(EntryId(1)))
    );
    assert_eq!(
        plan(Op::Copy, &[f(1), f(2)], &d, &p),
        Err(Refusal::DuplicateName(EntryId(2)))
    );
    assert_eq!(
        plan(
            Op::Copy,
            &[src(1, None, "", Kind::File, Target::Absent)],
            &d,
            &p
        ),
        Err(Refusal::BadName(EntryId(1)))
    );
    assert_eq!(
        plan(
            Op::Copy,
            &[src(1, None, "a/b", Kind::File, Target::Absent)],
            &d,
            &p
        ),
        Err(Refusal::BadName(EntryId(1)))
    );
    assert_eq!(
        plan(
            Op::Copy,
            &[src(2, Some(1), "a", Kind::File, Target::Absent)],
            &d,
            &p
        ),
        Err(Refusal::BadParent(EntryId(2)))
    );
    assert_eq!(
        plan(
            Op::Copy,
            &[f(1), src(2, Some(1), "x", Kind::File, Target::Absent)],
            &d,
            &p
        ),
        Err(Refusal::BadParent(EntryId(2)))
    );
    let bad = Policy {
        answers: vec![(EntryId(9), Answer::Skip)],
        rest: None,
    };
    assert_eq!(
        plan(Op::Copy, &[f(1)], &d, &bad),
        Err(Refusal::BadAnswer(EntryId(9)))
    );
    let wrong = Policy {
        answers: vec![(
            EntryId(1),
            Answer::Replace(ReplacePermit::Entry(EntryId(2))),
        )],
        rest: None,
    };
    assert_eq!(
        plan(Op::Copy, &[f(1)], &d, &wrong),
        Err(Refusal::BadAnswer(EntryId(1)))
    );
    let mismatch = [src(1, None, "a", Kind::Folder, exists(Kind::File, false))];
    let replace = Policy {
        answers: vec![(
            EntryId(1),
            Answer::Replace(ReplacePermit::Entry(EntryId(1))),
        )],
        rest: None,
    };
    assert_eq!(
        plan(Op::Copy, &mismatch, &dest(&["a"]), &replace),
        Err(Refusal::CannotReplace(EntryId(1)))
    );
    assert_eq!(plan(Op::Copy, &[], &d, &p), Ok(Plan { steps: vec![] }));
}

#[test]
fn f6_no_self_nesting_examples() {
    let s = [
        src(1, None, "a", Kind::Folder, Target::Absent),
        src(2, Some(1), "b", Kind::Folder, Target::Absent),
    ];
    for inside in [1, 2] {
        let d = Destination {
            taken: vec![],
            inside_source: Some(EntryId(inside)),
        };
        for op in [Op::Copy, Op::Move { same_device: true }] {
            assert_eq!(
                plan(op, &s, &d, &Policy::default()),
                Err(Refusal::IntoItself(EntryId(1)))
            );
        }
    }
    let d = Destination {
        taken: vec![],
        inside_source: Some(EntryId(7)),
    };
    assert_eq!(
        plan(Op::Copy, &s, &d, &Policy::default()),
        Err(Refusal::UnknownEntry(EntryId(7)))
    );
}

#[test]
fn offered_answers() {
    assert!(offered(Conflict::Differs).replace);
    assert!(!offered(Conflict::KindMismatch).replace);
    assert!(offered(Conflict::KindMismatch).skip && offered(Conflict::KindMismatch).keep_both);
}

// ---- generators -------------------------------------------------------------------------

const NAMES: [&str; 6] = ["a", "a (2)", "b.txt", "b (2).txt", "c", "d.e"];

#[derive(Clone, Debug)]
struct Raw {
    parent_pick: u8,
    name: usize,
    folder: bool,
    target: u8,
    taken: Vec<usize>,
}

fn arb_raw() -> impl Strategy<Value = Raw> {
    (
        any::<u8>(),
        0..NAMES.len(),
        any::<bool>(),
        0u8..6,
        proptest::collection::vec(0..NAMES.len(), 0..4),
    )
        .prop_map(|(parent_pick, name, folder, target, taken)| Raw {
            parent_pick,
            name,
            folder,
            target,
            taken,
        })
}

/// A well-formed source set: parents first, sibling names unique.
fn build(raws: &[Raw]) -> Vec<Source> {
    let mut out: Vec<Source> = Vec::new();
    for (i, r) in raws.iter().enumerate() {
        let folders: Vec<u32> = out
            .iter()
            .filter(|s| s.kind == Kind::Folder)
            .map(|s| s.id.0)
            .collect();
        let parent = if r.parent_pick % 3 == 0 || folders.is_empty() {
            None
        } else {
            folders
                .get(usize::from(r.parent_pick) % folders.len())
                .copied()
        };
        let mut name = NAMES[r.name].to_owned();
        while out
            .iter()
            .any(|s| s.parent == parent.map(EntryId) && s.name == n(&name))
        {
            name.push('x');
        }
        let kind = if r.folder { Kind::Folder } else { Kind::File };
        let target = match r.target {
            0 | 1 => Target::Absent,
            2 => Target::Itself,
            3 => exists(Kind::File, true),
            4 => exists(Kind::File, false),
            _ => exists(if r.folder { Kind::Folder } else { Kind::File }, false),
        };
        let mut s = src(u32::try_from(i).unwrap(), parent, &name, kind, target);
        s.taken = r.taken.iter().map(|t| n(NAMES[*t])).collect();
        out.push(s);
    }
    out
}

fn arb_policy(len: usize) -> impl Strategy<Value = Policy> {
    let answer = (0..len.max(1), 0u8..3).prop_map(|(i, k)| {
        let id = EntryId(u32::try_from(i).unwrap());
        (
            id,
            match k {
                0 => Answer::Skip,
                1 => Answer::KeepBoth,
                _ => Answer::Replace(ReplacePermit::Entry(id)),
            },
        )
    });
    (
        proptest::collection::vec(answer, 0..6),
        proptest::option::of(0u8..3),
    )
        .prop_map(move |(answers, rest)| Policy {
            answers: if len == 0 { vec![] } else { answers },
            rest: rest.map(|k| match k {
                0 => Rest::Skip,
                1 => Rest::KeepBoth,
                _ => Rest::Replace(ReplacePermit::Rest),
            }),
        })
}

fn arb_input() -> impl Strategy<Value = (Vec<Source>, Destination, Policy, Op)> {
    proptest::collection::vec(arb_raw(), 0..10).prop_flat_map(|raws| {
        let sources = build(&raws);
        let len = sources.len();
        (
            Just(sources),
            proptest::collection::vec(0..NAMES.len(), 0..5),
            arb_policy(len),
            0u8..3,
        )
            .prop_map(|(sources, taken, policy, op)| {
                let dest = Destination {
                    taken: taken.iter().map(|t| n(NAMES[*t])).collect(),
                    inside_source: None,
                };
                let op = match op {
                    0 => Op::Copy,
                    1 => Op::Move { same_device: true },
                    _ => Op::Move { same_device: false },
                };
                (sources, dest, policy, op)
            })
    })
}

fn is_ancestor_skipped(plan: &Plan, sources: &[Source], id: EntryId) -> bool {
    let mut cur = sources.iter().find(|s| s.id == id).and_then(|s| s.parent);
    while let Some(p) = cur {
        let step = plan.steps.iter().find(|s| s.entry == p);
        if !matches!(
            step.map(|s| &s.action),
            Some(Action::Merge | Action::CreateFolder { .. })
        ) {
            return true;
        }
        cur = sources.iter().find(|s| s.id == p).and_then(|s| s.parent);
    }
    false
}

/// A plan for well-formed input, or the case is discarded when the policy asked for a Replace
/// that cannot happen (a refusal, tested on its own).
fn planned(
    op: Op,
    sources: &[Source],
    dest: &Destination,
    policy: &Policy,
) -> Result<Plan, TestCaseError> {
    match plan(op, sources, dest, policy) {
        Ok(p) => Ok(p),
        Err(Refusal::CannotReplace(_)) => Err(TestCaseError::reject("impossible replace")),
        Err(other) => Err(TestCaseError::fail(alloc::format!("{other:?}"))),
    }
}

// ---- the claims -------------------------------------------------------------------------

fn garbage_source() -> impl Strategy<Value = Source> {
    (
        0u32..6,
        proptest::option::of(0u32..6),
        proptest::collection::vec(any::<u8>(), 0..4),
        any::<bool>(),
        any::<u64>(),
        0u8..5,
        any::<bool>(),
    )
        .prop_map(|(id, parent, name, folder, size, t, identical)| Source {
            id: EntryId(id),
            parent: parent.map(EntryId),
            name: Name(name),
            kind: if folder { Kind::Folder } else { Kind::File },
            size,
            target: match t {
                0 => Target::Absent,
                1 => Target::Itself,
                2 => exists(Kind::File, identical),
                _ => exists(Kind::Folder, identical),
            },
            taken: vec![],
        })
}

proptest! {
    /// F1: any input at all, well-formed or not, returns; and a plan has one step per entry in order.
    #[test]
    fn f1_plan_total(
        sources in proptest::collection::vec(garbage_source(), 0..8),
        inside in proptest::option::of(0u32..8),
        answers in proptest::collection::vec((0u32..8, 0u8..3, 0u32..8), 0..4),
        rest in proptest::option::of(0u8..3),
        op in 0u8..3,
    ) {
        let policy = Policy {
            answers: answers.iter().map(|(e, k, p)| (EntryId(*e), match k {
                0 => Answer::Skip, 1 => Answer::KeepBoth, _ => Answer::Replace(ReplacePermit::Entry(EntryId(*p))),
            })).collect(),
            rest: rest.map(|k| match k { 0 => Rest::Skip, 1 => Rest::KeepBoth, _ => Rest::Replace(ReplacePermit::Rest) }),
        };
        let dest = Destination { taken: vec![], inside_source: inside.map(EntryId) };
        let op = match op { 0 => Op::Copy, 1 => Op::Move { same_device: true }, _ => Op::Move { same_device: false } };
        if let Ok(p) = plan(op, &sources, &dest, &policy) {
            prop_assert_eq!(p.steps.len(), sources.len());
            for (step, s) in p.steps.iter().zip(&sources) {
                prop_assert_eq!(step.entry, s.id);
            }
        }
    }

    /// F1 again on well-formed input: always a plan, never a refusal.
    #[test]
    fn f1_well_formed_input_always_plans((sources, dest, policy, op) in arb_input()) {
        // The only refusal well-formed input can meet is a Replace chosen where none is possible.
        match plan(op, &sources, &dest, &policy) {
            Ok(_) | Err(Refusal::CannotReplace(_)) => {}
            Err(other) => prop_assert!(false, "{:?}", other),
        }
    }

    /// F2: a Replace carries the permit of an answer and sits on two differing files; every new
    /// name is absent from what already exists where it is written.
    #[test]
    fn f2_no_silent_overwrite((sources, dest, policy, op) in arb_input()) {
        let p = planned(op, &sources, &dest, &policy)?;
        for (step, s) in p.steps.iter().zip(&sources) {
            match &step.action {
                Action::Replace { permit, .. } => {
                    let own = policy.answers.iter().find(|(e, _)| *e == s.id).map(|(_, a)| *a);
                    let granted = match (permit, own, policy.rest) {
                        (ReplacePermit::Entry(e), Some(Answer::Replace(q)), _) => *e == s.id && q == *permit,
                        (ReplacePermit::Rest, None, Some(Rest::Replace(q))) => q == *permit,
                        _ => false,
                    };
                    prop_assert!(granted, "{:?} has no permit", s.id);
                    prop_assert_eq!(s.kind, Kind::File);
                    prop_assert_eq!(s.target, exists(Kind::File, false));
                }
                Action::Create { name, .. } | Action::CreateFolder { name, .. } => {
                    // Written under the destination or an existing (merged) folder: not onto a taken name,
                    // unless nothing was there to begin with (the original name of an absent entry).
                    let existing: Vec<&Name> = match s.parent {
                        None => dest.taken.iter().collect(),
                        Some(pid) => {
                            let merged = matches!(p.steps.iter().find(|x| x.entry == pid).map(|x| &x.action), Some(Action::Merge));
                            if merged { sources.iter().find(|x| x.id == pid).map(|x| x.taken.iter().collect()).unwrap_or_default() } else { vec![] }
                        }
                    };
                    let kept_own = *name == s.name;
                    let absent_here = s.target == Target::Absent
                        || s.parent.is_some_and(|pid| !matches!(p.steps.iter().find(|x| x.entry == pid).map(|x| &x.action), Some(Action::Merge)));
                    prop_assert!(!existing.contains(&name) || (kept_own && absent_here));
                }
                Action::Merge
                | Action::Skip(_)
                | Action::Ask(_)
                | Action::Held(_)
                | Action::Trash
                | Action::Unlink { .. }
                | Action::Within(_) => {}
            }
        }
    }

    /// F3: byte-identical files are skipped, whatever the answers, unless an ancestor decided first.
    #[test]
    fn f3_identical_is_skipped((sources, dest, policy, op) in arb_input()) {
        let p = planned(op, &sources, &dest, &policy)?;
        for (step, s) in p.steps.iter().zip(&sources) {
            let identical_file = s.kind == Kind::File && s.target == exists(Kind::File, true);
            if identical_file && !is_ancestor_skipped(&p, &sources, s.id) && !matches!(step.action, Action::Held(_) | Action::Skip(SkipReason::Under(_))) {
                // Under a fresh folder the entry is absent; that is the only way out.
                let under_fresh = s.parent.is_some_and(|pid| matches!(p.steps.iter().find(|x| x.entry == pid).map(|x| &x.action), Some(Action::CreateFolder { .. })));
                if !under_fresh {
                    prop_assert_eq!(&step.action, &Action::Skip(SkipReason::Identical));
                }
            }
        }
    }

    /// F4: names chosen by Keep both are fresh, distinct, and the same for the same inputs.
    #[test]
    fn f4_keep_both_is_fresh((sources, dest, policy, op) in arb_input()) {
        let p = planned(op, &sources, &dest, &policy)?;
        prop_assert_eq!(&p, &plan(op, &sources, &dest, &policy).unwrap());
        let mut outputs: Vec<(Option<EntryId>, Name)> = Vec::new();
        for (step, s) in p.steps.iter().zip(&sources) {
            let name = match &step.action {
                Action::Create { name, .. } | Action::CreateFolder { name, .. } => name,
                _ => continue,
            };
            if *name != s.name {
                // A fresh name: not an original sibling name, not existing at the destination.
                prop_assert!(!sources.iter().any(|o| o.parent == s.parent && o.name == *name));
                match s.parent {
                    None => prop_assert!(!dest.taken.contains(name)),
                    Some(pid) => {
                        let merged = matches!(p.steps.iter().find(|x| x.entry == pid).map(|x| &x.action), Some(Action::Merge));
                        if merged {
                            let parent = sources.iter().find(|x| x.id == pid).unwrap();
                            prop_assert!(!parent.taken.contains(name));
                        }
                    }
                }
            }
            prop_assert!(!outputs.contains(&(s.parent, name.clone())), "two outputs called {:?}", name);
            outputs.push((s.parent, name.clone()));
        }
    }

    /// F6: a destination inside a selected folder is refused; a destination outside never is.
    #[test]
    fn f6_no_self_nesting((sources, dest, policy, op) in arb_input(), pick in any::<usize>()) {
        let folders: Vec<&Source> = sources.iter().filter(|s| s.kind == Kind::Folder).collect();
        if let Some(f) = folders.get(pick % folders.len().max(1)) {
            let mut top = f.id;
            let mut cur = f.parent;
            while let Some(p) = cur {
                top = p;
                cur = sources.iter().find(|s| s.id == p).and_then(|s| s.parent);
            }
            let inside = Destination { inside_source: Some(f.id), ..dest.clone() };
            prop_assert_eq!(plan(op, &sources, &inside, &policy), Err(Refusal::IntoItself(top)));
        }
        let _ = planned(op, &sources, &dest, &policy)?;
    }
}

// ---- the stepping half ------------------------------------------------------------------

mod stepping {
    use super::*;

    /// An obedient driver: reports every command done. Returns the commands in order.
    fn run(mut job: Job, answers: &[(u32, Answer)]) -> (Job, Vec<Command>) {
        let mut log = Vec::new();
        let mut event = Event::Pump;
        for _ in 0..500 {
            let (next, command) = step(job, event);
            job = next;
            log.push(command.clone());
            event = match command {
                Command::Transfer { entry, .. }
                | Command::RemoveSource(entry)
                | Command::Trash(entry)
                | Command::Unlink(entry, _) => Event::Completed(entry),
                Command::Sync(entry) => Event::Synced(entry),
                Command::Ask(entry, _) => {
                    match answers.iter().find(|(e, _)| EntryId(*e) == entry) {
                        Some((_, a)) => Event::Answered(entry, *a),
                        None => Event::Pump,
                    }
                }
                Command::Idle => Event::Pump,
                Command::Finished => break,
            };
            let p = progress(&job);
            assert_eq!(
                p.done + p.waiting + p.skipped + p.failed + p.awaiting,
                p.total
            );
        }
        (job, log)
    }

    proptest! {
        /// #849: a copy counts an entry as done only after its `Synced`, whatever the order of
        /// entries, and a sync that fails leaves it failed, never done.
        #[test]
        fn a_copy_is_done_only_after_its_sync(count in 1u32..8, fail_sync in 0usize..10) {
            let mut job = Job::start(Op::Copy, files(count), dest(&[]), Policy::default()).unwrap();
            let mut event = Event::Pump;
            let mut synced: Vec<EntryId> = Vec::new();
            let mut syncs = 0usize;
            let mut failed = false;
            for _ in 0..200 {
                let (next, command) = step(job, event);
                job = next;
                let p = progress(&job);
                prop_assert_eq!(p.done + p.waiting + p.skipped + p.failed + p.awaiting, p.total);
                // Every entry counted done has been synced.
                prop_assert!(p.done <= synced.len(), "{} done, {} synced", p.done, synced.len());
                event = match command {
                    Command::Transfer { entry, .. } => Event::Completed(entry),
                    Command::Sync(entry) => {
                        syncs += 1;
                        if syncs - 1 == fail_sync {
                            failed = true;
                            Event::Failed(entry)
                        } else {
                            synced.push(entry);
                            Event::Synced(entry)
                        }
                    }
                    Command::Ask(..) | Command::Idle => Event::Pump,
                    Command::RemoveSource(_) | Command::Trash(_) | Command::Unlink(..) => {
                        prop_assert!(false, "a copy removed something");
                        Event::Pump
                    }
                    Command::Finished => break,
                };
            }
            let p = progress(&job);
            prop_assert_eq!(p.failed, usize::from(failed));
            prop_assert_eq!(p.done, synced.len());
        }
    }

    proptest! {
        /// #803: when the place is lost at any point, the failing entry fails, nothing that had
        /// not started is tried, no source is removed without its sync (F5) and the counts add
        /// up at every step (F10).
        #[test]
        fn a_lost_place_stops_the_rest_at_once(
            count in 1u32..8,
            moving in any::<bool>(),
            lose_at in 0usize..30,
        ) {
            let op = if moving { Op::Move { same_device: false } } else { Op::Copy };
            let mut job = Job::start(op, files(count), dest(&[]), Policy::default()).unwrap();
            let mut event = Event::Pump;
            let mut synced: Vec<EntryId> = Vec::new();
            let mut lost = false;
            let mut commands = 0usize;
            for _ in 0..200 {
                let (next, command) = step(job, event);
                job = next;
                let p = progress(&job);
                prop_assert_eq!(p.done + p.waiting + p.skipped + p.failed + p.awaiting, p.total);
                if lost {
                    prop_assert!(
                        matches!(command, Command::Finished),
                        "tried {:?} after the place was lost", command
                    );
                    break;
                }
                let hit = commands == lose_at;
                event = match command {
                    Command::Transfer { entry, .. } | Command::Trash(entry) | Command::Unlink(entry, _) => {
                        commands += 1;
                        lost = hit;
                        if hit { Event::Lost(entry) } else { Event::Completed(entry) }
                    }
                    Command::RemoveSource(entry) => {
                        prop_assert!(synced.contains(&entry), "{:?} removed without its sync", entry);
                        commands += 1;
                        lost = hit;
                        if hit { Event::Lost(entry) } else { Event::Completed(entry) }
                    }
                    Command::Sync(entry) => {
                        commands += 1;
                        if hit {
                            lost = true;
                            Event::Lost(entry)
                        } else {
                            synced.push(entry);
                            Event::Synced(entry)
                        }
                    }
                    Command::Ask(..) | Command::Idle => Event::Pump,
                    Command::Finished => break,
                };
            }
            if lost {
                let p = progress(&job);
                prop_assert_eq!(p.failed, 1);
                prop_assert_eq!(p.waiting + p.awaiting, 0);
            }
        }
    }

    fn files(count: u32) -> Vec<Source> {
        (1..=count)
            .map(|i| src(i, None, &alloc::format!("f{i}"), Kind::File, Target::Absent))
            .collect()
    }

    #[test]
    fn a_copy_runs_to_the_end() {
        let job = Job::start(Op::Copy, files(3), dest(&[]), Policy::default()).unwrap();
        let (job, log) = run(job, &[]);
        let p = progress(&job);
        assert_eq!((p.total, p.done), (3, 3));
        assert_eq!(p.bytes_done, 30);
        assert_eq!(log.last(), Some(&Command::Finished));
        // Every copy is made durable before it counts as done, and nothing is removed.
        assert_eq!(
            log.iter().filter(|c| matches!(c, Command::Sync(_))).count(),
            3
        );
        assert!(log.iter().all(|c| !matches!(c, Command::RemoveSource(_))));
    }

    #[test]
    fn a_cross_device_move_removes_the_source_only_after_the_sync() {
        let job = Job::start(
            Op::Move { same_device: false },
            files(2),
            dest(&[]),
            Policy::default(),
        )
        .unwrap();
        let (job, log) = run(job, &[]);
        let order: Vec<&str> = log
            .iter()
            .map(|c| match c {
                Command::Transfer { .. } => "copy",
                Command::Sync(_) => "sync",
                Command::RemoveSource(_) => "remove",
                Command::Finished => "end",
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(
            order,
            ["copy", "sync", "remove", "copy", "sync", "remove", "end"]
        );
        assert_eq!(job.placement(EntryId(1)), Some((false, true)));
    }

    #[test]
    fn a_failed_copy_leaves_the_source() {
        let job = Job::start(
            Op::Move { same_device: false },
            files(1),
            dest(&[]),
            Policy::default(),
        )
        .unwrap();
        let (job, c) = step(job, Event::Pump);
        assert!(matches!(c, Command::Transfer { .. }));
        let (job, c) = step(job, Event::Failed(EntryId(1)));
        assert_eq!(c, Command::Finished);
        assert_eq!(job.placement(EntryId(1)), Some((true, false)));
        assert_eq!(progress(&job).failed, 1);
    }

    #[test]
    fn a_conflict_holds_only_its_own_entry() {
        let s = [
            src(1, None, "a", Kind::File, exists(Kind::File, false)),
            src(2, None, "b", Kind::File, Target::Absent),
            src(3, None, "c", Kind::File, Target::Absent),
        ];
        let job = Job::start(Op::Copy, s.to_vec(), dest(&["a"]), Policy::default()).unwrap();
        let (job, c) = step(job, Event::Pump);
        assert_eq!(c, Command::Ask(EntryId(1), Conflict::Differs));
        let p = progress(&job);
        assert_eq!((p.awaiting, p.waiting), (1, 2));
        // The rest goes on while the dialog is open.
        let (job, c) = step(job, Event::Pump);
        assert!(matches!(
            c,
            Command::Transfer {
                entry: EntryId(2),
                ..
            }
        ));
        let (job, c) = step(job, Event::Completed(EntryId(2)));
        assert_eq!(c, Command::Sync(EntryId(2)));
        let (job, c) = step(job, Event::Synced(EntryId(2)));
        assert!(matches!(
            c,
            Command::Transfer {
                entry: EntryId(3),
                ..
            }
        ));
        let (job, c) = step(job, Event::Completed(EntryId(3)));
        assert_eq!(c, Command::Sync(EntryId(3)));
        let (job, c) = step(job, Event::Synced(EntryId(3)));
        assert_eq!(c, Command::Idle);
        let p = progress(&job);
        assert_eq!((p.done, p.awaiting), (2, 1));
        // The answer re-plans that entry.
        let (job, c) = step(job, Event::Answered(EntryId(1), Answer::KeepBoth));
        match c {
            Command::Transfer {
                entry,
                action: Action::Create { name, .. },
            } => {
                assert_eq!((entry, name), (EntryId(1), n("a (2)")));
            }
            other => panic!("{other:?}"),
        }
        let (job, c) = step(job, Event::Completed(EntryId(1)));
        assert_eq!(c, Command::Sync(EntryId(1)));
        assert_eq!(progress(&job).done, 2);
        let (job, c) = step(job, Event::Synced(EntryId(1)));
        assert_eq!(c, Command::Finished);
        assert_eq!(progress(&job).done, 3);
    }

    #[test]
    fn do_the_same_for_the_rest_covers_later_conflicts() {
        let s = [
            src(1, None, "a", Kind::File, exists(Kind::File, false)),
            src(2, None, "b", Kind::File, exists(Kind::File, false)),
            src(3, None, "c", Kind::File, exists(Kind::File, false)),
        ];
        let job = Job::start(
            Op::Copy,
            s.to_vec(),
            dest(&["a", "b", "c"]),
            Policy::default(),
        )
        .unwrap();
        let (job, c) = step(job, Event::Pump);
        assert_eq!(c, Command::Ask(EntryId(1), Conflict::Differs));
        let (job, _) = step(job, Event::Answered(EntryId(1), Answer::Skip));
        let (job, _) = step(job, Event::AnsweredRest(Rest::Skip));
        let p = progress(&job);
        assert_eq!((p.skipped, p.awaiting), (3, 0));
        // A permit for one entry is not a permit for the rest.
        let job2 = Job::start(
            Op::Copy,
            s.to_vec(),
            dest(&["a", "b", "c"]),
            Policy::default(),
        )
        .unwrap();
        let (job2, _) = step(job2, Event::Pump);
        let (job2, c) = step(
            job2,
            Event::AnsweredRest(Rest::Replace(ReplacePermit::Entry(EntryId(1)))),
        );
        assert_eq!(c, Command::Idle);
        assert_eq!(progress(&job2).awaiting, 1);
        let _ = job;
    }

    #[test]
    fn an_answer_without_a_question_is_ignored() {
        let job = Job::start(Op::Copy, files(1), dest(&[]), Policy::default()).unwrap();
        let (job, c) = step(job, Event::Answered(EntryId(1), Answer::Skip));
        assert_eq!(c, Command::Idle);
        assert_eq!(progress(&job).waiting, 1);
        let (_, c) = step(job, Event::Completed(EntryId(9)));
        assert_eq!(c, Command::Idle);
    }

    #[test]
    fn a_moved_folder_goes_last_and_stays_if_something_was_skipped() {
        let mut s = vec![
            src(1, None, "d", Kind::Folder, exists(Kind::Folder, false)),
            src(2, Some(1), "x", Kind::File, Target::Absent),
            src(3, Some(1), "y", Kind::File, exists(Kind::File, true)),
        ];
        s[0].size = 0;
        let job = Job::start(
            Op::Move { same_device: true },
            s,
            dest(&[]),
            Policy::default(),
        )
        .unwrap();
        let (job, log) = run(job, &[]);
        // y was identical and skipped, so its folder still holds it: no RemoveSource for d.
        assert!(
            !log.iter()
                .any(|c| matches!(c, Command::RemoveSource(EntryId(1))))
        );
        let p = progress(&job);
        assert_eq!((p.done, p.skipped), (2, 1));
        assert_eq!(job.placement(EntryId(1)), Some((true, true)));

        let s2 = vec![
            src(1, None, "d", Kind::Folder, Target::Absent),
            src(2, Some(1), "x", Kind::File, Target::Absent),
        ];
        let job = Job::start(
            Op::Move { same_device: false },
            s2,
            dest(&[]),
            Policy::default(),
        )
        .unwrap();
        let (_, log) = run(job, &[]);
        let last_remove = log
            .iter()
            .rposition(|c| matches!(c, Command::RemoveSource(_)));
        assert_eq!(
            last_remove.and_then(|i| log.get(i)),
            Some(&Command::RemoveSource(EntryId(1)))
        );
    }

    #[test]
    fn trash_never_unlinks_and_delete_goes_children_first_with_its_permit() {
        let s = vec![
            src(1, None, "d", Kind::Folder, Target::Absent),
            src(2, Some(1), "x", Kind::File, Target::Absent),
        ];
        let job = Job::start(
            Op::Trash { available: true },
            s.clone(),
            dest(&[]),
            Policy::default(),
        )
        .unwrap();
        let (job, log) = run(job, &[]);
        assert_eq!(log[0], Command::Trash(EntryId(1)));
        assert!(log.iter().all(|c| !matches!(c, Command::Unlink(..))));
        assert_eq!(progress(&job).done, 2);
        assert_eq!(
            Job::start(
                Op::Trash { available: false },
                s.clone(),
                dest(&[]),
                Policy::default()
            )
            .err(),
            Some(Refusal::NoTrash)
        );
        let permit = DeletePermit::confirmed();
        let job = Job::start(Op::Delete(permit), s, dest(&[]), Policy::default()).unwrap();
        let (_, log) = run(job, &[]);
        assert_eq!(log[0], Command::Unlink(EntryId(2), permit));
        assert_eq!(log[1], Command::Unlink(EntryId(1), permit));
    }

    // ---- properties --------------------------------------------------------------------

    #[derive(Clone, Debug)]
    enum Act {
        Pump,
        Respond,
        Fail,
        Answer(u32, u8),
        Garbage(u32, u8),
    }

    fn arb_act() -> impl Strategy<Value = Act> {
        prop_oneof![
            3 => Just(Act::Pump),
            6 => Just(Act::Respond),
            1 => Just(Act::Fail),
            2 => (0u32..10, 0u8..3).prop_map(|(e, k)| Act::Answer(e, k)),
            1 => (0u32..12, 0u8..4).prop_map(|(e, k)| Act::Garbage(e, k)),
        ]
    }

    fn answer_of(k: u8, entry: EntryId) -> Answer {
        match k {
            0 => Answer::Skip,
            1 => Answer::KeepBoth,
            _ => Answer::Replace(ReplacePermit::Entry(entry)),
        }
    }

    /// Runs a random driver against a job and checks the claims after every step.
    fn drive(
        op: Op,
        sources: Vec<Source>,
        dest: Destination,
        policy: Policy,
        acts: Vec<Act>,
    ) -> Result<(), TestCaseError> {
        let folders: Vec<EntryId> = sources
            .iter()
            .filter(|s| s.kind == Kind::Folder)
            .map(|s| s.id)
            .collect();
        let Ok(mut job) = Job::start(op, sources, dest, policy) else {
            return Ok(());
        };
        let mut synced: Vec<EntryId> = Vec::new();
        let mut sync_asked: Vec<EntryId> = Vec::new();
        let mut last: Option<Command> = None;
        let mut unlinked = false;
        for act in acts {
            let event = match act {
                Act::Pump => Event::Pump,
                Act::Respond => match &last {
                    Some(
                        Command::Transfer { entry, .. }
                        | Command::RemoveSource(entry)
                        | Command::Trash(entry)
                        | Command::Unlink(entry, _),
                    ) => Event::Completed(*entry),
                    Some(Command::Sync(entry)) => Event::Synced(*entry),
                    Some(Command::Ask(..) | Command::Idle | Command::Finished) | None => {
                        Event::Pump
                    }
                },
                Act::Fail => match &last {
                    Some(
                        Command::Transfer { entry, .. }
                        | Command::Sync(entry)
                        | Command::RemoveSource(entry)
                        | Command::Trash(entry)
                        | Command::Unlink(entry, _),
                    ) => Event::Failed(*entry),
                    Some(Command::Ask(..) | Command::Idle | Command::Finished) | None => {
                        Event::Pump
                    }
                },
                Act::Answer(e, k) => Event::Answered(EntryId(e), answer_of(k, EntryId(e))),
                Act::Garbage(e, k) => match k {
                    0 => Event::Completed(EntryId(e)),
                    1 => Event::Synced(EntryId(e)),
                    2 => Event::Failed(EntryId(e)),
                    _ => Event::Answered(EntryId(e), Answer::Replace(ReplacePermit::Rest)),
                },
            };
            if let Event::Synced(e) = event {
                // Only a Synced for an entry that was asked to sync can count.
                if sync_asked.contains(&e) {
                    synced.push(e);
                }
            }
            let (next, command) = step(job, event);
            job = next;
            // F10: the five counts partition the entries.
            let p = progress(&job);
            prop_assert_eq!(
                p.done + p.waiting + p.skipped + p.failed + p.awaiting,
                p.total
            );
            // F5: every entry is somewhere.
            if matches!(job.op(), Op::Move { .. }) {
                for e in job.entries() {
                    let (s, d) = job.placement(e).unwrap();
                    prop_assert!(s || d, "{e:?} is nowhere");
                }
            }
            // F5: a source goes only after the sync of its copy.
            if let Command::RemoveSource(e) = &command {
                let (_, at_dest) = job.placement(*e).unwrap();
                prop_assert!(at_dest);
                if matches!(job.op(), Op::Move { same_device: false }) {
                    // a file needs its Synced; a folder needs nothing below it left to move
                    let is_folder = folders.contains(e);
                    prop_assert!(
                        is_folder || synced.contains(e),
                        "{e:?} removed before Synced"
                    );
                }
            }
            // F7: unlink only for a permanent delete.
            if let Command::Unlink(..) = &command {
                unlinked = true;
                prop_assert!(matches!(job.op(), Op::Delete(_)));
            }
            if matches!(job.op(), Op::Trash { .. }) {
                prop_assert!(!unlinked);
            }
            if let Command::Sync(e) = &command {
                sync_asked.push(*e);
            }
            last = Some(command);
        }
        Ok(())
    }

    fn arb_op() -> impl Strategy<Value = Op> {
        prop_oneof![
            Just(Op::Copy),
            Just(Op::Move { same_device: true }),
            Just(Op::Move { same_device: false }),
            Just(Op::Trash { available: true }),
            Just(Op::Delete(DeletePermit::confirmed())),
        ]
    }

    proptest! {
        /// F5: in a move, each entry is in at least one place at every step, and a source is
        /// removed only after `Synced` for its copy, whatever the driver reports (including
        /// failures at any point and events that make no sense).
        #[test]
        fn f5_move_conserves((sources, dest, policy, _) in arb_input(), same in any::<bool>(), acts in proptest::collection::vec(arb_act(), 0..80)) {
            drive(Op::Move { same_device: same }, sources, dest, policy, acts)?;
        }

        /// F7: Trash never emits Unlink; Delete emits it with the permit; no Trash means no plan.
        #[test]
        fn f7_trash_is_not_delete((sources, dest, policy, _) in arb_input(), acts in proptest::collection::vec(arb_act(), 0..60)) {
            drive(Op::Trash { available: true }, sources.clone(), dest.clone(), policy.clone(), acts.clone())?;
            drive(Op::Delete(DeletePermit::confirmed()), sources.clone(), dest.clone(), policy.clone(), acts)?;
            prop_assert_eq!(
                Job::start(Op::Trash { available: false }, sources, dest, policy).err(),
                Some(Refusal::NoTrash)
            );
        }

        /// F10: done, waiting, skipped, failed and awaiting sum to the total at every step; an
        /// unanswered conflict holds its own entry.
        #[test]
        fn f10_progress_conserved((sources, dest, policy, _) in arb_input(), op in arb_op(), acts in proptest::collection::vec(arb_act(), 0..80)) {
            drive(op, sources, dest, policy, acts)?;
        }

        /// F10, the second half: with an obedient driver and no answers, every entry that is not
        /// itself in conflict, and not inside a conflict, ends done or skipped.
        #[test]
        fn f10_a_conflict_holds_only_its_own_entry((sources, dest, _policy, op) in arb_input()) {
            let Ok(planned) = plan(op, &sources, &dest, &Policy::default()) else { return Ok(()) };
            let asks = planned.steps.iter().filter(|s| matches!(s.action, Action::Ask(_))).count();
            let held = planned.steps.iter().filter(|s| matches!(s.action, Action::Held(_))).count();
            let job = Job::start(op, sources, dest, Policy::default()).unwrap();
            let (job, _) = run(job, &[]);
            let p = progress(&job);
            prop_assert_eq!(p.awaiting, asks);
            prop_assert_eq!(p.failed, 0);
            // What stays waiting is only what lies inside a conflict, or the folder that
            // waits for it, plus that held work; nothing else is stuck.
            prop_assert!(p.waiting >= held);
            prop_assert_eq!(p.done + p.skipped + p.waiting + p.awaiting, p.total);
        }
    }
}
