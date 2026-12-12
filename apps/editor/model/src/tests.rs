use super::*;
use alder_fileops::{EntryId, Mtime, Name, Size};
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

proptest! {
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
