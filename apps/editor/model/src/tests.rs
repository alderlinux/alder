use super::*;
use alder_fileops::{ContentHash, EntryId, Mtime, Name, Size};
use proptest::prelude::*;

#[test]
fn starting_changes_nothing_and_asks_for_nothing() {
    assert_eq!(
        step(fixtures::empty(), Event::Started),
        (fixtures::empty(), Command::None)
    );
}
#[test]
fn the_empty_model_says_no_file_is_open() {
    assert!(
        matches!(view(&fixtures::empty()), Ok(WindowView::Empty(v)) if v.title.as_str() == "No file open" && v.actions.is_empty())
    );
}
#[test]
fn lisbon_tabs_note_and_strip_match_the_source() {
    let (s, id) = fixtures::lisbon().unwrap();
    let WindowView::Documents { tabs, strip, .. } = view(&s).unwrap() else {
        panic!("expected tabs")
    };
    assert_eq!(s.current(), Some(id));
    assert_eq!(
        tabs.iter()
            .map(|t| (t.name.as_str(), t.current, t.status))
            .collect::<Vec<_>>(),
        [
            ("Lisbon in March.md", true, SaveState::Saved),
            ("Groceries.md", false, SaveState::Saved),
            ("Untitled 1", false, SaveState::Edited)
        ]
    );
    assert!(matches!(strip.location,Some(Chip::Tag{text,..}) if text.as_str()=="Notes"));
    assert_eq!(
        (
            strip.language,
            strip.caret.line.get(),
            strip.caret.column.get()
        ),
        (Language::Markdown, 20, 25)
    );
    assert_eq!(
        fixtures::LISBON_TEXT.lines().nth(19),
        Some("- [ ] Sintra on Saturday, train from Rossio")
    );
    assert!(fixtures::LISBON_TEXT.ends_with("cold.\n"));
}
#[test]
fn rust_code_tabs_source_and_caret_match_the_mockup() {
    let (state, id) = fixtures::rust_code().unwrap();
    assert_eq!(fixtures::named("rust-code"), Some(state.clone()));
    let WindowView::Documents { tabs, strip, .. } = view(&state).unwrap() else {
        panic!("expected Rust tabs")
    };
    assert_eq!(state.current(), Some(id));
    assert_eq!(
        tabs.iter()
            .map(|t| (t.name.as_str(), t.current, t.status))
            .collect::<Vec<_>>(),
        [
            ("model.rs", true, SaveState::Saved),
            ("event.rs", false, SaveState::Saved),
            ("Cargo.toml", false, SaveState::Edited),
        ]
    );
    assert!(tabs.iter().all(|t| t.grove == strip.location));
    assert!(matches!(strip.location, Some(Chip::Grove { name, .. }) if name.as_str() == "rust"));
    assert_eq!(
        (
            strip.language,
            strip.caret.line.get(),
            strip.caret.column.get()
        ),
        (Language::Rust, 27, 77)
    );
    let excerpt = include_str!("rust-code.txt");
    assert_eq!(excerpt.lines().count(), 32);
    assert!(fixtures::RUST_CODE_TEXT.starts_with(excerpt));
    assert_eq!(
        fixtures::RUST_CODE_TEXT.lines().nth(26).unwrap().get(76..),
        Some(";")
    );
}

#[test]
fn find_open_has_four_real_matches_and_the_same_symbol_rows() {
    let fixture = fixtures::fixture("find-open").unwrap();
    let find = fixture.find.unwrap();
    assert!(find.case_sensitive);
    assert_eq!((find.query, find.replacement), ("focused", "active"));
    assert!(fixture.text.starts_with(include_str!("rust-code.txt")));
    assert_eq!(fixture.text.matches(find.query).count(), 4);
    let rows = |text| {
        crate::symbols(text, Language::Rust)
            .into_iter()
            .map(|s| (s.kind, s.name, s.range.start))
            .collect::<Vec<_>>()
    };
    assert_eq!(rows(fixture.text), rows(fixtures::RUST_CODE_TEXT));
    let WindowView::Documents { strip, .. } = view(&fixture.state).unwrap() else {
        panic!("no strip")
    };
    assert_eq!((strip.caret.line.get(), strip.caret.column.get()), (23, 26));
    assert_eq!(
        fixture.text.lines().nth(22).unwrap().find(find.query),
        Some(25)
    );
    assert!(fixtures::fixture("rust-code").unwrap().find.is_none());
}

#[test]
fn only_the_explicit_rust_project_lists_its_fixture_files() {
    assert!(fixtures::fixture("lisbon").unwrap().project.is_none());
    assert!(fixtures::fixture("empty").unwrap().project.is_none());
    let fixture = fixtures::fixture("rust-code").unwrap();
    let project = fixture.project.unwrap();
    let sidebar = |state: &State| {
        let WindowView::Documents { tabs, .. } = view(state).unwrap() else {
            panic!("expected tabs")
        };
        project.sidebar(&tabs).unwrap()
    };
    let folder = sidebar(&fixture.state).unwrap();
    assert_eq!(folder.selected().unwrap().as_str(), "model.rs");
    let rows = &folder.sections()[0].rows;
    assert_eq!(
        rows.iter()
            .map(|row| row.title.as_str())
            .collect::<Vec<_>>(),
        ["model.rs", "event.rs", "Cargo.toml"]
    );
    assert!(matches!(rows[2].trailing, alder_view::Trailing::Dot(_)));
    let event = project.document(&rows[1].id).unwrap();
    let state = step(fixture.state, Event::Select(event)).0;
    assert_eq!(sidebar(&state).unwrap().selected(), Some(&rows[1].id));
    let state = step(state, Event::Close(event)).0;
    assert!(!sidebar(&state).unwrap().sections()[0].rows[1].enabled);
    assert!(sidebar(&step(state, Event::NewUntitled).0).is_none());
}

#[test]
fn filename_classification_needs_no_disk() {
    for (name, want) in [
        ("README.MD", Language::Markdown),
        ("main.rs", Language::Rust),
        ("Cargo.toml", Language::Toml),
        (".bashrc", Language::Shell),
        ("setup.sh", Language::Shell),
        ("todo", Language::Plain),
        ("app.py", Language::Plain),
        ("Containerfile", Language::Plain),
    ] {
        assert_eq!(language(&Name::new(name).unwrap()), want);
    }
    assert_eq!(sourceview_hint("Containerfile"), Some("docker"));
    assert_eq!(sourceview_hint("dev.containerfile"), Some("docker"));
    assert_eq!(sourceview_hint(".bashrc"), Some("sh"));
    assert_eq!(sourceview_hint("main.py"), None);
    assert_eq!(Language::Markdown.sourceview_id(), Some("markdown"));
    assert_eq!(Language::Rust.sourceview_id(), Some("rust"));
    assert_eq!(Language::Toml.sourceview_id(), Some("toml"));
    assert_eq!(Language::Shell.sourceview_id(), Some("sh"));
    assert_eq!(Language::Plain.sourceview_id(), None);
    assert!(Language::Markdown.supports_outline());
    assert!(Language::Rust.supports_outline());
    assert!(Language::Toml.supports_outline());
    assert!(!Language::Shell.supports_outline());
    assert!(!Language::Plain.supports_outline());
}
fn stamp(n: u64) -> Stamp {
    Stamp {
        id: EntryId::new(1),
        mtime: Mtime::new(n),
        size: Size::new(n),
        hash: None,
    }
}
#[test]
fn save_completion_never_erases_a_later_edit_or_disk_conflict() {
    let (mut s, id) = fixtures::lisbon().unwrap();
    s = step(s, Event::TextChanged(id)).0;
    let (s, Command::Write { request, .. }) = step(s, Event::SaveRequested(id)) else {
        panic!("expected write")
    };
    let s = step(s, Event::TextChanged(id)).0;
    let s = step(s, Event::Saved(id, request, stamp(2))).0;
    assert!(matches!(&s.docs[&id].origin,Origin::File(_,base) if *base==stamp(2)));
    assert_eq!(s.docs[&id].status, SaveState::Edited);
    let (
        s,
        Command::Write {
            request, expected, ..
        },
    ) = step(s, Event::SaveRequested(id))
    else {
        panic!("expected write")
    };
    assert_eq!(expected, Some(stamp(2)));
    let s = step(s, Event::ChangedOnDisk(id, Some(stamp(3)))).0;
    let s = step(s, Event::Saved(id, request, stamp(2))).0;
    assert_eq!(s.docs[&id].status, SaveState::Conflicted);
    assert_eq!(step(s, Event::SaveRequested(id)).1, Command::None);
}

fn document(state: &State, id: DocumentId) -> &Document {
    let Some(doc) = state.docs.get(&id) else {
        panic!("missing document")
    };
    doc
}

fn edited_lisbon() -> (State, DocumentId, File, Stamp) {
    let Some((state, id)) = fixtures::lisbon() else {
        panic!("missing Lisbon fixture")
    };
    let Origin::File(file, base) = document(&state, id).origin.clone() else {
        panic!("Lisbon should have a file")
    };
    (step(state, Event::TextChanged(id)).0, id, file, base)
}

fn start_write(state: State, event: Event) -> (State, RequestId) {
    let (state, Command::Write { request, .. }) = step(state, event) else {
        panic!("expected write")
    };
    (state, request)
}

#[test]
fn monitor_echo_before_or_after_saved_accepts_the_new_base() {
    let (state, id, file, _) = edited_lisbon();
    let (state, request) = start_write(state, Event::SaveRequested(id));
    let saved = Stamp {
        hash: Some(ContentHash::new(7)),
        ..stamp(5)
    };
    let echo = Event::ChangedOnDisk(id, Some(stamp(5)));
    let done = Event::Saved(id, request, saved);
    let (pending, cmd) = step(state.clone(), echo.clone());
    assert_eq!(cmd, Command::None);
    assert_eq!(document(&pending, id).status, SaveState::Saving);
    let (before, cmd) = step(pending, done.clone());
    assert_eq!(cmd, Command::DropDraft(id));
    let (after, cmd) = step(step(state, done).0, echo);
    assert_eq!((after, cmd), (before.clone(), Command::None));
    assert_eq!(document(&before, id).status, SaveState::Saved);
    assert_eq!(document(&before, id).origin, Origin::File(file, saved));
    assert!(matches!(
        step(before, Event::SaveRequested(id)).1,
        Command::Write { expected: Some(s), .. } if s == saved
    ));
}

#[test]
fn foreign_write_or_deletion_survives_a_later_echo_and_a_failed_save() {
    let (state, id, file, base) = edited_lisbon();
    let (state, request) = start_write(state, Event::SaveRequested(id));
    for disk in [Some(stamp(6)), None] {
        let pending = step(state.clone(), Event::ChangedOnDisk(id, disk)).0;
        assert_eq!(document(&pending, id).status, SaveState::Saving);
        for (echo, done) in [
            (stamp(5), Event::Saved(id, request, stamp(5))),
            (base, Event::SaveFailed(id, request)),
        ] {
            let pending = step(pending.clone(), Event::ChangedOnDisk(id, Some(echo))).0;
            let failed = matches!(done, Event::SaveFailed(..));
            let (finished, cmd) = step(pending, done);
            // A failed save keeps the text at once.
            assert_eq!(matches!(cmd, Command::Keep(..)), failed, "{cmd:?}");
            let doc = document(&finished, id);
            assert_eq!(doc.status, SaveState::Conflicted);
            assert_eq!(doc.origin, Origin::File(file.clone(), base));
            assert!(doc.writing.is_none());
        }
    }
}

#[test]
fn save_as_reconciles_the_watched_path_only() {
    let (state, id, file, base) = edited_lisbon();
    let Ok(path) = Path::parse("/home/example/copy.md") else {
        panic!("invalid test path")
    };
    let copy = File {
        path,
        location: None,
    };
    let (pending, request) = start_write(state.clone(), Event::SaveAs(id, copy.clone()));
    let pending = step(pending, Event::ChangedOnDisk(id, None)).0;
    let saved = step(pending.clone(), Event::Saved(id, request, stamp(5))).0;
    assert_eq!(document(&saved, id).origin, Origin::File(copy, stamp(5)));
    assert_eq!(document(&saved, id).status, SaveState::Saved);
    let failed = step(pending, Event::SaveFailed(id, request)).0;
    assert_eq!(
        document(&failed, id).origin,
        Origin::File(file.clone(), base)
    );
    assert_eq!(document(&failed, id).status, SaveState::Conflicted);

    let same_path = File {
        location: None,
        ..file
    };
    let (pending, request) = start_write(state, Event::SaveAs(id, same_path));
    let pending = step(pending, Event::ChangedOnDisk(id, Some(stamp(6)))).0;
    let finished = step(pending, Event::Saved(id, request, stamp(5))).0;
    assert_eq!(document(&finished, id).status, SaveState::Conflicted);
}

fn start_reload(state: State, id: DocumentId, event: Event) -> (State, RequestId) {
    let (state, Command::Reload(target, request)) = step(state, event) else {
        panic!("expected reload")
    };
    assert_eq!(target, id);
    assert!(state.is_reloading(id, request));
    (state, request)
}

fn assert_ignored(state: &State, event: Event) {
    assert_eq!(step(state.clone(), event), (state.clone(), Command::None));
}

#[test]
fn clean_change_reloads_only_the_latest_report_and_updates_the_next_save() {
    let Some((state, id)) = fixtures::lisbon() else {
        panic!("missing fixture")
    };
    let original = document(&state, id).origin.clone();
    let Origin::File(_, base) = original else {
        panic!("expected file")
    };
    let (state, old) = start_reload(state, id, Event::ChangedOnDisk(id, Some(stamp(2))));
    assert_ignored(&state, Event::ChangedOnDisk(id, Some(stamp(2))));
    let reverted = step(state.clone(), Event::ChangedOnDisk(id, Some(base))).0;
    assert_ignored(&reverted, Event::Reloaded(id, old, stamp(2)));
    assert_ignored(&state, Event::SaveRequested(id));
    let (state, new) = start_reload(state, id, Event::ChangedOnDisk(id, Some(stamp(3))));
    assert!(!state.is_reloading(id, old));
    assert_ignored(&state, Event::Reloaded(id, old, stamp(2)));
    assert_ignored(&state, Event::ReloadFailed(id, old));
    assert_eq!(document(&state, id).origin, original);
    assert_eq!(document(&state, id).status, SaveState::Saved);
    let state = step(state, Event::Reloaded(id, new, stamp(3))).0;
    assert!(!state.is_reloading(id, new));
    assert_ignored(&state, Event::Reloaded(id, new, stamp(4)));
    assert_ignored(&state, Event::ChangedOnDisk(id, Some(stamp(3))));
    assert!(matches!(
        step(state, Event::SaveRequested(id)).1,
        Command::Write { expected: Some(s), .. } if s == stamp(3)
    ));
}

#[test]
fn edits_during_or_after_a_failed_clean_reload_cannot_overwrite_disk() {
    let Some((state, id)) = fixtures::lisbon() else {
        panic!("missing fixture")
    };
    let original = document(&state, id).origin.clone();
    for disk in [None, Some(stamp(2))] {
        let (pending, request) = start_reload(state.clone(), id, Event::ChangedOnDisk(id, disk));
        let failed = step(pending.clone(), Event::ReloadFailed(id, request)).0;
        assert_eq!(document(&failed, id).status, SaveState::Saved);
        assert_ignored(&failed, Event::SaveRequested(id));
        let (retry, _) = start_reload(failed.clone(), id, Event::Reload(id));
        assert_ignored(&retry, Event::Reloaded(id, request, stamp(2)));
        for state in [pending, failed] {
            let edited = step(state, Event::TextChanged(id)).0;
            assert_eq!(document(&edited, id).status, SaveState::Conflicted);
            assert_eq!(document(&edited, id).origin, original);
            assert!(!edited.is_reloading(id, request));
            assert_ignored(&edited, Event::Reloaded(id, request, stamp(2)));
            assert_ignored(&edited, Event::SaveRequested(id));
            assert!(matches!(
                step(edited, Event::Overwrite(id)).1,
                Command::Write { expected, .. } if expected == disk
            ));
        }
    }
}

#[test]
fn overwrite_targets_the_last_report_even_after_a_divergent_save() {
    let (state, id, file, base) = edited_lisbon();
    assert_ignored(&state, Event::Overwrite(id));
    let (state, save) = start_write(state, Event::SaveRequested(id));
    let state = step(state, Event::ChangedOnDisk(id, None)).0;
    let state = step(state, Event::ChangedOnDisk(id, Some(stamp(3)))).0;
    let state = step(state, Event::Saved(id, save, stamp(2))).0;
    assert_eq!(
        document(&state, id).origin,
        Origin::File(file.clone(), base)
    );
    let Ok(WindowView::Documents { tabs, strip, .. }) = view(&state) else {
        panic!("expected tabs")
    };
    assert_eq!(strip.status, SaveState::Conflicted);
    assert!(
        tabs.iter()
            .any(|t| t.id == id && t.status == SaveState::Conflicted)
    );
    let (
        state,
        Command::Write {
            request, expected, ..
        },
    ) = step(state, Event::Overwrite(id))
    else {
        panic!("expected overwrite")
    };
    assert_eq!(expected, Some(stamp(3)));
    assert_ignored(&state, Event::Reload(id));
    assert_ignored(&state, Event::Saved(id, save, stamp(8)));
    let state = step(state, Event::SaveFailed(id, request)).0;
    assert_eq!(document(&state, id).status, SaveState::Conflicted);
    let latest = Stamp {
        hash: Some(ContentHash::new(1)),
        ..stamp(4)
    };
    let state = step(state, Event::ChangedOnDisk(id, Some(latest))).0;
    assert_ignored(&state, Event::ChangedOnDisk(id, Some(stamp(4))));
    let (
        state,
        Command::Write {
            request, expected, ..
        },
    ) = step(state, Event::Overwrite(id))
    else {
        panic!("expected overwrite retry")
    };
    assert_eq!(expected, Some(latest));
    let state = step(state, Event::ChangedOnDisk(id, Some(stamp(5)))).0;
    let saved = step(state, Event::Saved(id, request, stamp(5))).0;
    assert_eq!(document(&saved, id).status, SaveState::Saved);
    assert_eq!(document(&saved, id).origin, Origin::File(file, stamp(5)));
}

#[test]
fn conflict_reload_keeps_the_revision_before_reading_and_never_closes_it() {
    let (state, id, file, base) = edited_lisbon();
    let state = step(state, Event::ChangedOnDisk(id, Some(stamp(2)))).0;
    let (keeping, Command::Keep(target, keep)) = step(state, Event::Reload(id)) else {
        panic!("expected keep")
    };
    assert_eq!(target, id);
    assert_ignored(&keeping, Event::Overwrite(id));
    assert_ignored(&keeping, Event::Kept(id, RequestId(0)));
    let failed = step(keeping.clone(), Event::KeepFailed(id, keep)).0;
    assert_ignored(&failed, Event::Kept(id, keep));
    assert_eq!(document(&failed, id).status, SaveState::Conflicted);
    for event in [
        Event::TextChanged(id),
        Event::ChangedOnDisk(id, Some(stamp(3))),
    ] {
        let changed = step(keeping.clone(), event).0;
        assert_ignored(&changed, Event::Kept(id, keep));
        assert_eq!(document(&changed, id).status, SaveState::Conflicted);
    }
    let (reading, read) = start_reload(keeping, id, Event::Kept(id, keep));
    assert_ignored(&reading, Event::Kept(id, keep));
    assert_ignored(&reading, Event::Overwrite(id));
    let (closing, Command::Keep(_, close)) = step(reading.clone(), Event::Close(id)) else {
        panic!("expected close keep")
    };
    assert_ignored(&closing, Event::Reloaded(id, read, stamp(2)));
    assert_ignored(&closing, Event::Kept(id, keep));
    let changed = step(closing, Event::TextChanged(id)).0;
    assert_ignored(&changed, Event::Kept(id, close));
    let failed = step(reading.clone(), Event::ReloadFailed(id, read)).0;
    assert_eq!(document(&failed, id).status, SaveState::Conflicted);
    assert_eq!(
        document(&failed, id).origin,
        Origin::File(file.clone(), base)
    );
    let edited = step(reading.clone(), Event::TextChanged(id)).0;
    assert_ignored(&edited, Event::Reloaded(id, read, stamp(2)));
    assert_eq!(document(&edited, id).status, SaveState::Conflicted);
    let (reading, latest) = start_reload(reading, id, Event::ChangedOnDisk(id, Some(stamp(3))));
    assert_ignored(&reading, Event::Reloaded(id, read, stamp(2)));
    let saved = step(reading, Event::Reloaded(id, latest, stamp(3))).0;
    assert_eq!(document(&saved, id).status, SaveState::Saved);
    assert_eq!(document(&saved, id).origin, Origin::File(file, stamp(3)));
}

fn tape_file(slot: u8) -> File {
    File {
        path: Path::parse(&format!("/notes/{slot}.md")).unwrap(),
        location: None,
    }
}

#[test]
fn shared_sequence_never_reuses_a_document_id_for_a_write_or_keep() {
    // One monotone allocator is safe: the types separate the callers, and even
    // the raw numbers do not alias across overlapping operations in this window.
    let state = step(State::default(), Event::NewUntitled).0;
    let id = state.current().unwrap();
    let state = step(state, Event::TextChanged(id)).0;
    let (state, write) = start_write(state, Event::SaveAs(id, tape_file(1)));
    let (state, Command::Keep(target, keep)) = step(state, Event::Close(id)) else {
        panic!("expected close keep")
    };
    assert_eq!(target, id);
    let state = step(state, Event::NewUntitled).0;
    let next = state.current().unwrap();
    assert_eq!((id.0, write.0, keep.0, next.0), (1, 2, 3, 4));
    let doc = document(&state, id);
    assert_eq!(doc.status, SaveState::Saving);
    assert_eq!(doc.writing.as_ref().map(|p| p.request), Some(write));
    assert_eq!(doc.keeping, Some((keep, AfterKeep::Close)));
    assert_ignored(&state, Event::Kept(id, write));
    assert_ignored(&state, Event::Saved(id, keep, stamp(2)));
    assert_ignored(&state, Event::Saved(next, write, stamp(2)));

    let saved = Event::Saved(id, write, stamp(2));
    let kept = Event::Kept(id, keep);
    let closed = step(state.clone(), kept.clone()).0;
    assert!(!closed.docs.contains_key(&id));
    assert_ignored(&closed, saved.clone());
    let written = step(state.clone(), saved.clone()).0;
    assert_eq!(document(&written, id).status, SaveState::Saved);
    assert_eq!(step(written, kept.clone()).0, closed);

    let edited = step(state, Event::TextChanged(id)).0;
    assert_ignored(&edited, kept.clone());
    let edited = step(edited, saved).0;
    assert_eq!(document(&edited, id).status, SaveState::Edited);
    assert_ignored(&edited, kept);
}

#[test]
fn untitled_numbers_start_at_one_survive_close_and_do_not_wrap() {
    let state = step(State::default(), Event::NewUntitled).0;
    let first = state.current().unwrap();
    let state = step(state, Event::NewUntitled).0;
    let state = step(state, Event::Close(first)).0;
    let state = step(state, Event::NewUntitled).0;
    let WindowView::Documents { tabs, strip, .. } = view(&state).unwrap() else {
        panic!("expected tabs")
    };
    assert_eq!(
        tabs.iter().map(|tab| tab.name.as_str()).collect::<Vec<_>>(),
        ["Untitled 2", "Untitled 3"]
    );
    assert_eq!(strip.name.as_str(), "Untitled 3");
    let exhausted = State {
        last_untitled: Some(UntitledNumber(NonZeroU64::MAX)),
        ..state
    };
    assert_eq!(
        step(exhausted.clone(), Event::NewUntitled),
        (exhausted, Command::IdExhausted)
    );
}

#[derive(Default)]
struct TapeHistory {
    last_closed: Option<DocumentId>,
    issued: Vec<RequestId>,
    writes: BTreeMap<DocumentId, RequestId>,
    keeps: BTreeMap<DocumentId, RequestId>,
    /// ED4: how often each buffer changed, and which of those states each write carried.
    revision: BTreeMap<DocumentId, u64>,
    carried: BTreeMap<RequestId, u64>,
}

impl TapeHistory {
    // Target 0 picks a closed document, 1 a mismatched request, the rest live
    // operations. Zero is never allocated, even before there is history to replay.
    fn event(&self, state: &State, op: u8, index: usize, target: u8, version: u8) -> Event {
        let id = if target == 0 || state.docs.is_empty() {
            self.last_closed.unwrap_or(DocumentId(0))
        } else {
            *state.docs.keys().nth(index % state.docs.len()).unwrap()
        };
        let doc = state.docs.get(&id);
        let request = |current: Option<RequestId>| match current {
            Some(r) if target != 1 => r,
            _ => self
                .issued
                .iter()
                .rev()
                .copied()
                .find(|&r| Some(r) != current)
                .unwrap_or(RequestId(0)),
        };
        let write = request(self.writes.get(&id).copied());
        let keep = request(doc.and_then(|d| d.keeping.map(|(r, _)| r)));
        let reload = request(doc.and_then(|d| d.reloading));
        let stamp = stamp(u64::from(version));
        match op {
            0 => Event::Started,
            1 => Event::NewUntitled,
            2 => Event::Open(tape_file(version), stamp),
            3 => match doc.map(|d| &d.origin) {
                Some(Origin::File(file, _)) => Event::Open(file.clone(), stamp),
                Some(Origin::Untitled(_)) | None => Event::Open(tape_file(version), stamp),
            },
            4 => Event::Close(id),
            5 => Event::Select(id),
            6 => Event::TextChanged(id),
            7 => Event::Caret(
                id,
                Caret {
                    line: NonZeroU32::MIN.saturating_add(u32::from(version)),
                    ..Caret::default()
                },
            ),
            8 => Event::SaveRequested(id),
            9 => Event::SaveAs(id, tape_file(version)),
            10 => Event::Saved(id, write, stamp),
            11 => Event::SaveFailed(id, write),
            12 => Event::Overwrite(id),
            13 => Event::Reload(id),
            14 => Event::Reloaded(id, reload, stamp),
            15 => Event::ReloadFailed(id, reload),
            16 => Event::ChangedOnDisk(id, (version != 0).then_some(stamp)),
            17 => Event::Kept(id, keep),
            18 => Event::KeepFailed(id, keep),
            19 => Event::Due(id),
            20 => Event::Discard(id),
            21 => Event::Configured(settings::Settings {
                save_as_you_type: version.is_multiple_of(2),
                keep_untitled: true,
            }),
            22 => Event::Returned(id, stamp),
            _ => unreachable!("tape operation outside the generator range"),
        }
    }

    fn stale(&self, before: &State, event: &Event) -> bool {
        match *event {
            Event::Started
            | Event::NewUntitled
            | Event::Open(..)
            | Event::OpenBeside(..)
            | Event::SplitToggle
            | Event::FocusPane(_)
            | Event::ClosePane(_)
            | Event::Configured(_)
            | Event::Restore(_) => false,
            Event::Saved(id, r, _) | Event::SaveFailed(id, r) => self.writes.get(&id) != Some(&r),
            Event::Kept(id, r) | Event::KeepFailed(id, r) => {
                before
                    .docs
                    .get(&id)
                    .and_then(|d| d.keeping)
                    .map(|(req, _)| req)
                    != Some(r)
            }
            Event::Reloaded(id, r, _) | Event::ReloadFailed(id, r) => !before.is_reloading(id, r),
            Event::Close(id)
            | Event::Select(id)
            | Event::SelectBeside(id)
            | Event::TextChanged(id)
            | Event::Caret(id, _)
            | Event::SaveRequested(id)
            | Event::SaveAs(id, _)
            | Event::ChangedOnDisk(id, _)
            | Event::Overwrite(id)
            | Event::Reload(id)
            | Event::Due(id)
            | Event::Returned(id, _)
            | Event::Discard(id) => !before.docs.contains_key(&id),
        }
    }

    fn check(
        &mut self,
        before: &State,
        event: &Event,
        after: &State,
        command: &Command,
    ) -> proptest::test_runner::TestCaseResult {
        if self.stale(before, event) {
            prop_assert_eq!(after, before, "stale {:?}", event);
            prop_assert_eq!(command, &Command::None);
            return Ok(());
        }
        if let Event::Open(file, _) = event
            && before
                .docs
                .values()
                .any(|d| matches!(&d.origin, Origin::File(f, _) if f.path == file.path))
        {
            prop_assert_eq!(&before.docs, &after.docs);
            let selected = document(after, after.current().unwrap());
            prop_assert!(matches!(&selected.origin, Origin::File(f, _) if f.path == file.path));
        }
        if let Event::Saved(id, ..) | Event::SaveFailed(id, _) = event {
            self.writes.remove(id);
        }
        if let Event::TextChanged(id) = event {
            self.keeps.remove(id);
            *self.revision.entry(*id).or_default() += 1;
        }
        // ED4: a draft goes only for a discard, or for a save that carried the buffer as it is.
        if let Command::DropDraft(id) = command {
            match event {
                Event::Discard(target) => prop_assert_eq!(target, id),
                Event::Saved(target, r, _) => {
                    prop_assert_eq!(target, id);
                    let now = self.revision.get(id).copied().unwrap_or(0);
                    prop_assert_eq!(
                        self.carried.get(r),
                        Some(&now),
                        "a newer text is in no file"
                    );
                }
                other => prop_assert!(false, "draft dropped on {:?}", other),
            }
        }
        match *command {
            Command::Write { id, request, .. } => {
                prop_assert_eq!(self.writes.insert(id, request), None);
                prop_assert_eq!(document(after, id).status, SaveState::Saving);
                self.issued.push(request);
                let now = self.revision.get(&id).copied().unwrap_or(0);
                self.carried.insert(request, now);
            }
            Command::Keep(id, r) => {
                prop_assert_eq!(document(after, id).keeping.map(|(req, _)| req), Some(r));
                self.keeps.insert(id, r);
                self.issued.push(r);
            }
            Command::Reload(id, r) => {
                prop_assert!(after.is_reloading(id, r));
                self.issued.push(r);
            }
            Command::None
            | Command::ChooseDestination(_)
            | Command::DropDraft(_)
            | Command::IdExhausted => (),
        }
        for (&id, doc) in &before.docs {
            let Some(next) = after.docs.get(&id) else {
                // A save may finish between Close and its Keep acknowledgement.
                let clean_close = doc.status == SaveState::Saved
                    && matches!(event, Event::Close(target) if *target == id);
                let kept_close = matches!(event, Event::Kept(target, r)
                    if *target == id && self.keeps.get(&id) == Some(r)
                        && doc.keeping == Some((*r, AfterKeep::Close)));
                let discarded = *event == Event::Discard(id);
                let saved_close = doc.closing && matches!(event, Event::Saved(t, ..) if *t == id);
                prop_assert!(
                    clean_close || kept_close || discarded || saved_close,
                    "unexpected removal on {:?}",
                    event
                );
                self.last_closed = Some(id);
                self.keeps.remove(&id);
                self.writes.remove(&id);
                continue;
            };
            if let Origin::Untitled(number) = doc.origin {
                match &next.origin {
                    Origin::Untitled(n) => prop_assert_eq!(*n, number),
                    Origin::File(file, stamp) => {
                        let pending = doc.writing.as_ref().unwrap();
                        prop_assert_eq!(event, &Event::Saved(id, pending.request, *stamp));
                        prop_assert_eq!(file, &pending.destination);
                    }
                }
            }
        }
        prop_assert_eq!(after.current().is_none(), after.docs.is_empty());
        if let Some(id) = after.current() {
            prop_assert!(after.docs.contains_key(&id));
        }
        for (&id, doc) in &after.docs {
            // The warning starts with a failed write and ends only when the file holds what
            // the person sees or chose.
            if let Some(old) = before.docs.get(&id) {
                if !old.failed && doc.failed {
                    prop_assert!(matches!(event, Event::SaveFailed(t, _) if *t == id));
                }
                if old.failed && !doc.failed {
                    prop_assert!(
                        matches!(event, Event::Saved(t, ..) | Event::Reloaded(t, ..) if *t == id),
                        "{:?} cleared the warning",
                        event
                    );
                }
            }
            // A simultaneous close may also have a Keep, but never a second Write.
            let pending = self.writes.get(&id).copied();
            prop_assert_eq!(doc.writing.as_ref().map(|p| p.request), pending);
            if doc.status == SaveState::Saving {
                prop_assert!(pending.is_some());
            }
        }
        Ok(())
    }
}

proptest! {
    #[test]
    fn only_the_matching_completion_reconciles_all_monitor_reports(
        success in any::<bool>(),
        edited in any::<bool>(),
        reports in prop::collection::vec(0..5u8, 0..12),
    ) {
        let (state, id, file, base) = edited_lisbon();
        let (pending, stale) = start_write(state, Event::SaveRequested(id));
        let pending = step(pending, Event::ChangedOnDisk(id, Some(base))).0;
        let retry = step(pending, Event::SaveFailed(id, stale)).0;
        prop_assert_eq!(document(&retry, id).status, SaveState::Edited);
        let (mut pending, request) = start_write(retry, Event::SaveRequested(id));
        let saved = Stamp { hash: Some(ContentHash::new(1)), ..stamp(5) };
        let target = if success { saved } else { base };
        let mut foreign = false;
        if edited {
            pending = step(pending, Event::TextChanged(id)).0;
        }
        for report in reports {
            let disk = match report {
                0 => None,
                1 => Some(base),
                2 => Some(stamp(5)),
                3 => Some(saved),
                _ => Some(Stamp { hash: Some(ContentHash::new(2)), ..saved }),
            };
            foreign |= !disk.is_some_and(|s| s.matches(&target));
            pending = step(pending, Event::ChangedOnDisk(id, disk)).0;
            let doc = document(&pending, id);
            prop_assert_eq!(doc.status, if edited { SaveState::Edited } else { SaveState::Saving });
            prop_assert_eq!(doc.writing.as_ref().map(|p| p.request), Some(request));
        }
        for event in [Event::Saved(id, stale, stamp(9)), Event::SaveFailed(id, stale)] {
            prop_assert_eq!(step(pending.clone(), event), (pending.clone(), Command::None));
        }
        let done = if success {
            Event::Saved(id, request, saved)
        } else {
            Event::SaveFailed(id, request)
        };
        let (finished, cmd) = step(pending, done);
        let doc = document(&finished, id);
        // Saved clean: a draft may go. Failed: the text is kept at once.
        match (success, &cmd) {
            (true, Command::DropDraft(_)) => prop_assert!(!foreign && !edited),
            (true, Command::None) => prop_assert!(foreign || edited),
            (false, Command::Keep(..)) => (),
            // An earlier failure's draft is still on its way.
            (false, Command::None) => prop_assert!(doc.keeping.is_some()),
            other => prop_assert!(false, "{:?}", other),
        }
        prop_assert!(doc.writing.is_none());
        prop_assert_eq!(&doc.origin, &Origin::File(file, if foreign { base } else { target }));
        let expected = if foreign {
            SaveState::Conflicted
        } else if edited || !success {
            SaveState::Edited
        } else {
            SaveState::Saved
        };
        prop_assert_eq!(doc.status, expected);
    }

    #[test]
    fn every_conflict_is_recoverable_and_no_edit_is_dropped_without_keep(
        tape in prop::collection::vec((0..15u8, any::<usize>(), 0..4u64, any::<bool>()), 1..64),
    ) {
        let Some((mut state, _)) = fixtures::lisbon() else { panic!("missing Lisbon fixture") };
        let mut kept = std::collections::BTreeSet::new();
        for (op, index, version, stale) in tape {
            let Some(index) = index.checked_rem(state.docs.len()) else { break };
            let Some(&id) = state.docs.keys().nth(index) else {
                break;
            };
            let doc = document(&state, id);
            let request = |req: Option<RequestId>| match req {
                Some(r) if !stale => r,
                _ => RequestId(0),
            };
            let keep = request(doc.keeping.map(|(r, _)| r));
            let reload = request(doc.reloading);
            let write = request(doc.writing.as_ref().map(|p| p.request));
            let event = match op {
                0 | 1 => Event::TextChanged(id),
                2..=4 => Event::ChangedOnDisk(id, (version != 0).then_some(stamp(version))),
                5 => Event::Close(id),
                6 => Event::Overwrite(id),
                7 => Event::Reload(id),
                8 => Event::Kept(id, keep),
                9 => Event::KeepFailed(id, keep),
                10 => Event::Reloaded(id, reload, stamp(version)),
                11 => Event::ReloadFailed(id, reload),
                12 => Event::SaveRequested(id),
                13 => Event::Saved(id, write, stamp(version)),
                _ => Event::SaveFailed(id, write),
            };
            let (next, cmd) = step(state.clone(), event.clone());
            if event == Event::TextChanged(id) {
                kept.remove(&id);
            }
            if event == Event::Kept(id, keep) && doc.keeping == Some((keep, AfterKeep::Reload)) {
                kept.insert(id);
            }
            if doc.status != SaveState::Saved {
                if !next.docs.contains_key(&id) {
                    // Removed by a kept draft, or by the save its close was waiting for.
                    if doc.closing && matches!(event, Event::Saved(..)) {
                        prop_assert!(matches!(cmd, Command::DropDraft(_)));
                    } else {
                        prop_assert_eq!(event, Event::Kept(id, keep));
                        prop_assert_eq!(doc.keeping, Some((keep, AfterKeep::Close)));
                    }
                } else if matches!(cmd, Command::Reload(..)) || (matches!(event, Event::Reloaded(..))
                    && document(&next, id).status == SaveState::Saved) {
                    prop_assert!(kept.contains(&id));
                }
            }
            for (&target, d) in &next.docs {
                if d.status == SaveState::Conflicted {
                    // Even an outstanding close or reload may fail. Recovery must still work.
                    let mut recovery = next.clone();
                    if let Some((r, _)) = d.keeping {
                        recovery = step(recovery, Event::KeepFailed(target, r)).0;
                    }
                    if let Some(r) = d.reloading {
                        recovery = step(recovery, Event::ReloadFailed(target, r)).0;
                    }
                    let (writing, r) = start_write(recovery, Event::Overwrite(target));
                    let saved = step(writing, Event::Saved(target, r, stamp(8))).0;
                    prop_assert_eq!(document(&saved, target).status, SaveState::Saved);
                }
            }
            state = next;
        }
    }

    #[test]
    fn ed1_no_edit_closed_away(
        from_fixture in any::<bool>(),
        tape in prop::collection::vec((0..23u8, any::<usize>(), 0..5u8, 0..4u8), 1..96),
    ) {
        let mut state = if from_fixture { fixtures::lisbon().unwrap().0 } else { State::default() };
        let mut history = TapeHistory::default();
        for (op, index, target, version) in tape {
            let event = history.event(&state, op, index, target, version);
            let (next, cmd) = step(state.clone(), event.clone());
            history.check(&state, &event, &next, &cmd)?;
            state = next;
        }
    }
}

/// The fault case of #896 and #888: a Write and a separate Keep in flight, in both orders,
/// with either failing, and an edit before the Keep completes.
#[test]
fn ed4_draft_goes_only_when_safe_in_either_completion_order() {
    let state = step(State::default(), Event::NewUntitled).0;
    let id = state.current().unwrap();
    let state = step(state, Event::TextChanged(id)).0;
    let (state, write) = start_write(state, Event::SaveAs(id, tape_file(1)));
    let (both, Command::Keep(_, keep)) = step(state, Event::Close(id)) else {
        panic!("expected close keep")
    };
    let saved = Event::Saved(id, write, stamp(2));
    let failed = Event::SaveFailed(id, write);
    let kept = Event::Kept(id, keep);
    let lost = Event::KeepFailed(id, keep);
    for save in [saved.clone(), failed] {
        for draft in [kept.clone(), lost.clone()] {
            for order in [[&save, &draft], [&draft, &save]] {
                let mut state = both.clone();
                let mut dropped = false;
                for event in order {
                    let (next, command) = step(state, event.clone());
                    dropped |= command == Command::DropDraft(id);
                    state = next;
                }
                // Dropped only if the save landed while the document was still open.
                if dropped {
                    assert_eq!(save, saved);
                }
                // The text is in the file, in a draft, or still on screen.
                assert!(save == saved || draft == kept || state.docs.contains_key(&id));
            }
        }
    }
    // A further edit: the late save of the old revision must not drop the newer text.
    let edited = step(both, Event::TextChanged(id)).0;
    for event in [kept, saved] {
        let (next, command) = step(edited.clone(), event);
        assert_ne!(command, Command::DropDraft(id));
        assert!(next.docs.contains_key(&id));
    }
}

#[test]
fn a_due_document_is_saved_when_it_can_be_and_drafted_when_it_cannot() {
    let (state, id, file, base) = edited_lisbon();
    assert!(matches!(
        step(state.clone(), Event::Due(id)).1,
        Command::Write { .. }
    ));
    let off = step(
        state.clone(),
        Event::Configured(settings::Settings {
            save_as_you_type: false,
            keep_untitled: true,
        }),
    )
    .0;
    assert_eq!(off.draft_reason(id), Some(drafts::Reason::Manual));
    assert!(matches!(step(off, Event::Due(id)).1, Command::Keep(..)));
    let conflicted = step(state.clone(), Event::ChangedOnDisk(id, Some(stamp(9)))).0;
    assert_eq!(conflicted.draft_reason(id), Some(drafts::Reason::Conflict));
    assert!(matches!(
        step(conflicted, Event::Due(id)).1,
        Command::Keep(..)
    ));
    // Close saves first, and the tab goes only when the save lands.
    let (closing, write) = start_write(state, Event::Close(id));
    assert!(closing.docs.contains_key(&id));
    let (closed, command) = step(closing.clone(), Event::Saved(id, write, stamp(2)));
    assert_eq!(command, Command::DropDraft(id));
    assert!(!closed.docs.contains_key(&id));
    let (open, command) = step(closing, Event::SaveFailed(id, write));
    assert!(matches!(command, Command::Keep(..)) && open.docs.contains_key(&id));
    let restored = step(
        State::default(),
        Event::Restore(Restore {
            origin: Origin::File(file, base),
            disk: None,
            conflicted: true,
            failed: true,
        }),
    )
    .0;
    let id = restored.current().unwrap();
    assert_eq!(document(&restored, id).status, SaveState::Conflicted);
    // Consent writes it back, create-only.
    assert!(matches!(
        step(restored, Event::Overwrite(id)).1,
        Command::Write { expected: None, .. }
    ));
}

#[test]
fn restored_untitled_numbers_are_not_reused() {
    let restore = |n| {
        Event::Restore(Restore {
            origin: Origin::Untitled(UntitledNumber::new(n).unwrap()),
            disk: None,
            conflicted: false,
            failed: false,
        })
    };
    let state = step(State::default(), restore(3)).0;
    let state = step(state, restore(2)).0;
    let state = step(state, Event::NewUntitled).0;
    assert_eq!(state.untitled_number(state.current().unwrap()), Some(4));
}

#[test]
fn a_failed_save_warns_until_one_lands_and_a_returned_place_takes_the_write() {
    let (state, id, file, base) = edited_lisbon();
    let (state, write) = start_write(state, Event::Due(id));
    let (state, command) = step(state, Event::SaveFailed(id, write));
    assert!(matches!(command, Command::Keep(..)));
    assert!(state.save_failed(id));
    assert_eq!(state.draft_reason(id), Some(drafts::Reason::SaveFailed));
    // Typing on does not clear it, and neither does the retry in flight.
    let state = step(state, Event::TextChanged(id)).0;
    assert!(state.save_failed(id));
    // A remounted drive numbers the same file afresh: the retry writes against the new stamp.
    let state = step(state, Event::Returned(id, stamp(7))).0;
    let (
        state,
        Command::Write {
            request, expected, ..
        },
    ) = step(state, Event::Due(id))
    else {
        panic!("expected the retry to write")
    };
    assert_eq!(expected, Some(stamp(7)));
    assert!(state.save_failed(id));
    let state = step(state, Event::Saved(id, request, stamp(8))).0;
    assert!(!state.save_failed(id));
    // Without a failure, `Returned` changes nothing.
    assert_eq!(step(state.clone(), Event::Returned(id, stamp(9))).0, state);
    // A failed Save As elsewhere says nothing about this file.
    let (state, write) = start_write(state, Event::SaveAs(id, tape_file(1)));
    assert!(!step(state, Event::SaveFailed(id, write)).0.save_failed(id));
    // Restored after a restart, still warning.
    let state = step(
        State::default(),
        Event::Restore(Restore {
            origin: Origin::File(file, base),
            disk: Some(base),
            conflicted: false,
            failed: true,
        }),
    )
    .0;
    assert!(state.save_failed(state.current().unwrap()));
}

#[test]
fn split_view_fixture_matches_17o_mock_state() {
    let fixture = fixtures::fixture("split-view").unwrap();
    let WindowView::Documents { tabs, strip, split } = view(&fixture.state).unwrap() else {
        panic!("expected split documents");
    };
    assert_eq!(tabs.len(), 2);
    assert_eq!(tabs[0].name.as_str(), "model.rs");
    assert!(tabs[0].current);
    assert_eq!(tabs[1].name.as_str(), "event.rs");
    assert!(!tabs[1].current);
    assert_eq!(strip.name.as_str(), "model.rs");
    assert_eq!((strip.caret.line.get(), strip.caret.column.get()), (17, 26));
    let split = split.expect("expected split view");
    assert_eq!(split.left.pane, Pane::Left);
    assert_eq!(split.left.name.as_str(), "model.rs");
    assert!(split.left.focused);
    assert_eq!(
        (split.left.caret.line.get(), split.left.caret.column.get()),
        (17, 26)
    );
    assert_eq!(split.right.pane, Pane::Right);
    assert_eq!(split.right.name.as_str(), "event.rs");
    assert!(!split.right.focused);
    assert_eq!(
        (split.right.caret.line.get(), split.right.caret.column.get()),
        (6, 1)
    );
    assert!(fixture.extra_texts.contains_key(&split.right.id));
}

#[test]
fn split_focus_open_beside_close_pane_and_unsaved_close_safety() {
    let empty = fixtures::empty();
    assert_eq!(step(empty.clone(), Event::SplitToggle).0, empty);

    let (state, note) = fixtures::lisbon().unwrap();
    let WindowView::Documents { tabs, .. } = view(&state).unwrap() else {
        panic!("expected tabs");
    };
    let groceries = tabs[1].id;
    let untitled = tabs[2].id;

    // SplitToggle opens the next tab beside the focused document.
    let (state, cmd) = step(state, Event::SplitToggle);
    assert_eq!(cmd, Command::None);
    assert_eq!(state.split_panes(), Some((note, groceries, Pane::Left)));
    assert_eq!(state.current(), Some(note));

    // FocusPane moves focus and updates current() + strip without swapping pane positions.
    let (state, _) = step(state, Event::FocusPane(Pane::Right));
    assert_eq!(state.split_panes(), Some((note, groceries, Pane::Right)));
    assert_eq!(state.current(), Some(groceries));
    let WindowView::Documents { strip, split, .. } = view(&state).unwrap() else {
        panic!("expected docs");
    };
    assert_eq!(strip.name.as_str(), "Groceries.md");
    assert!(!split.as_ref().unwrap().left.focused);
    assert!(split.as_ref().unwrap().right.focused);

    // SelectBeside on the same file puts that file in both panes (sharing one DocumentId).
    let (state, _) = step(state, Event::SelectBeside(groceries));
    assert_eq!(
        state.split_panes(),
        Some((groceries, groceries, Pane::Left))
    );
    let (state, _) = step(state, Event::TextChanged(groceries));
    let WindowView::Documents { split, .. } = view(&state).unwrap() else {
        panic!("expected docs");
    };
    let split = split.unwrap();
    assert_eq!(split.left.status, SaveState::Edited);
    assert_eq!(split.right.status, SaveState::Edited);

    // OpenBeside deduplicates an already-open file by path instead of creating a duplicate tab.
    let before_count = state.docs.len();
    let existing = File {
        path: Path::parse("/home/example/Notes/Lisbon in March.md").unwrap(),
        location: None,
    };
    let (state, cmd) = step(state, Event::OpenBeside(existing, stamp(99)));
    assert_eq!(cmd, Command::None);
    assert_eq!(state.docs.len(), before_count);
    assert_eq!(state.split_panes(), Some((groceries, note, Pane::Right)));

    // OpenBeside for a new file creates one tab, puts it in the other pane, and focuses it.
    let extra = tape_file(7);
    let (state, cmd) = step(state, Event::OpenBeside(extra.clone(), stamp(7)));
    assert_eq!(cmd, Command::None);
    let extra_id = state.id_of(&extra.path).unwrap();
    assert_eq!(state.split_panes(), Some((extra_id, note, Pane::Left)));

    // ClosePane exits split view, preserves all tabs, and focuses the surviving pane.
    let (closed_left, _) = step(state.clone(), Event::ClosePane(Pane::Left));
    assert!(!closed_left.is_split());
    assert_eq!(closed_left.current(), Some(note));
    assert!(closed_left.docs.contains_key(&extra_id));

    let (closed_right, _) = step(state.clone(), Event::ClosePane(Pane::Right));
    assert!(!closed_right.is_split());
    assert_eq!(closed_right.current(), Some(extra_id));
    assert!(closed_right.docs.contains_key(&note));

    // Closing an edited untitled document in either pane respects keep/discard safety.
    let (state, _) = step(state, Event::SelectBeside(untitled));
    assert_eq!(state.split_panes(), Some((extra_id, untitled, Pane::Right)));
    let (state, cmd) = step(state, Event::Close(untitled));
    assert!(matches!(cmd, Command::Keep(id, _) if id == untitled));
    assert!(state.is_split());
    assert!(state.docs.contains_key(&untitled));
    let (state, cmd) = step(state, Event::Discard(untitled));
    assert_eq!(cmd, Command::DropDraft(untitled));
    assert!(!state.is_split());
    assert_eq!(state.current(), Some(extra_id));
}

proptest! {
    #[test]
    fn split_invariants_hold_under_arbitrary_pane_and_tab_actions(
        ops in prop::collection::vec(0u8..10, 1..40)
    ) {
        let mut state = State::default();
        let mut next_file = 1u8;
        for op in ops {
            let ids: Vec<_> = state.docs.keys().copied().collect();
            let event = match op {
                0 => Event::NewUntitled,
                1 => {
                    next_file = next_file.wrapping_add(1);
                    Event::Open(tape_file(next_file), stamp(u64::from(next_file)))
                }
                2 => {
                    next_file = next_file.wrapping_add(1);
                    Event::OpenBeside(tape_file(next_file), stamp(u64::from(next_file)))
                }
                3 => Event::SplitToggle,
                4 => Event::FocusPane(Pane::Left),
                5 => Event::FocusPane(Pane::Right),
                6 => Event::ClosePane(Pane::Left),
                7 => Event::ClosePane(Pane::Right),
                8 if !ids.is_empty() => Event::SelectBeside(ids[usize::from(op) % ids.len()]),
                _ if !ids.is_empty() => Event::Discard(ids[0]),
                _ => Event::SplitToggle,
            };
            let (next, _) = step(state, event);
            state = next;
            if let Some((left, right, focused)) = state.split_panes() {
                prop_assert!(state.docs.contains_key(&left));
                prop_assert!(state.docs.contains_key(&right));
                let expected_cur = match focused {
                    Pane::Left => left,
                    Pane::Right => right,
                };
                prop_assert_eq!(state.current(), Some(expected_cur));
            }
            if state.docs.is_empty() {
                prop_assert!(!state.is_split());
                prop_assert_eq!(state.current(), None);
            }
        }
    }
}
