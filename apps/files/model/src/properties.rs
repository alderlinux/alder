//! The single-browser claims from the Files RFC.
use super::*;
use alder_fileops::{Mtime, Size};
use proptest::prelude::*;

fn item(name: Name, id: u64, kind: EntryKind, bytes: u64, millis: u64) -> Item {
    let size = Size::new(bytes);
    let mtime = Mtime::new(millis);
    Item::from(Entry {
        name,
        kind,
        size,
        mtime,
        stamp: Stamp {
            id: EntryId::new(id),
            size,
            mtime,
            hash: None,
        },
    })
}

proptest! {
    #[test]
    fn local_listing_keeps_exactly_the_visible_entries(names in prop::collection::vec("[.a-z]{3,12}", 0..40)) {
        let mut entries = Vec::new();
        for name in &names {
            entries.push(item(Name::new(name)?, 1, EntryKind::File, 0, 0).entry);
        }
        let listing = Listing::local(entries, Timestamp::default(), UtcOffset::UTC);
        let visible: Vec<_> = listing.entries.iter().map(|i| i.entry.name.as_str()).collect();
        let expected: Vec<_> = names.iter().map(String::as_str).filter(|n| !n.starts_with('.')).collect();
        prop_assert_eq!(visible, expected);
    }

    #[test]
    fn fl1_history_round_trips(tape in prop::collection::vec(0..10u8, 1..64)) {
        let mut state = State::default();
        for op in tape {
            let event = match op {
                0 => Event::Back,
                1 => Event::Forward,
                2 => Event::Up,
                n => Event::GoTo(Path::parse(&format!("/a/{n}"))?),
            };
            state = step(state, event).0;
            if let Some(previous) = state.tab.back.last() {
                let (back, cmd) = step(state.clone(), Event::Back);
                prop_assert_eq!(back.current(), Some(previous));
                prop_assert!(matches!(cmd, Command::List(..)));
                let (forward, cmd) = step(back, Event::Forward);
                prop_assert!(matches!(cmd, Command::List(..)));
                prop_assert_eq!(forward.current(), state.current());
                prop_assert_eq!(&forward.tab.back, &state.tab.back);
                prop_assert_eq!(&forward.tab.forward, &state.tab.forward);
            }
        }
    }

    #[test]
    fn fl2_selection_is_listed(tape in prop::collection::vec((0..7u8, 0..16u64), 1..64)) {
        let path = Path::root();
        let mut state = step(State::default(), Event::GoTo(path.clone())).0;
        let entry = |id| -> Result<Item, alder_fileops::PathError> {
            Ok(item(Name::new(&format!("file-{id}"))?, id, EntryKind::File, id, 0))
        };
        for (op, id) in tape {
            let key = entry(id)?.key();
            let old = state.selection.clone();
            let event = match op {
                0..=2 => {
                    let (loading, command) = step(state, Event::GoTo(path.clone()));
                    state = loading;
                    let Command::List(request, _) = command else { return Err(TestCaseError::fail("not loading")) };
                    let entries = (0..id).map(entry).collect::<Result<Vec<_>, _>>()?;
                    Event::Listed(request, Ok(Listing { entries, ..Listing::default() }))
                }
                3 => Event::Select(vec![key.clone(), entry(1)?.key()]),
                4 => Event::Activate(key.clone()),
                5 => Event::GoTo(Path::parse("/other")?),
                _ => Event::ViewChanged(ViewMode::List),
            };
            let before = state.entries().iter().find(|e| e.key() == key).map(|e| e.entry.stamp);
            let (next, command) = step(state, event);
            if op == 4 {
                let expected = before.map_or(Command::None, |stamp| Command::Open(path.join(&key.name), stamp));
                prop_assert_eq!(command, expected);
            }
            state = next;
            let listed: BTreeSet<_> = state.entries().iter().map(Item::key).collect();
            prop_assert!(state.selection.is_subset(&listed));
            if op <= 2 {
                prop_assert_eq!(&state.selection, &old.intersection(&listed).cloned().collect());
            } else if op == 3 {
                let requested = BTreeSet::from([key, entry(1)?.key()]);
                prop_assert_eq!(&state.selection, &requested.intersection(&listed).cloned().collect());
            }
        }
    }

    #[test]
    fn fl3_sort_is_total(input in prop::collection::btree_map(
        "[aAbBéÉ]{1,4}(\\.[aAbB])?", (0..3u8, 0..4u64, 0..4u64, any::<u16>()), 1..26
    )) {
        let mut entries = Vec::new();
        let mut shuffled = Vec::new();
        for (name, (kind, bytes, millis, rank)) in input {
            let kind = match kind { 0 => EntryKind::Folder, 1 => EntryKind::File, _ => EntryKind::Link };
            let entry = item(Name::new(&name)?, u64::try_from(entries.len())?, kind, bytes, millis);
            shuffled.push((rank, entry.clone()));
            entries.push(entry);
        }
        shuffled.sort_by_key(|(rank, _)| *rank);
        let permuted: Vec<_> = shuffled.into_iter().map(|(_, e)| e).collect();
        for field in [SortField::Name, SortField::Size, SortField::Modified, SortField::Type] {
            for descending in [false, true] {
                for folders_first in [false, true] {
                    let sort = Sort { field, descending, folders_first };
                    let mut a = entries.clone();
                    let mut b = permuted.clone();
                    sort.apply(&mut a);
                    sort.apply(&mut b);
                    prop_assert_eq!(&a, &b);
                    // For every pair, including non-neighbours, the ranking alone must agree
                    // with the whole listing even if the pair arrived in the other order.
                    for (i, last) in a.iter().enumerate() {
                        for first in a.iter().take(i) {
                            let mut pair = [last.clone(), first.clone()];
                            sort.apply(&mut pair);
                            prop_assert_eq!(pair, [first.clone(), last.clone()]);
                        }
                    }
                    for (left, right) in a.iter().zip(a.iter().skip(1)) {
                        let (l, r) = (&left.entry, &right.entry);
                        if folders_first && (l.kind == EntryKind::Folder) != (r.kind == EntryKind::Folder) {
                            prop_assert_eq!(l.kind, EntryKind::Folder);
                            continue;
                        }
                        let (l, r) = if descending { (r, l) } else { (l, r) };
                        let order = match field {
                            SortField::Name => l.name.as_str().to_lowercase().cmp(&r.name.as_str().to_lowercase()),
                            SortField::Size => l.size.cmp(&r.size),
                            SortField::Modified => l.mtime.cmp(&r.mtime),
                            SortField::Type => {
                                let kind = |e: &Entry| match e.kind {
                                    EntryKind::Folder => (0, None),
                                    EntryKind::File => (1, e.name.as_str().split('.').nth(1).map(str::to_lowercase)),
                                    EntryKind::Link => (2, None),
                                };
                                kind(l).cmp(&kind(r))
                            }
                        };
                        prop_assert!(!order.is_gt());
                    }
                }
            }
        }
        let mut expected = entries.clone();
        expected.sort_by_key(|e| (e.entry.kind != EntryKind::Folder, e.entry.name.as_str().to_lowercase()));
        Sort::default().apply(&mut entries);
        prop_assert_eq!(entries, expected);
    }
}

proptest! {
    #[test]
    fn fl3_folder_total_sorts_against_file_bytes(total in any::<u64>(), bytes in any::<u64>(), descending in any::<bool>()) {
        let mut folder = item(Name::new("folder")?, 1, EntryKind::Folder, 0, 0);
        folder.contents = Some(Contents::Aggregate(Size::new(total)));
        let file = item(Name::new("file")?, 2, EntryKind::File, bytes, 0);
        let mut pair = [folder, file];
        Sort { field: SortField::Size, descending, folders_first: false }.apply(&mut pair);
        let folder_first = if descending { total >= bytes } else { total < bytes };
        prop_assert_eq!(pair.first().map(|i| i.entry.kind == EntryKind::Folder), Some(folder_first));
    }

    #[test]
    fn fl2_arrow_keys_stay_in_the_listing(len in 0..32u64, list in any::<bool>(), tape in prop::collection::vec(
        prop_oneof![Just("Left"), Just("Right"), Just("Up"), Just("Down")], 1..64)) {
        let (loading, Command::List(id, _)) = step(State::default(), Event::GoTo(Path::root())) else {
            return Err(TestCaseError::fail("missing root request"));
        };
        let mut listing = Listing::default();
        for n in 0..len {
            listing.entries.push(item(Name::new(&format!("file-{n}"))?, n, EntryKind::File, n, 0));
        }
        let mut state = step(loading, Event::Listed(id, Ok(listing))).0;
        if list {
            state = step(state, Event::ViewChanged(ViewMode::List)).0;
        }
        let WindowView::Browser(view) = view(&state)? else {
            return Err(TestCaseError::fail("missing listing"));
        };
        let controls = controls::Controls::new(&state, &view)?;
        for key in tape {
            let chord = alder_command::Chord::parse(key)?;
            if list && matches!(key, "Left" | "Right") {
                prop_assert!(controls.resolve(&chord, true).is_none());
                continue;
            }
            let Some(id) = controls.resolve(&chord, true) else {return Err(TestCaseError::fail("missing shortcut"))};
            if let Some(event) = controls.event(&state, id) {
                state = step(state, event).0;
            }
            prop_assert_eq!(state.selection().len(), usize::from(len != 0));
            for key in state.selection() {
                prop_assert!(state.entries().iter().any(|item| item.key() == *key));
            }
        }
    }
}

proptest! {
    #[test]
    fn fl4_places_follow_groves(script in prop::collection::vec((any::<u16>(), any::<bool>()), 0..12)) {
        use groves_core::{fake::FakeGroves, port::{Groves, Row}};
        use alder_view::{Lead, RowId, Text, Tone, Trailing};
        let home = Path::parse("/home/example")?;
        let places = Places {
            home: Some(home.clone()),
            network: vec![(RowId::new("network-share")?, Text::new("Share"))],
            trash_count: Some(3),
            ..Places::default()
        };
        let state = step(State::default(), Event::PlacesChanged(places)).0;
        let state = step(state, Event::GoTo(home)).0;
        let WindowView::Browser(original) = view(&state)? else {
            return Err(TestCaseError::fail("missing Home"));
        };
        let rows: Vec<_> = script.into_iter().enumerate().map(|(i, (name, running))| Row {
            name: format!("g{name}-{i}"),
            image: "fedora:45".into(),
            state: if running { "running" } else { "stopped" }.into(),
            updates: -1,
            is_default: false,
        }).collect();
        let service = FakeGroves::new("/home/example/Groves", &rows);
        let snapshot = groves::snapshot(&service)?;
        let state = step(state, Event::GrovesChanged(snapshot)).0;
        let WindowView::Browser(active) = view(&state)? else {
            return Err(TestCaseError::fail("lost Home"));
        };
        let sections = active.sidebar.sections();
        let section = sections.iter().find(|s| s.heading == Some(Text::new("Groves")));
        prop_assert_eq!(section.is_some(), !rows.is_empty());
        if let Some(section) = section {
            prop_assert_eq!(section.rows.len(), rows.len());
            for (row, info) in section.rows.iter().zip(service.list()?) {
                prop_assert_eq!(row.title.as_str(), info.name.as_str());
                prop_assert!(matches!(row.lead, Lead::Grove(m, d)
                    if m.letter() == info.monogram && d.token() == info.dye.token()));
                let tone = if info.state.word() == "running" { Tone::Ok } else { Tone::Neutral };
                prop_assert_eq!(&row.trailing, &Trailing::Dot(tone));
            }
        }
        let other: Vec<_> = sections.iter().filter(|s| s.heading != Some(Text::new("Groves"))).cloned().collect();
        prop_assert_eq!(other, original.sidebar.sections());
        let unavailable = groves::snapshot(&FakeGroves::unavailable())?;
        let absent = step(state, Event::GrovesChanged(unavailable)).0;
        prop_assert_eq!(view(&absent)?, WindowView::Browser(original));
        prop_assert!(service.requests().is_empty());
    }
}

proptest! {
    #[test]
    fn project_changes_count_each_path_once_and_skip_ignored_files(states in prop::collection::vec(0..6u8, 0..90)) {
        use project::{Change, Changes, Mark};
        let mut paths = std::collections::BTreeMap::new();
        for (n, state) in states.iter().enumerate() {
            let change = match state {
                0 => Change::Ignored,
                1 => Change::Added.followed_by(Change::Modified),
                2 => Change::Untracked,
                3 => Change::Modified,
                4 => Change::Conflict.followed_by(Change::Deleted),
                _ => Change::Deleted,
            };
            if *state == 4 { prop_assert_eq!(change, Change::Conflict); }
            prop_assert!(Mark::File(change).badge().is_none_or(|(_, tone)| tone != alder_view::Tone::Accent));
            paths.insert(format!("src/sub/{n}"), change);
        }
        let changes = Changes::collect(paths).ok_or_else(|| TestCaseError::fail("invalid paths"))?;
        prop_assert_eq!(changes.new, states.iter().filter(|&&s| s == 1 || s == 2).count());
        prop_assert_eq!(changes.changed, states.iter().filter(|&&s| s >= 3).count());
        let total = states.iter().filter(|&&s| s != 0).count();
        prop_assert_eq!(changes.marks.get(&Name::new("src")?).copied(), (total != 0).then_some(Mark::Inside(total)));
    }
}

proptest! {
    #[test]
    fn grove_header_requires_the_exact_confirmed_home(under in any::<bool>(), matching in any::<bool>(), available in any::<bool>(), name in "[a-z]{1,9}") {
        use groves_core::{fake::FakeGroves, port::Row};
        let root = if matching { "/home/example/Groves" } else { "/home/other/Groves" };
        let port = FakeGroves::new(root, &[Row{name: name.clone(), image: "fedora:45".into(), state: "running".into(), updates: -1, is_default:false}]);
        let places = Places { home: Some(Path::parse("/home/example")?), groves: if available {groves::snapshot(&port)?} else {None}, ..Places::default() };
        let state = step(State::default(),Event::PlacesChanged(places)).0;
        let suffix = if under { "/src" } else { "" };
        let path = Path::parse(&format!("/home/example/Groves/{name}{suffix}"))?;
        let (state, Command::List(id,_)) = step(state, Event::GoTo(path)) else {return Err(TestCaseError::fail("no listing"))};
        prop_assert!(state.doors(None).is_none());
        let state = step(state, Event::Listed(id, Ok(Listing::default()))).0;
        prop_assert_eq!(state.doors(None).is_some(), matching && available && !under);
    }
}

// Each oracle is an isolated browser receiving only that tab's subsequence.
// Compare the entire branch after every step, including the parked histories.
fn same_history(tab: &tabs::Tab, oracle: &State) -> bool {
    tab.current == oracle.tab.current
        && tab.back == oracle.tab.back
        && tab.forward == oracle.tab.forward
        && tab.mode == oracle.tab.mode
}

proptest! {
    #[test]
    fn fl1_interleaved_tabs(tape in prop::collection::vec((0..10u8, 0..12usize), 1..80)) {
        let initial = step(State::default(), Event::GoTo(Path::root())).0;
        let mut state = initial.clone();
        let mut histories = BTreeMap::from([(state.active_tab(), initial)]);
        let mut active = state.active_tab();
        let mut seen = BTreeSet::from([active]);
        for (op, n) in tape {
            let path = Path::parse(&format!("/place/{n}"))?;
            let target = *histories.keys().nth(n % histories.len()).ok_or_else(|| TestCaseError::fail("lost all tabs"))?;
            match op {
                0 | 1 => {
                    state = step(state, Event::NewTab(path.clone())).0;
                    active = state.active_tab();
                    prop_assert!(seen.insert(active));
                    histories.insert(active, step(State::default(), Event::GoTo(path)).0);
                }
                2 => {
                    state = step(state, Event::FocusTab(target)).0;
                    active = target;
                }
                3 if histories.len() > 1 => {
                    histories.remove(&target);
                    state = step(state, Event::CloseTab(target)).0;
                    if target == active {
                        active = *histories.keys().find(|&&id| id > target).or_else(|| histories.keys().last()).ok_or_else(|| TestCaseError::fail("no neighbour"))?;
                    }
                    prop_assert_eq!(step(state.clone(), Event::FocusTab(target)), (state.clone(), Command::None));
                }
                _ => {
                    let event = match op {
                        4 => Event::Back,
                        5 => Event::Forward,
                        6 => Event::Up,
                        7 => Event::ViewChanged(if n.is_multiple_of(2) { ViewMode::List } else { ViewMode::Grid }),
                        _ => Event::GoTo(path),
                    };
                    let oracle = histories.remove(&active).ok_or_else(|| TestCaseError::fail("lost oracle"))?;
                    histories.insert(active, step(oracle, event.clone()).0);
                    state = step(state, event).0;
                }
            }
            prop_assert_eq!(state.active_tab(), active);
            prop_assert_eq!(state.parked.len() + 1, histories.len());
            for (&id, oracle) in &histories {
                let tab = if id == active { &state.tab } else { state.parked.get(&id).ok_or_else(|| TestCaseError::fail("lost tab"))? };
                prop_assert!(same_history(tab, oracle));
                if !tab.back.is_empty() {
                    let focused = step(state.clone(), Event::FocusTab(id)).0;
                    let back = step(focused, Event::Back).0;
                    prop_assert_eq!(back.current(), oracle.tab.back.last());
                    let returned = step(back, Event::Forward).0;
                    prop_assert!(same_history(&returned.tab, oracle));
                }
            }
        }
    }
}

#[test]
fn fl1_shared_history_mutant_is_detected() -> Result<(), alder_fileops::PathError> {
    let initial = step(State::default(), Event::GoTo(Path::root())).0;
    let first = step(initial, Event::GoTo(Path::parse("/child")?)).0;
    let second = step(State::default(), Event::GoTo(Path::parse("/child")?)).0;
    let mut shared = second.tab.clone();
    shared.back.clone_from(&first.tab.back);
    assert!(!same_history(&shared, &second));
    Ok(())
}
