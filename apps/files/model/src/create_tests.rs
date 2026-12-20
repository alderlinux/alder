use super::jobs::*;
use alder_fileops::{
    FileSpec, FsError, MemFs, Name, Path, Size, Trash, Tree, VolumeSpec, journal::ACTION_UNDO,
};
use std::collections::BTreeSet;
use std::error::Error;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

fn p(text: &str) -> Path {
    Path::parse(text).expect("a test path")
}

fn n(text: &str) -> Name {
    Name::new(text).expect("a test name")
}

fn world() -> MemFs {
    MemFs::build()
        .volume("/", VolumeSpec::new("Laptop", Size::new(1_000_000_000)))
        .folder("/docs")
        .folder("/docs/New folder")
        .file("/docs/New document.txt", FileSpec::text("mine"))
        .folder("/empty")
        .finish()
        .expect("a test world")
}

fn names(fs: &MemFs, at: &str) -> BTreeSet<String> {
    fs.list(&p(at))
        .expect("a listing")
        .into_iter()
        .map(|e| e.name.as_str().to_owned())
        .collect()
}

#[test]
fn the_proposed_names_are_new_folder_and_new_document_txt_then_the_kernels_keep_both() -> TestResult
{
    let none = BTreeSet::new();
    assert_eq!(Make::Folder.proposed(&none), Some(n("New folder")));
    assert_eq!(Make::Document.proposed(&none), Some(n("New document.txt")));
    let taken: BTreeSet<Name> = [n("New folder"), n("New document.txt")].into();
    assert_eq!(Make::Folder.proposed(&taken), Some(n("New folder (2)")));
    // The extension stays last, as "keep both" does for a copy.
    assert_eq!(
        Make::Document.proposed(&taken),
        Some(n("New document (2).txt"))
    );
    let more: BTreeSet<Name> = [n("New folder"), n("New folder (2)"), n("New folder (3)")].into();
    assert_eq!(Make::Folder.proposed(&more), Some(n("New folder (4)")));
    Ok(())
}

#[test]
fn a_folder_and_a_document_are_made_empty_where_the_person_is_and_never_over_anything() -> TestResult
{
    let mut fs = world();
    let mut jobs = Jobs::new();
    let folder = jobs.create(&mut fs, &p("/empty"), Make::Folder)?;
    assert_eq!(folder.path, p("/empty/New folder"));
    assert_eq!(
        fs.stat(&folder.path)?.kind,
        alder_fileops::EntryKind::Folder
    );
    let document = jobs.create(&mut fs, &p("/empty"), Make::Document)?;
    assert_eq!(document.path, p("/empty/New document.txt"));
    assert_eq!(fs.stat(&document.path)?.size, Size::new(0));

    // Where those names are taken, nothing is replaced.
    let again = jobs.create(&mut fs, &p("/docs"), Make::Document)?;
    assert_eq!(again.path, p("/docs/New document (2).txt"));
    assert_eq!(fs.read(&p("/docs/New document.txt"))?, b"mine");
    let again = jobs.create(&mut fs, &p("/docs"), Make::Folder)?;
    assert_eq!(again.path, p("/docs/New folder (2)"));
    Ok(())
}

#[test]
fn what_was_made_is_undone_by_undo_and_the_toast_says_what_it_was() -> TestResult {
    let mut fs = world();
    let mut jobs = Jobs::new();
    let made = jobs.create(&mut fs, &p("/empty"), Make::Folder)?;
    assert_eq!(made.toast.text.as_str(), "Made the folder “New folder”");
    assert_eq!(
        made.toast.undo.as_ref().map(|a| a.id.as_str()),
        Some(ACTION_UNDO)
    );
    jobs.create(&mut fs, &p("/empty"), Make::Document)?;
    assert_eq!(
        names(&fs, "/empty"),
        ["New document.txt", "New folder"].map(String::from).into()
    );
    assert_eq!(jobs.undo(&mut fs).map_err(|e| e.to_string())?, 1);
    assert_eq!(
        names(&fs, "/empty"),
        ["New folder"].map(String::from).into()
    );
    assert_eq!(jobs.undo(&mut fs).map_err(|e| e.to_string())?, 1);
    assert!(names(&fs, "/empty").is_empty());
    assert!(jobs.undo(&mut fs).is_err(), "nothing left to undo");
    Ok(())
}

#[test]
fn undo_of_a_creation_refuses_when_the_document_was_written_to() -> TestResult {
    let mut fs = world();
    let mut jobs = Jobs::new();
    let made = jobs.create(&mut fs, &p("/empty"), Make::Document)?;
    fs.write(&made.path, b"typed", alder_fileops::WriteMode::Overwrite)?;
    assert!(jobs.undo(&mut fs).is_err());
    assert_eq!(
        fs.read(&made.path)?,
        b"typed",
        "what the person wrote is not removed"
    );
    Ok(())
}

#[test]
fn the_name_field_is_checked_as_typed() {
    let taken: BTreeSet<Name> = [n("a.txt"), n("b.txt")].into();
    let check = |typed: &str, own: Option<&str>| {
        refusal(typed, own.map(n).as_ref(), &taken).map(|r| r.to_string())
    };
    assert_eq!(check("c.txt", None), None);
    assert_eq!(
        check("", None).as_deref(),
        Some("A name cannot be empty, “.” or “..”.")
    );
    assert_eq!(
        check("..", None).as_deref(),
        Some("A name cannot be empty, “.” or “..”.")
    );
    assert_eq!(
        check("a/b", None).as_deref(),
        Some("A name cannot contain a slash.")
    );
    assert_eq!(
        check("b.txt", None).as_deref(),
        Some("“b.txt” is already taken in this folder.")
    );
    // Keeping the name it has is not a collision with itself.
    assert_eq!(check("a.txt", Some("a.txt")), None);
    assert_eq!(
        check("b.txt", Some("a.txt")).as_deref(),
        Some("“b.txt” is already taken in this folder.")
    );
}

#[test]
fn a_failure_is_in_words_and_leaves_nothing_behind() -> TestResult {
    let mut fs = world();
    let mut jobs = Jobs::new();
    fs.fail_after(fs.effects_applied(), FsError::NoSpace(p("/empty")));
    let error = jobs
        .create(&mut fs, &p("/empty"), Make::Document)
        .err()
        .ok_or("it failed")?;
    assert_eq!(
        failure_words(Make::Document, &error),
        "Could not make a document: there is no space left."
    );
    assert!(names(&fs, "/empty").is_empty());
    assert!(jobs.toast()?.is_none(), "nothing to undo");
    assert_eq!(
        failure_words(Make::Folder, &FsError::PermissionDenied(p("/empty"))),
        "Could not make a folder: you do not have permission to add things here."
    );
    // A missing folder is a refusal too, not a panic.
    assert!(jobs.create(&mut fs, &p("/nowhere"), Make::Folder).is_err());
    let _ = fs.count();
    Ok(())
}

#[test]
fn the_commands_are_intents_and_never_carry_a_permit() {
    let mut jobs = Jobs::new();
    assert_eq!(
        jobs.intent(Intent::New(Make::Folder), &p("/empty")),
        Next::Make(Make::Folder)
    );
    assert_eq!(Make::of_command("new.document"), Some(Make::Document));
    assert_eq!(Make::of_command("rename"), None);
}

// ---- the window's side of it: the empty state, the commands and the fixture ----

use crate::{Event, WindowView, controls::Controls, fixtures};
use alder_command::{Chord, CommandId};

fn controls_for(state: &crate::State) -> TestResult<(Controls, Box<crate::BrowserView>)> {
    let WindowView::Browser(view) = crate::view(state)? else {
        return Err("no browser".into());
    };
    Ok((Controls::new(state, &view)?, view))
}

#[test]
fn the_empty_fixture_is_15q() -> TestResult {
    let (state, _) = fixtures::empty()?;
    let (_, view) = controls_for(&state)?;
    assert_eq!(view.path, p("/home/rowan/Pictures/Trip 2027"));
    let empty = view.empty.ok_or("the empty state")?;
    assert_eq!(empty.title.as_str(), "This folder is empty");
    assert_eq!(
        empty.body.as_ref().map(|b| b.as_str()),
        Some("Drag files here from another window, or paste what you copied with Ctrl+V.")
    );
    let offered: Vec<_> = empty
        .actions
        .iter()
        .map(|a| (a.id.as_str(), a.text.as_str(), a.enabled))
        .collect();
    assert_eq!(
        offered,
        [
            ("new.folder", "New folder", true),
            ("new.document", "New document", true)
        ]
    );
    assert_eq!(view.make_reason, None);
    Ok(())
}

#[test]
fn a_folder_with_files_has_no_empty_state_and_one_with_only_hidden_ones_says_so() -> TestResult {
    let (home, _) = fixtures::home()?;
    assert!(crate::view(&home).is_ok());
    let (_, view) = controls_for(&home)?;
    assert!(view.empty.is_none());

    let (state, _) = fixtures::empty()?;
    let here = state.current().ok_or("a folder")?.clone();
    let (state, cmd) = crate::step(state, Event::GoTo(here));
    let crate::Command::List(id, _) = cmd else {
        return Err("a listing".into());
    };
    let hidden = crate::Listing {
        hidden: 2,
        ..crate::Listing::default()
    };
    let state = crate::step(state, Event::Listed(id, Ok(hidden))).0;
    let (_, view) = controls_for(&state)?;
    let empty = view.empty.ok_or("an empty state")?;
    assert_eq!(empty.title.as_str(), "Only hidden files are here");
    assert!(
        empty
            .body
            .as_ref()
            .is_some_and(|b| b.as_str().contains("2 hidden items"))
    );
    Ok(())
}

#[test]
fn new_folder_is_ctrl_shift_n_and_both_commands_are_in_the_table() -> TestResult {
    let (state, _) = fixtures::empty()?;
    let (controls, _) = controls_for(&state)?;
    let table = controls.keys.table();
    let folder = table
        .get(&CommandId::new("new.folder")?)
        .ok_or("new.folder")?;
    assert!(folder.enabled());
    assert!(
        table
            .get(&CommandId::new("new.document")?)
            .is_some_and(|c| c.enabled())
    );
    let id = controls
        .resolve(&Chord::parse("Ctrl+Shift+N")?, false)
        .ok_or("a command")?;
    assert_eq!(id.as_str(), "new.folder");
    assert_eq!(controls.intent(&state, id), Some(Intent::New(Make::Folder)));
    assert_eq!(
        controls.intent(&state, &CommandId::new("new.document")?),
        Some(Intent::New(Make::Document))
    );
    Ok(())
}

#[test]
fn a_refused_write_disables_both_commands_with_the_reason_and_hides_nothing() -> TestResult {
    let (state, _) = fixtures::empty()?;
    let here = state.current().ok_or("a folder")?.clone();
    assert!(state.can_make_here());
    let (state, _) = crate::step(state, Event::WriteRefused(here));
    assert!(!state.can_make_here());
    let (controls, view) = controls_for(&state)?;
    let empty = view.empty.ok_or("the empty state is still there")?;
    assert!(
        empty.actions.iter().all(|a| !a.enabled),
        "disabled, not hidden"
    );
    assert_eq!(empty.actions.len(), 2);
    assert_eq!(
        view.make_reason.as_ref().map(|t| t.as_str()),
        Some("This folder is read only, so nothing can be added to it.")
    );
    assert_eq!(
        controls.intent(&state, &CommandId::new("new.folder")?),
        None
    );
    assert!(
        controls
            .keys
            .table()
            .get(&CommandId::new("new.document")?)
            .is_some_and(|c| !c.enabled())
    );
    // Another folder is not affected.
    let (other, _) = fixtures::home()?;
    assert!(other.can_make_here());
    Ok(())
}

#[test]
fn the_field_checks_against_the_folders_entries() -> TestResult {
    let (state, _) = fixtures::home()?;
    let taken = state
        .entries()
        .first()
        .map(|i| i.entry.name.as_str().to_owned())
        .ok_or("an entry")?;
    assert!(state.name_refusal(&taken, None).is_some());
    assert!(state.name_refusal("a name nobody has", None).is_none());
    assert!(state.name_refusal("", None).is_some());
    assert!(state.name_refusal("a/b", None).is_some());
    let own = state.entries().first().map(|i| i.entry.name.clone());
    assert!(state.name_refusal(&taken, own.as_ref()).is_none());
    Ok(())
}
