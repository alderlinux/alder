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
    let WindowView::Documents { tabs, strip } = view(&s).unwrap() else {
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
fn filename_classification_needs_no_disk() {
    for (name, want) in [
        ("README.MD", Language::Markdown),
        ("main.rs", Language::Rust),
        ("Cargo.toml", Language::Toml),
        (".bashrc", Language::Shell),
        ("setup.sh", Language::Shell),
        ("todo", Language::Plain),
    ] {
        assert_eq!(language(&Name::new(name).unwrap()), want);
    }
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
    assert_eq!(cmd, Command::None);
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
            let (finished, cmd) = step(pending, done);
            assert_eq!(cmd, Command::None);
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
        prop_assert_eq!(cmd, Command::None);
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
    fn edited_text_survives_close_until_the_matching_keep(tape in prop::collection::vec((0..8u8,any::<usize>()),1..96)) {
        let mut s=State::default();
        let mut numbers=BTreeMap::new();
        let mut keeps=Vec::new();
        for (op,n) in tape {
            let id=s.docs.keys().nth(n%s.docs.len().max(1)).copied();
            let event=match (op,id) {
                (0,_)|(_,None)=>Event::NewUntitled,
                (1,Some(id))=>Event::TextChanged(id), (2|3,Some(id))=>Event::Close(id),
                (4,Some(id))=>Event::Select(id),
                (5|6,Some(_)) if !keeps.is_empty()=>{let (id,request)=keeps[n%keeps.len()]; if op==5 {Event::Kept(id,request)} else {Event::KeepFailed(id,request)}},
                (_,Some(id))=>Event::SaveRequested(id),
            };
            let (next,cmd)=step(s.clone(),event.clone());
            if let Command::Keep(id,r)=cmd {keeps.push((id,r));prop_assert!(next.docs.contains_key(&id));}
            for (&id,doc) in &s.docs {
                if doc.status!=SaveState::Saved && !next.docs.contains_key(&id) {
                    prop_assert!(matches!(event,Event::Kept(d,r) if d==id && Some(r)==doc.keeping && keeps.contains(&(id,r))));
                }
            }
            prop_assert_eq!(next.docs.keys().filter(|id|Some(**id)==next.current).count(),usize::from(!next.docs.is_empty()));
            for (&id,d) in &next.docs { if let Origin::Untitled(n)=d.origin {prop_assert_eq!(*numbers.entry(id).or_insert(n),n);} }
            s=next;
        }
    }
}
