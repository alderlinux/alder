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
    let Ok(WindowView::Documents { tabs, strip }) = view(&state) else {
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
                    prop_assert_eq!(event, Event::Kept(id, keep));
                    prop_assert_eq!(doc.keeping, Some((keep, AfterKeep::Close)));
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
                    prop_assert!(matches!(event,Event::Kept(d,r) if d==id && Some((r,AfterKeep::Close))==doc.keeping && keeps.contains(&(id,r))));
                }
            }
            prop_assert_eq!(next.docs.keys().filter(|id|Some(**id)==next.current).count(),usize::from(!next.docs.is_empty()));
            for (&id,d) in &next.docs { if let Origin::Untitled(n)=d.origin {prop_assert_eq!(*numbers.entry(id).or_insert(n),n);} }
            s=next;
        }
    }
}
