//! The undo journal through the ports on `MemFs`.

use crate::job::*;
use crate::journal::*;
use crate::*;
use alder_fileops_kernel as kernel;
use proptest::prelude::*;

fn p(text: &str) -> Path {
    Path::parse(text).unwrap()
}

/// Every entry under `dir`: path, kind, identity, size and time. Equal snapshots mean equal
/// names, places and identities.
fn snapshot(fs: &MemFs, dir: &Path, out: &mut Vec<(String, EntryKind, Stamp)>) {
    for e in fs.list(dir).unwrap() {
        let path = dir.join(&e.name);
        out.push((path.to_string(), e.kind, e.stamp));
        if e.kind == EntryKind::Folder {
            snapshot(fs, &path, out);
        }
    }
}

fn world(fs: &MemFs) -> Vec<(String, EntryKind, Stamp)> {
    let mut out = Vec::new();
    snapshot(fs, &p("/"), &mut out);
    out
}

fn trash_count(fs: &MemFs) -> usize {
    fs.count().unwrap()
}

fn fixture(files: &[&str]) -> MemFs {
    let mut b = MemFs::build().folder("/w/d");
    for (i, f) in files.iter().enumerate() {
        b = b.file(
            &format!("/w/{f}"),
            FileSpec::text(&format!("body {i}")).modified(Mtime::new(10 + i as u64)),
        );
    }
    b.finish().unwrap()
}

fn job(fs: &mut MemFs, op: JobOp, sources: &[&str], dest: &str) -> Run {
    let req = Request {
        op,
        sources: sources.iter().map(|s| p(s)).collect(),
        destination: p(dest),
    };
    let prepared = prepare(fs, &req).unwrap();
    let m = JobMachine::start(prepared, kernel::Policy::default()).unwrap();
    crate::job::run(m, fs, |_| None)
}

#[test]
fn trash_toast_and_undo() {
    let mut fs = fixture(&["a", "b", "c"]);
    let before = world(&fs);
    let ran = job(&mut fs, JobOp::Trash, &["/w/a", "/w/b", "/w/c"], "/");
    let mut journal = Journal::new();
    journal.record_job(&ran.done);
    let toast = journal.toast().unwrap().unwrap();
    assert_eq!(toast.text.as_str(), "Moved 3 items to Trash");
    assert_eq!(toast.undo.as_ref().unwrap().id.as_str(), ACTION_UNDO);
    assert_eq!(trash_count(&fs), 3);
    assert_eq!(journal.undo(&mut fs), Ok(3));
    assert_eq!(world(&fs), before);
    assert_eq!(trash_count(&fs), 0);
    assert!(journal.is_empty());
    assert_eq!(journal.undo(&mut fs), Err(UndoError::Empty));
    assert!(journal.toast().unwrap().is_none());
}

#[test]
fn one_item_reads_in_the_singular() {
    let mut fs = fixture(&["a"]);
    let ran = job(&mut fs, JobOp::Trash, &["/w/a"], "/");
    let mut journal = Journal::new();
    journal.record_job(&ran.done);
    assert_eq!(
        journal.toast().unwrap().unwrap().text.as_str(),
        "Moved 1 item to Trash"
    );
}

#[test]
fn rename_and_undo() {
    let mut fs = fixture(&["a"]);
    let before = world(&fs);
    let mut journal = Journal::new();
    journal.rename(&mut fs, &p("/w/a"), &p("/w/z")).unwrap();
    assert_eq!(
        journal.toast().unwrap().unwrap().text.as_str(),
        "Renamed a to z"
    );
    assert_eq!(journal.undo(&mut fs), Ok(1));
    assert_eq!(world(&fs), before);
}

#[test]
fn a_refused_rename_records_nothing() {
    let mut fs = fixture(&["a", "b"]);
    let mut journal = Journal::new();
    assert!(journal.rename(&mut fs, &p("/w/a"), &p("/w/b")).is_err());
    assert!(journal.is_empty());
}

#[test]
fn same_device_move_and_undo() {
    let mut fs = fixture(&["a", "b"]);
    let before = world(&fs);
    let ran = job(&mut fs, JobOp::Move, &["/w/a", "/w/b"], "/w/d");
    let mut journal = Journal::new();
    journal.record_job(&ran.done);
    assert_eq!(
        journal.toast().unwrap().unwrap().text.as_str(),
        "Moved 2 items"
    );
    assert_eq!(journal.undo(&mut fs), Ok(2));
    assert_eq!(world(&fs), before);
}

#[test]
fn copy_and_delete_are_not_recorded() {
    let mut fs = fixture(&["a", "b"]);
    let mut journal = Journal::new();
    let ran = job(&mut fs, JobOp::Copy, &["/w/a"], "/w/d");
    journal.record_job(&ran.done);
    let ran = job(
        &mut fs,
        JobOp::Delete(kernel::DeletePermit::confirmed()),
        &["/w/b"],
        "/",
    );
    journal.record_job(&ran.done);
    assert!(journal.is_empty());
}

#[test]
fn an_edited_file_is_not_moved_back() {
    let mut fs = fixture(&["a"]);
    let mut journal = Journal::new();
    journal.rename(&mut fs, &p("/w/a"), &p("/w/z")).unwrap();
    fs.set_clock(Mtime::new(500));
    fs.write(&p("/w/z"), b"edited", WriteMode::Overwrite)
        .unwrap();
    let before = world(&fs);
    assert_eq!(journal.undo(&mut fs), Err(UndoError::Changed(p("/w/z"))));
    assert_eq!(world(&fs), before);
    assert!(!journal.is_empty());
}

#[test]
fn a_taken_place_a_gone_folder_and_an_emptied_trash_refuse() {
    // The old name is taken again.
    let mut fs = fixture(&["a"]);
    let mut journal = Journal::new();
    journal.rename(&mut fs, &p("/w/a"), &p("/w/z")).unwrap();
    fs.write(&p("/w/a"), b"new", WriteMode::CreateNew).unwrap();
    assert_eq!(journal.undo(&mut fs), Err(UndoError::Occupied(p("/w/a"))));

    // The folder the file came from is gone.
    let mut fs = fixture(&["a"]);
    fs.create_folder(&p("/w/d/e")).unwrap();
    fs.write(&p("/w/d/e/f"), b"x", WriteMode::CreateNew)
        .unwrap();
    let mut journal = Journal::new();
    journal
        .rename(&mut fs, &p("/w/d/e/f"), &p("/w/d/g"))
        .unwrap();
    fs.remove(&p("/w/d/e")).unwrap();
    assert_eq!(
        journal.undo(&mut fs),
        Err(UndoError::ParentGone(p("/w/d/e/f")))
    );

    // The item left the Trash by another way.
    let mut fs = fixture(&["a"]);
    let ran = job(&mut fs, JobOp::Trash, &["/w/a"], "/");
    let mut journal = Journal::new();
    journal.record_job(&ran.done);
    let item = fs.items().unwrap().first().unwrap().id;
    fs.restore(item).unwrap();
    assert_eq!(journal.undo(&mut fs), Err(UndoError::GoneFromTrash(item)));
}

#[test]
fn the_journal_keeps_a_bounded_history() {
    let mut fs = fixture(&["a"]);
    let mut journal = Journal::new();
    let mut at = "a".to_string();
    for i in 0..(KEPT + 5) {
        let next = format!("n{i}");
        journal
            .rename(&mut fs, &p(&format!("/w/{at}")), &p(&format!("/w/{next}")))
            .unwrap();
        at = next;
    }
    let mut undone = 0;
    while journal.undo(&mut fs).is_ok() {
        undone += 1;
    }
    assert_eq!(undone, KEPT);
}

proptest! {
    /// F8: after a Trash, a rename or a same-device move, the recorded undo restores names,
    /// places, identities and times exactly, and the Trash is as it was.
    #[test]
    fn f8_undo_is_inverse(
        names in proptest::collection::btree_set("[a-c]", 1..4),
        pick in proptest::collection::vec(any::<bool>(), 5),
        which in 0u8..3,
    ) {
        let names: Vec<String> = names.into_iter().collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut fs = fixture(&refs);
        let before = world(&fs);
        let chosen: Vec<String> = names
            .iter()
            .zip(pick.iter().cycle())
            .filter(|(_, keep)| **keep)
            .map(|(n, _)| format!("/w/{n}"))
            .collect();
        let chosen = if chosen.is_empty() { vec![format!("/w/{}", names[0])] } else { chosen };
        let chosen_refs: Vec<&str> = chosen.iter().map(String::as_str).collect();
        let mut journal = Journal::new();
        match which {
            0 => {
                let ran = job(&mut fs, JobOp::Trash, &chosen_refs, "/");
                journal.record_job(&ran.done);
            }
            1 => {
                let ran = job(&mut fs, JobOp::Move, &chosen_refs, "/w/d");
                journal.record_job(&ran.done);
            }
            _ => {
                journal.rename(&mut fs, &p(chosen_refs[0]), &p("/w/renamed")).unwrap();
            }
        }
        prop_assert!(world(&fs) != before);
        prop_assert!(journal.undo(&mut fs).is_ok());
        prop_assert_eq!(world(&fs), before);
        prop_assert_eq!(trash_count(&fs), 0);
    }

    /// F8, the other half: whatever changed under the undo, it either does exactly the inverse
    /// or refuses and leaves the world as it found it. It never half-applies.
    #[test]
    fn f8_a_refused_undo_changes_nothing(
        names in proptest::collection::btree_set("[a-c]", 2..4),
        tamper in 0u8..4,
    ) {
        let names: Vec<String> = names.into_iter().collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut fs = fixture(&refs);
        let all: Vec<String> = names.iter().map(|n| format!("/w/{n}")).collect();
        let all_refs: Vec<&str> = all.iter().map(String::as_str).collect();
        let mut journal = Journal::new();
        let ran = job(&mut fs, JobOp::Move, &all_refs, "/w/d");
        journal.record_job(&ran.done);
        // Tamper with the last moved entry only, so earlier steps would otherwise succeed.
        let last = format!("/w/d/{}", names[names.len() - 1]);
        let first = format!("/w/{}", names[0]);
        match tamper {
            0 => { fs.set_clock(Mtime::new(900)); fs.write(&p(&last), b"changed", WriteMode::Overwrite).unwrap(); }
            1 => { fs.remove(&p(&last)).unwrap(); }
            2 => { fs.write(&p(&first), b"squatter", WriteMode::CreateNew).unwrap(); }
            _ => {}
        }
        let before = world(&fs);
        let result = journal.undo(&mut fs);
        if tamper == 3 {
            prop_assert!(result.is_ok());
        } else {
            prop_assert!(result.is_err());
            prop_assert_eq!(world(&fs), before);
        }
    }
}

fn pairs(list: &[(&str, &str)]) -> Vec<(Path, Path)> {
    list.iter()
        .map(|(a, b)| (p(&format!("/w/{a}")), p(&format!("/w/{b}"))))
        .collect()
}

/// The identity of what is at each name of `/w`.
fn ids(fs: &MemFs) -> Vec<(String, EntryId)> {
    fs.list(&p("/w"))
        .unwrap()
        .into_iter()
        .map(|e| (e.name.to_string(), e.stamp.id))
        .collect()
}

fn id_at(fs: &MemFs, name: &str) -> EntryId {
    fs.stat(&p(&format!("/w/{name}"))).unwrap().stamp.id
}

#[test]
fn rename_many_shift_is_one_undo() {
    let mut fs = fixture(&["a", "b", "c"]);
    let before = world(&fs);
    let (a, b, c) = (id_at(&fs, "a"), id_at(&fs, "b"), id_at(&fs, "c"));
    let mut journal = Journal::new();
    let done = rename_many(
        &mut fs,
        &mut journal,
        &pairs(&[("a", "b"), ("b", "c"), ("c", "x")]),
    );
    assert_eq!(done, Ok(3));
    assert_eq!(
        (id_at(&fs, "b"), id_at(&fs, "c"), id_at(&fs, "x")),
        (a, b, c)
    );
    assert_eq!(
        journal.toast().unwrap().unwrap().text.as_str(),
        "Renamed 3 items"
    );
    assert_eq!(journal.undo(&mut fs), Ok(3));
    assert_eq!(world(&fs), before);
    assert!(journal.is_empty());
}

#[test]
fn rename_many_swap_and_cycle_leave_no_temporary_name() {
    for list in [
        vec![("a", "b"), ("b", "a")],
        vec![("a", "b"), ("b", "c"), ("c", "a")],
    ] {
        let mut fs = fixture(&["a", "b", "c"]);
        let before = world(&fs);
        let names_before: Vec<String> = ids(&fs).into_iter().map(|(n, _)| n).collect();
        let was: Vec<EntryId> = list.iter().map(|(from, _)| id_at(&fs, from)).collect();
        let mut journal = Journal::new();
        assert_eq!(journal.rename_many(&mut fs, &pairs(&list)), Ok(list.len()));
        for ((_, to), id) in list.iter().zip(&was) {
            assert_eq!(id_at(&fs, to), *id);
        }
        let names_after: Vec<String> = ids(&fs).into_iter().map(|(n, _)| n).collect();
        assert_eq!(names_after, names_before, "no temporary name is left");
        assert_eq!(journal.undo(&mut fs), Ok(list.len()));
        assert_eq!(world(&fs), before);
    }
}

#[test]
fn rename_many_refuses_before_any_effect() {
    let mut fs = fixture(&["a", "b", "x"]);
    let before = world(&fs);
    let mut journal = Journal::new();
    // x exists and is not being renamed.
    let e = journal
        .rename_many(&mut fs, &pairs(&[("a", "n"), ("b", "x")]))
        .unwrap_err();
    assert_eq!((e.to.to_string().as_str(), e.done), ("/w/x", 0));
    // a name used twice
    assert!(
        journal
            .rename_many(&mut fs, &pairs(&[("a", "n"), ("b", "n")]))
            .is_err()
    );
    // a source that is not there
    assert!(
        journal
            .rename_many(&mut fs, &pairs(&[("zz", "n")]))
            .is_err()
    );
    assert_eq!(world(&fs), before);
    assert!(journal.is_empty());
}

#[test]
fn rename_many_undo_refuses_when_an_entry_changed() {
    let mut fs = fixture(&["a", "b"]);
    let mut journal = Journal::new();
    journal
        .rename_many(&mut fs, &pairs(&[("a", "b"), ("b", "c")]))
        .unwrap();
    fs.set_clock(Mtime::new(900));
    fs.write(&p("/w/c"), b"edited", WriteMode::Overwrite)
        .unwrap();
    let before = world(&fs);
    assert_eq!(journal.undo(&mut fs), Err(UndoError::Changed(p("/w/c"))));
    assert_eq!(world(&fs), before);
    assert!(!journal.is_empty());
}

#[test]
fn f8_rename_many_cut_after_every_effect_is_undoable() {
    for cut in 0..8 {
        for list in [
            vec![("a", "b"), ("b", "a")],
            vec![("a", "b"), ("b", "c"), ("c", "a")],
            vec![("a", "b"), ("b", "c"), ("c", "x")],
        ] {
            let mut fs = fixture(&["a", "b", "c"]);
            let before = world(&fs);
            let mut journal = Journal::new();
            fs.cut_after(cut);
            let result = journal.rename_many(&mut fs, &pairs(&list));
            fs.clear_fault();
            if result.is_ok() {
                assert!(journal.undo(&mut fs).is_ok());
                assert_eq!(world(&fs), before);
                continue;
            }
            // Cut: the journal knows every name that was left, so Undo restores the world;
            // if it recorded nothing, nothing happened.
            if journal.is_empty() {
                assert_eq!(world(&fs), before, "cut {cut} {list:?}");
            } else {
                assert!(journal.undo(&mut fs).is_ok(), "cut {cut} {list:?}");
                assert_eq!(world(&fs), before, "cut {cut} {list:?}");
            }
        }
    }
}

proptest! {
    /// F8 for a batch: any permutation of names, done as one action, puts each entry under
    /// the name it was given and leaves no other name; one Undo restores everything.
    #[test]
    fn f8_rename_many_is_inverse(
        order in Just(vec!["a", "b", "c", "e"]).prop_shuffle(),
        take in 2usize..5,
    ) {
        let names = ["a", "b", "c", "e"];
        let mut fs = fixture(&names);
        let before = world(&fs);
        let names_before: Vec<String> = ids(&fs).into_iter().map(|(n, _)| n).collect();
        let list: Vec<(&str, &str)> = names.iter().copied().zip(order.iter().copied()).take(take).collect();
        // Only a permutation of the chosen names is a valid batch.
        let mut chosen: Vec<&str> = list.iter().map(|(a, _)| *a).collect();
        let mut targets: Vec<&str> = list.iter().map(|(_, b)| *b).collect();
        chosen.sort_unstable();
        targets.sort_unstable();
        let was: Vec<EntryId> = list.iter().map(|(from, _)| id_at(&fs, from)).collect();
        let mut journal = Journal::new();
        let result = rename_many(&mut fs, &mut journal, &pairs(&list));
        match result {
            Ok(_) => {
                for ((_, to), id) in list.iter().zip(&was) {
                    prop_assert_eq!(id_at(&fs, to), *id);
                }
                let after: Vec<String> = ids(&fs).into_iter().map(|(n, _)| n).collect();
                if chosen == targets {
                    prop_assert_eq!(after, names_before);
                }
                if list.iter().all(|(a, b)| a == b) {
                    prop_assert!(journal.is_empty());
                } else {
                    prop_assert!(journal.undo(&mut fs).is_ok());
                }
            }
            Err(_) => prop_assert!(journal.is_empty()),
        }
        prop_assert_eq!(world(&fs), before);
    }

    /// F8 for Restore from Trash (#1221): restoring items and recording them makes Undo move
    /// every item back to the Trash, restoring the pre-restore filesystem and Trash count.
    #[test]
    fn f8_restore_undo_is_inverse(
        names in proptest::collection::btree_set("[a-c]", 1..4),
        pick in proptest::collection::vec(any::<bool>(), 5),
    ) {
        let names: Vec<String> = names.into_iter().collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut fs = fixture(&refs);
        let original = world(&fs);
        let chosen: Vec<String> = names
            .iter()
            .zip(pick.iter().cycle())
            .filter(|(_, keep)| **keep)
            .map(|(n, _)| format!("/w/{n}"))
            .collect();
        let chosen = if chosen.is_empty() {
            vec![format!("/w/{}", names[0])]
        } else {
            chosen
        };
        let mut trashed_ids = Vec::new();
        for path in &chosen {
            trashed_ids.push(fs.trash(&p(path)).unwrap().id);
        }
        let before_restore = world(&fs);
        let trash_before = trash_count(&fs);

        let mut restored = Vec::new();
        for id in trashed_ids {
            let path = fs.restore(id).unwrap();
            let stamp = fs.stat(&path).unwrap().stamp;
            restored.push((path, stamp));
        }
        let mut journal = Journal::new();
        journal.record_restore(&restored);
        prop_assert_eq!(world(&fs), original);
        prop_assert_eq!(trash_count(&fs), 0);

        prop_assert_eq!(journal.undo(&mut fs), Ok(restored.len()));
        prop_assert_eq!(world(&fs), before_restore);
        prop_assert_eq!(trash_count(&fs), trash_before);
        prop_assert!(journal.is_empty());
    }

    /// F8 refusal half for Restore from Trash (#1221): if any restored entry was modified,
    /// removed, or replaced before Undo, Undo refuses and changes nothing.
    #[test]
    fn f8_restore_refused_undo_changes_nothing(
        names in proptest::collection::btree_set("[a-c]", 2..4),
        tamper in 0u8..4,
    ) {
        let names: Vec<String> = names.into_iter().collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut fs = fixture(&refs);
        let mut trashed_ids = Vec::new();
        for name in &names {
            trashed_ids.push(fs.trash(&p(&format!("/w/{name}"))).unwrap().id);
        }
        let mut restored = Vec::new();
        for id in trashed_ids {
            let path = fs.restore(id).unwrap();
            let stamp = fs.stat(&path).unwrap().stamp;
            restored.push((path, stamp));
        }
        let mut journal = Journal::new();
        journal.record_restore(&restored);

        // Tamper only with the last restored entry so earlier steps would otherwise succeed.
        let last = p(&format!("/w/{}", names[names.len() - 1]));
        match tamper {
            0 => {
                fs.set_clock(Mtime::new(900));
                fs.write(&last, b"edited", WriteMode::Overwrite).unwrap();
            }
            1 => {
                fs.remove(&last).unwrap();
            }
            2 => {
                fs.remove(&last).unwrap();
                fs.write(&last, b"replaced", WriteMode::CreateNew).unwrap();
            }
            _ => {}
        }
        let before = world(&fs);
        let trash_before = trash_count(&fs);
        let result = journal.undo(&mut fs);
        if tamper == 3 {
            prop_assert_eq!(result, Ok(names.len()));
            prop_assert_eq!(trash_count(&fs), names.len());
        } else {
            prop_assert_eq!(result, Err(UndoError::Changed(last)));
            prop_assert_eq!(world(&fs), before);
            prop_assert_eq!(trash_count(&fs), trash_before);
            prop_assert!(!journal.is_empty());
        }
    }
}

#[test]
fn restore_toast_and_undo() {
    let mut fs = fixture(&["a", "b"]);
    let a = fs.trash(&p("/w/a")).unwrap();
    let b = fs.trash(&p("/w/b")).unwrap();
    let before_restore = world(&fs);

    // Single item restore: singular toast and round-trip back to Trash.
    let path_a = fs.restore(a.id).unwrap();
    let stamp_a = fs.stat(&path_a).unwrap().stamp;
    let mut journal = Journal::new();
    journal.record_restore(&[(path_a.clone(), stamp_a)]);
    let toast = journal.toast().unwrap().unwrap();
    assert_eq!(toast.text.as_str(), "Restored 1 item");
    assert_eq!(toast.undo.as_ref().unwrap().id.as_str(), ACTION_UNDO);
    assert_eq!(trash_count(&fs), 1);
    assert_eq!(journal.undo(&mut fs), Ok(1));
    assert_eq!(world(&fs), before_restore);
    assert_eq!(trash_count(&fs), 2);
    assert!(journal.is_empty());

    // Multi-item restore: plural toast and both items return to Trash.
    let items: Vec<TrashId> = fs.items().unwrap().into_iter().map(|i| i.id).collect();
    let mut restored = Vec::new();
    for id in items {
        let path = fs.restore(id).unwrap();
        let stamp = fs.stat(&path).unwrap().stamp;
        restored.push((path, stamp));
    }
    journal.record_restore(&restored);
    let toast = journal.toast().unwrap().unwrap();
    assert_eq!(toast.text.as_str(), "Restored 2 items");
    assert_eq!(trash_count(&fs), 0);
    assert_eq!(journal.undo(&mut fs), Ok(2));
    assert_eq!(world(&fs), before_restore);
    assert_eq!(trash_count(&fs), 2);
    let _ = b;
}

#[test]
fn restore_undo_refuses_when_modified_missing_or_replaced() {
    // Edited in place.
    let mut fs = fixture(&["a"]);
    let id = fs.trash(&p("/w/a")).unwrap().id;
    let path = fs.restore(id).unwrap();
    let stamp = fs.stat(&path).unwrap().stamp;
    let mut journal = Journal::new();
    journal.record_restore(&[(path.clone(), stamp)]);
    fs.set_clock(Mtime::new(500));
    fs.write(&path, b"edited", WriteMode::Overwrite).unwrap();
    let before = world(&fs);
    assert_eq!(journal.undo(&mut fs), Err(UndoError::Changed(path)));
    assert_eq!(world(&fs), before);
    assert_eq!(trash_count(&fs), 0);
    assert!(!journal.is_empty());

    // Missing (removed before Undo).
    let mut fs = fixture(&["a"]);
    let id = fs.trash(&p("/w/a")).unwrap().id;
    let path = fs.restore(id).unwrap();
    let stamp = fs.stat(&path).unwrap().stamp;
    let mut journal = Journal::new();
    journal.record_restore(&[(path.clone(), stamp)]);
    fs.remove(&path).unwrap();
    let before = world(&fs);
    assert_eq!(journal.undo(&mut fs), Err(UndoError::Changed(path)));
    assert_eq!(world(&fs), before);
    assert_eq!(trash_count(&fs), 0);

    // Replaced (removed and re-created with same name and bytes, new EntryId).
    let mut fs = fixture(&["a"]);
    let id = fs.trash(&p("/w/a")).unwrap().id;
    let path = fs.restore(id).unwrap();
    let stamp = fs.stat(&path).unwrap().stamp;
    let mut journal = Journal::new();
    journal.record_restore(&[(path.clone(), stamp)]);
    fs.remove(&path).unwrap();
    fs.write(&path, b"body 0", WriteMode::CreateNew).unwrap();
    let before = world(&fs);
    assert_eq!(journal.undo(&mut fs), Err(UndoError::Changed(path)));
    assert_eq!(world(&fs), before);
    assert_eq!(trash_count(&fs), 0);
}

#[test]
fn restore_of_folder_and_empty_restore() {
    let mut fs = MemFs::build()
        .folder("/w/dir")
        .file("/w/dir/inside", FileSpec::text("hi"))
        .finish()
        .unwrap();
    let mut journal = Journal::new();
    journal.record_restore(&[]);
    assert!(journal.is_empty());

    let item = fs.trash(&p("/w/dir")).unwrap();
    let before_restore = world(&fs);
    let path = fs.restore(item.id).unwrap();
    let stamp = fs.stat(&path).unwrap().stamp;
    journal.record_restore(&[(path, stamp)]);
    assert_eq!(journal.undo(&mut fs), Ok(1));
    assert_eq!(world(&fs), before_restore);
    assert_eq!(trash_count(&fs), 1);
}
