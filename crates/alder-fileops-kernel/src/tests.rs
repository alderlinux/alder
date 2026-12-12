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
                Action::Merge | Action::Skip(_) | Action::Ask(_) | Action::Held(_) => {}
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
