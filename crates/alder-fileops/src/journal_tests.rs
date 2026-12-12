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
