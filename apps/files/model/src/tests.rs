use super::*;
use alder_fileops::{FileSpec, GroveName, MemFs, Tree, Watch};
use alder_view::{Lead, RowId, Text, Tone, Trailing};
use std::error::Error;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

fn browser(state: &State) -> TestResult<Box<BrowserView>> {
    match view(state)? {
        WindowView::Browser(v) => Ok(v),
        WindowView::Empty(_) => Err("expected a browser".into()),
    }
}

fn list(command: Command) -> TestResult<(RequestId, Path)> {
    match command {
        Command::List(id, path) => Ok((id, path)),
        other => Err(format!("expected List, got {other:?}").into()),
    }
}

#[test]
fn the_empty_model_says_no_folder_is_open() -> TestResult {
    let WindowView::Empty(v) = view(&fixtures::no_folder())? else {
        return Err("expected empty".into());
    };
    assert_eq!(v.title.as_str(), "No folder open");
    assert!(v.actions.is_empty());
    assert!(fixtures::named("unknown")?.is_none());
    Ok(())
}

#[test]
fn starting_changes_nothing_and_asks_for_nothing() {
    let (next, command) = step(fixtures::no_folder(), Event::Started);
    assert_eq!(next, fixtures::no_folder());
    assert_eq!(command, Command::None);
}

#[test]
fn home_matches_the_grid_and_status_in_15_files_home() -> TestResult {
    let (state, fs) = fixtures::home()?;
    assert_eq!(fixtures::named("home")?, Some(state.clone()));
    let v = browser(&state)?;
    assert_eq!(fs.list(&v.path)?.len(), 17);
    assert_eq!(v.title.as_str(), "Home");
    assert_eq!(v.mode, ViewMode::Grid);
    assert_eq!(v.sort, Sort::default());
    assert!(v.can_go_back && !v.can_go_forward && v.can_go_up);
    assert_eq!(v.load, Load::Idle);
    assert_eq!(
        v.status.to_string(),
        "9 folders, 8 files · 212 GB free of 512 GB"
    );
    assert_eq!(
        v.selection.ok_or("no selection")?.to_string(),
        "“Pictures” selected, 1,206 items"
    );
    let expected = [
        ("Desktop", "Empty"),
        ("Documents", "38 items"),
        ("Downloads", "6 items"),
        ("Groves", "4 groves"),
        ("Music", "214 items"),
        ("Pictures", "1,206 items"),
        ("Projects", "9 repositories"),
        ("Public", "Empty"),
        ("Videos", "17 items"),
        ("budget-2027.ods", "48 KB"),
        ("cv-rowan-2026.pdf", "96 KB"),
        ("fonts-backup.zip", "86 MB"),
        ("keymap.svg", "18 KB"),
        ("rowan.jpg", "2.1 MB"),
        ("tax-return-2025.pdf", "412 KB"),
        ("todo.txt", "1 KB"),
        ("tram-28.mov", "212 MB"),
    ];
    assert_eq!(v.entries.len(), expected.len());
    for (entry, (name, detail)) in v.entries.iter().zip(expected) {
        assert_eq!(entry.key.name.as_str(), name);
        assert_eq!(entry.label.as_str(), name);
        assert_eq!(entry.selected, name == "Pictures");
        assert_eq!(entry.starred, name == "Projects");
        assert_eq!(entry.secondary.ok_or("missing detail")?.to_string(), detail);
        if entry.kind == EntryKind::File {
            assert_eq!(entry.modified.to_string(), "Today, 08:02");
        }
    }
    Ok(())
}

#[test]
fn home_sidebar_includes_the_callers_places_in_order() -> TestResult {
    let (state, _) = fixtures::home()?;
    let v = browser(&state)?;
    let sidebar = &v.sidebar;
    assert_eq!(sidebar.selected(), Some(&RowId::new("home")?));
    let [pinned, groves, devices, network, trash] = sidebar.sections() else {
        return Err("missing sections".into());
    };
    let titles = |s: &alder_view::Section| {
        s.rows
            .iter()
            .map(|r| r.title.as_str().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        titles(pinned),
        [
            "Home",
            "Recents",
            "Starred",
            "Projects",
            "Downloads",
            "Pictures"
        ]
    );
    assert_eq!(groves.heading, Some(Text::new("Groves")));
    assert_eq!(titles(groves), ["work", "rust", "sandbox", "data"]);
    for (row, (letter, tone)) in groves.rows.iter().zip([
        ('U', Tone::Ok),
        ('F', Tone::Ok),
        ('A', Tone::Neutral),
        ('D', Tone::Neutral),
    ]) {
        assert!(matches!(row.lead, Lead::Grove(m, _) if m.letter() == letter));
        assert_eq!(row.trailing, Trailing::Dot(tone));
    }
    assert_eq!(titles(devices), ["This computer", "KINGSTON"]);
    let [laptop, usb] = devices.rows.as_slice() else {
        return Err("missing devices".into());
    };
    assert_eq!(laptop.trailing, Trailing::Text(Text::new("212 GB free")));
    assert!(
        matches!(&usb.trailing, Trailing::Action(a) if a.label.as_str() == "Eject KINGSTON" && a.enabled)
    );
    assert_eq!(titles(network), ["nas · Photos", "Connect to server…"]);
    assert_eq!(titles(trash), ["Trash"]);
    assert_eq!(
        trash.rows.first().map(|r| &r.trailing),
        Some(&Trailing::Count(12))
    );
    let mut places = state.places.clone();
    places.groves = None;
    let no_groves = browser(&step(state, Event::PlacesChanged(places)).0)?;
    assert_eq!(
        no_groves.sidebar.sections().iter().collect::<Vec<_>>(),
        [pinned, devices, network, trash]
    );
    Ok(())
}

#[test]
fn activation_up_and_a_new_branch_of_history() -> TestResult {
    let (state, _) = fixtures::home()?;
    let home = state.current().ok_or("no home")?.clone();
    let key = state.selection().first().ok_or("no selection")?.clone();
    let (inside, cmd) = step(state, Event::Activate(key.clone()));
    assert_eq!(list(cmd)?.1, home.join(&key.name));
    assert!(inside.entries().is_empty() && inside.selection().is_empty());
    let (back, cmd) = step(inside.clone(), Event::Back);
    assert_eq!(list(cmd)?.1, home);
    assert!(browser(&back)?.can_go_forward);
    let (root, cmd) = step(back, Event::GoTo(Path::root()));
    assert_eq!(list(cmd)?.1, Path::root());
    assert_eq!(
        step(root.clone(), Event::Forward),
        (root.clone(), Command::None)
    );
    assert_eq!(step(root.clone(), Event::Up), (root, Command::None));
    assert_eq!(list(step(inside, Event::Up).1)?.1, home);
    Ok(())
}

#[test]
fn stale_success_and_failure_cannot_replace_the_current_answer() -> TestResult {
    let path = Path::root();
    let (state, first) = step(State::default(), Event::GoTo(path.clone()));
    let (state, second) = step(state, Event::GoTo(path.clone()));
    let (state, latest) = step(state, Event::GoTo(path.clone()));
    let stale = Event::Listed(list(first)?.0, Err(FsError::Io));
    assert_eq!(step(state.clone(), stale), (state.clone(), Command::None));
    let error = FsError::PermissionDenied(path);
    let (state, cmd) = step(state, Event::Listed(list(latest)?.0, Err(error.clone())));
    assert_eq!(cmd, Command::None);
    assert_eq!(browser(&state)?.load, Load::Failed(error));
    let stale = Event::Listed(list(second)?.0, Ok(Listing::default()));
    assert_eq!(step(state.clone(), stale), (state, Command::None));
    Ok(())
}

#[test]
fn watch_refresh_keeps_only_surviving_entries_and_does_not_add_history() -> TestResult {
    let mut fs = MemFs::build()
        .file("/a/keep", FileSpec::text("a"))
        .file("/a/replace", FileSpec::text("b"))
        .finish()?;
    let path = Path::parse("/a")?;
    let watch = fs.watch(&path)?;
    let (state, cmd) = step(State::default(), Event::GoTo(path.clone()));
    let (state, _) = step(
        state,
        Event::Listed(list(cmd)?.0, Ok(fixtures::listing(&fs, &path)?)),
    );
    let keys = state.entries().iter().map(Item::key).collect::<Vec<_>>();
    let [keep, replace] = keys.as_slice() else {
        return Err("missing listing".into());
    };
    let (mut state, _) = step(state, Event::Select(keys.clone()));
    assert_eq!(
        browser(&state)?
            .selection
            .ok_or("no selection")?
            .to_string(),
        "2 selected, 2 B"
    );
    let other = Event::Changed(
        state.request(),
        Change::Gone {
            path: Path::parse("/another/file")?,
        },
    );
    assert_eq!(step(state.clone(), other), (state.clone(), Command::None));
    fs.outside_write(&path.join(&keep.name), b"new bytes")?;
    fs.outside_remove(&path.join(&replace.name))?;
    fs.outside_write(&path.join(&replace.name), b"new file")?;
    let changes = watch.drain();
    assert!(!changes.is_empty());
    for change in changes {
        let watched = state.request();
        let (loading, cmd) = step(state, Event::Changed(watched, change));
        let (id, folder) = list(cmd)?;
        assert_eq!(folder, path);
        state = step(
            loading,
            Event::Listed(id, Ok(fixtures::listing(&fs, &folder)?)),
        )
        .0;
    }
    assert_eq!(state.selection(), &BTreeSet::from([keep.clone()]));
    assert_eq!(
        step(state.clone(), Event::Activate(replace.clone())).1,
        Command::None
    );
    assert!(!browser(&state)?.can_go_back);
    let sort = Sort {
        field: SortField::Size,
        descending: true,
        folders_first: false,
    };
    let state = step(state, Event::SortChanged(sort)).0;
    let state = step(state, Event::ViewChanged(ViewMode::List)).0;
    let v = browser(&state)?;
    assert_eq!(v.mode, ViewMode::List);
    assert_eq!(v.sort, sort);
    assert_eq!(
        v.selection.ok_or("no selection")?.to_string(),
        "“keep” selected, 9 B"
    );
    let target = path.join(&keep.name);
    let stamp = fs.stat(&target)?.stamp;
    assert_eq!(
        step(state.clone(), Event::Activate(keep.clone())).1,
        Command::Open(target, stamp)
    );
    let (state, cmd) = step(state, Event::GoTo(path));
    let (failed, _) = step(state, Event::Listed(list(cmd)?.0, Err(FsError::Io)));
    assert!(failed.entries().is_empty() && failed.selection().is_empty());
    Ok(())
}

#[test]
fn folder_counts_are_not_file_sizes() {
    assert_eq!(Secondary::Folder(Contents::Items(1)).to_string(), "1 item");
    assert_eq!(
        Secondary::Folder(Contents::Items(1_234_567)).to_string(),
        "1,234,567 items"
    );
    assert_eq!(
        Secondary::Folder(Contents::Groves(1)).to_string(),
        "1 grove"
    );
    assert_eq!(
        Secondary::Folder(Contents::Repositories(1)).to_string(),
        "1 repository"
    );
    assert_eq!(
        Status {
            folders: 1,
            files: 1,
            space: None
        }
        .to_string(),
        "1 folder, 1 file"
    );
}

#[test]
fn aliases_have_separate_selection_and_activation_targets() -> TestResult {
    let fs = MemFs::build()
        .file("/a", FileSpec::text("one inode"))
        .finish()?;
    let first = fs.stat(&Path::parse("/a")?)?;
    let second = Entry {
        name: Name::new("b")?,
        ..first.clone()
    };
    let stamp = first.stamp;
    let alias = Item::from(second);
    let key = alias.key();
    let (state, cmd) = step(State::default(), Event::GoTo(Path::root()));
    let listing = Listing {
        entries: vec![Item::from(first), alias],
        ..Listing::default()
    };
    let state = step(state, Event::Listed(list(cmd)?.0, Ok(listing))).0;
    let state = step(state, Event::Select(vec![key.clone()])).0;
    assert_eq!(
        browser(&state)?.selection,
        Some(Selection::One(
            key.name.clone(),
            Some(Secondary::Size(messages::bytes(stamp.size)))
        ))
    );
    assert_eq!(
        step(state, Event::Activate(key)).1,
        Command::Open(Path::parse("/b")?, stamp)
    );
    Ok(())
}

#[test]
fn a_superseded_read_cannot_repopulate_a_folder_even_after_returning() -> TestResult {
    let (home, fs) = fixtures::home()?;
    let path = home.current().ok_or("no home")?.clone();
    let (loading, cmd) = step(home, Event::GoTo(path.clone()));
    let stale = Event::Listed(list(cmd)?.0, Ok(fixtures::listing(&fs, &path)?));
    let away = step(loading, Event::Up).0;
    let (back, cmd) = step(away, Event::Back);
    let (request, folder) = list(cmd)?;
    assert_eq!(folder, path);
    assert_eq!(step(back.clone(), stale), (back.clone(), Command::None));
    assert!(back.entries().is_empty());
    assert_eq!(browser(&back)?.load, Load::Loading(request));
    Ok(())
}

fn controls_for(state: &State) -> TestResult<controls::Controls> {
    Ok(controls::Controls::new(state, browser(state)?.as_ref())?)
}

#[test]
fn home_controls_expose_only_the_fixture_destinations() -> TestResult {
    use alder_command::CommandId;
    let (state, fs) = fixtures::home()?;
    let controls = controls_for(&state)?;
    let home = state.current().ok_or("no home")?.clone();
    assert_eq!(controls.crumb(0), Some(Event::GoTo(home.clone())));
    assert_eq!(controls.crumb(1), None);
    assert_eq!(controls.places.selected(), Some(&RowId::new("home")?));
    assert_eq!(controls.foot.selected(), None);
    let [trash] = controls.foot.sections() else {
        return Err("expected pinned Trash".into());
    };
    assert!(matches!(trash.rows.as_slice(), [row] if row.id.as_str() == "trash" && row.enabled));
    for tool in controls
        .header
        .leading
        .iter()
        .chain(&controls.header.trailing)
    {
        let id = CommandId::new(tool.action.id.as_str())?;
        assert_eq!(
            tool.action.enabled,
            matches!(id.as_str(), "back" | "grid" | "list" | "tab.new")
        );
        assert_eq!(controls.event(&state, &id).is_some(), tool.action.enabled);
    }
    for row in controls.places.sections().iter().flat_map(|s| &s.rows) {
        let event = controls.place(&row.id);
        let id = CommandId::new(format!("place.{}", row.id.as_str()))?;
        assert_eq!(event, controls.event(&state, &id));
        assert_eq!(event.is_some(), row.enabled);
        if let Some(event) = event {
            let (next, cmd) = step(state.clone(), event);
            let (_, path) = list(cmd)?;
            fs.list(&path)?;
            let next = controls_for(&next)?;
            assert_eq!(next.places.selected(), Some(&row.id));
            assert_eq!(next.foot.selected(), None);
        } else {
            assert!(matches!(
                row.id.as_str(),
                "recent" | "starred" | "nas" | "connect"
            ));
        }
    }
    Ok(())
}

#[test]
fn keyboard_navigation_uses_live_selection_and_history() -> TestResult {
    use alder_command::Chord;
    let (mut state, fs) = fixtures::home()?;
    let controls = controls_for(&state)?;
    assert!(
        controls
            .resolve(&Chord::parse("Alt+Right")?, true)
            .is_none()
    );
    for (key, target) in [
        ("Down", "fonts-backup.zip"),
        ("Left", "cv-rowan-2026.pdf"),
        ("Up", "Music"),
        ("Right", "Pictures"),
    ] {
        let chord = Chord::parse(key)?;
        assert!(controls.resolve(&chord, false).is_none());
        let id = controls
            .resolve(&chord, true)
            .ok_or("missing grid shortcut")?;
        let event = controls.event(&state, id).ok_or("no selection event")?;
        state = step(state, event).0;
        assert_eq!(
            state.selection().first().map(|key| key.name.as_str()),
            Some(target)
        );
        assert_eq!(state.selection_summary(), browser(&state)?.selection);
    }
    let home = state.current().ok_or("no home")?.clone();
    for (key, target) in [
        ("Enter", "Pictures"),
        ("Backspace", "Home"),
        ("Alt+Left", "Pictures"),
        ("Alt+Right", "Home"),
    ] {
        let controls = controls_for(&state)?;
        let id = controls
            .resolve(&Chord::parse(key)?, key == "Enter")
            .ok_or("missing navigation shortcut")?;
        let event = controls
            .event(&state, id)
            .ok_or("missing navigation event")?;
        let (loading, cmd) = step(state, event);
        let (request, path) = list(cmd)?;
        state = step(
            loading,
            Event::Listed(request, Ok(fixtures::listing(&fs, &path)?)),
        )
        .0;
        assert_eq!(browser(&state)?.title.as_str(), target);
        assert_eq!(
            controls_for(&state)?.crumb(0),
            Some(Event::GoTo(home.clone()))
        );
        assert!(state.selection().is_empty());
    }
    Ok(())
}

#[test]
fn project_list_matches_15b_metadata_in_fl3_order() -> TestResult {
    let (state, fs) = fixtures::project()?;
    let view = browser(&state)?;
    assert_eq!(view.mode, ViewMode::List);
    assert_eq!(view.sidebar.selected(), Some(&RowId::new("projects")?));
    assert_eq!((view.status.folders, view.status.files), (7, 7));
    assert_eq!(
        view.selection.ok_or("missing selection")?.to_string(),
        "“README.md” selected, 8.4 KB"
    );
    let expected = [
        (".github", "3 items", "9 Dec"),
        ("crates", "6 items", "Today, 07:40"),
        ("design", "9 items", "Today, 08:02"),
        ("docs", "31 items", "Yesterday, 00:00"),
        ("image", "12 items", "10 Dec"),
        ("target", "18.2 GB", "Today, 08:13"),
        ("tools", "6 items", "Today, 06:51"),
        (".gitignore", "212 B", "4 Nov"),
        ("Cargo.lock", "96 KB", "Today, 07:40"),
        ("Cargo.toml", "1.2 KB", "Today, 07:40"),
        ("CONTRIBUTING.md", "3.1 KB", "28 Nov"),
        ("Justfile", "640 B", "Today, 07:58"),
        ("LICENSE", "35 KB", "2 Nov"),
        ("README.md", "8.4 KB", "Today, 08:02"),
    ];
    assert_eq!(view.entries.len(), expected.len());
    for (entry, (name, detail, date)) in view.entries.iter().zip(expected) {
        assert_eq!(entry.key.name.as_str(), name);
        assert_eq!(entry.secondary.ok_or("missing size")?.to_string(), detail);
        assert_eq!(entry.modified.to_string(), date);
        assert_eq!(entry.selected, name == "README.md");
    }
    let target = view.path.join(&Name::new("target")?);
    let children = fs.list(&target)?;
    assert!(matches!(children.as_slice(), [item] if item.size.bytes() == 18_200_000_000));
    let (loading, cmd) = step(state.clone(), Event::GoTo(view.path.clone()));
    let (id, path) = list(cmd)?;
    let refreshed = step(
        loading,
        Event::Listed(id, Ok(fixtures::listing(&fs, &path)?)),
    )
    .0;
    assert_eq!(refreshed.entries(), state.entries());
    Ok(())
}

#[test]
fn list_headers_sort_model_entries_and_switches_keep_selection() -> TestResult {
    use alder_command::{Chord, CommandId};
    let (mut state, _) = fixtures::project()?;
    let selection = state.selection().clone();
    let controls = controls_for(&state)?;
    let up = controls
        .resolve(&Chord::parse("Up")?, true)
        .ok_or("no up")?;
    let above = step(state.clone(), controls.event(&state, up).ok_or("no row")?).0;
    assert_eq!(
        above.selection().first().map(|key| key.name.as_str()),
        Some("LICENSE")
    );
    for (action, first, last) in [
        ("sort.size", ".github", "Cargo.lock"),
        ("sort.size", "target", ".gitignore"),
        ("sort.modified", ".github", "README.md"),
        ("sort.modified", "target", "LICENSE"),
        ("sort.name", ".github", "README.md"),
        ("sort.name", "tools", ".gitignore"),
    ] {
        let event = controls
            .event(&state, &CommandId::new(action)?)
            .ok_or("missing sort")?;
        state = step(state, event).0;
        assert_eq!(
            state.entries().first().map(|item| item.entry.name.as_str()),
            Some(first)
        );
        assert_eq!(
            state.entries().last().map(|item| item.entry.name.as_str()),
            Some(last)
        );
        let entries = state.entries().to_vec();
        for mode in ["grid", "list"] {
            let event = controls_for(&state)?
                .event(&state, &CommandId::new(mode)?)
                .ok_or("missing switch")?;
            state = step(state, event).0;
            assert_eq!(state.entries(), entries);
            assert_eq!(state.selection(), &selection);
            let controls = controls_for(&state)?;
            assert_eq!(
                controls
                    .header
                    .trailing
                    .iter()
                    .filter(|t| t.active)
                    .map(|t| t.action.id.as_str())
                    .collect::<Vec<_>>(),
                [mode]
            );
        }
    }
    Ok(())
}

#[test]
fn size_sort_uses_unrounded_totals_but_not_child_counts() -> TestResult {
    let (state, _) = fixtures::project()?;
    let mut folders = state
        .entries()
        .iter()
        .filter(|i| i.entry.kind == EntryKind::Folder)
        .cloned()
        .collect::<Vec<_>>();
    let Some(mut larger) = folders
        .iter()
        .find(|i| i.entry.name.as_str() == "target")
        .cloned()
    else {
        return Err("missing target".into());
    };
    larger.entry.name = Name::new("another")?;
    larger.contents = Some(Contents::Aggregate(alder_fileops::Size::new(
        18_200_000_001,
    )));
    assert_eq!(
        Secondary::for_item(&larger)
            .ok_or("missing total")?
            .to_string(),
        "18.2 GB"
    );
    folders.push(larger);
    Sort {
        field: SortField::Size,
        ..Sort::default()
    }
    .apply(&mut folders);
    assert_eq!(
        folders
            .iter()
            .map(|i| i.entry.name.as_str())
            .collect::<Vec<_>>(),
        [
            ".github", "crates", "design", "docs", "image", "tools", "target", "another"
        ]
    );
    Ok(())
}

#[test]
fn local_devices_show_available_space_even_on_removable_media() -> TestResult {
    let (mut state, _) = fixtures::home()?;
    state.places.show_eject = false;
    let view = browser(&state)?;
    let devices = view
        .sidebar
        .sections()
        .iter()
        .find(|s| s.heading.as_ref().is_some_and(|h| h.as_str() == "Devices"))
        .ok_or("missing devices")?;
    assert!(state.places.volumes.iter().any(|v| v.ejectable));
    for (row, volume) in devices.rows.iter().zip(&state.places.volumes) {
        assert_eq!(
            row.trailing,
            Trailing::Text(Text::new(format!("{} free", messages::bytes(volume.free))))
        );
    }
    Ok(())
}

#[test]
fn a_blank_mount_name_cannot_hide_the_entire_listing() -> TestResult {
    let (mut state, _) = fixtures::home()?;
    let volume = state.places.volumes.first_mut().ok_or("missing volume")?;
    volume.label = Name::new("   ")?;
    let id = RowId::new(format!("volume-{}", volume.id.get()))?;
    let mount = volume.mount.clone();
    let controls = controls_for(&state)?;
    assert_eq!(controls.place(&id), Some(Event::GoTo(mount)));
    Ok(())
}

#[test]
fn failed_reads_are_not_empty_folders_and_unknown_trash_has_no_count() -> TestResult {
    let path = Path::parse("/example")?;
    let (state, cmd) = step(State::default(), Event::GoTo(path.clone()));
    let (request, _) = list(cmd)?;
    let pending = browser(&state)?;
    assert!(pending.status_line().is_none());
    let trash = pending
        .sidebar
        .sections()
        .last()
        .and_then(|s| s.rows.first())
        .ok_or("missing Trash")?;
    assert_eq!(trash.id, RowId::new("trash")?);
    assert_eq!(trash.trailing, Trailing::None);
    let error = FsError::PermissionDenied(path);
    let failed = step(state.clone(), Event::Listed(request, Err(error.clone()))).0;
    let view = browser(&failed)?;
    assert_eq!(view.load, Load::Failed(error));
    assert!(view.status_line().is_none());
    let empty = step(state, Event::Listed(request, Ok(Listing::default()))).0;
    assert_eq!(
        browser(&empty)?.status_line().as_deref(),
        Some("0 folders, 0 files")
    );
    Ok(())
}

#[test]
fn grove_watch_refreshes_order_and_state_without_overwriting_pending_folder_or_volumes()
-> TestResult {
    use groves_core::{
        fake::FakeGroves,
        port::{GroveState, Groves, Row},
    };
    use std::{cell::RefCell, rc::Rc};
    let row = |name: &str, state: &str| Row {
        name: name.into(),
        image: "fedora:45".into(),
        state: state.into(),
        updates: -1,
        is_default: false,
    };
    let root = "/home/rowan/Groves";
    let initial = FakeGroves::new(root, &[row("work", "stopped")]);
    let (home, fs) = fixtures::home_no_groves()?;
    let home = step(home, Event::GrovesChanged(groves::snapshot(&initial)?)).0;
    let home_path = home.current().ok_or("missing Home")?.clone();
    let (mut state, cmd) = step(home, Event::GoTo(home_path));
    let (request, path) = list(cmd)?;
    // The fake can announce a state transition or removal but cannot insert a
    // row. Supply the new name through a second script and the same snapshot.
    let service = Rc::new(FakeGroves::new(
        root,
        &[row("rust", "creating"), row("work", "stopped")],
    ));
    let updates = Rc::new(RefCell::new(Vec::new()));
    let events = updates.clone();
    let guard = groves::follow(service.clone(), move |answer| {
        events.borrow_mut().push(answer)
    });
    let next = |state| -> TestResult<State> {
        let rows = updates.borrow_mut().pop().ok_or("no grove update")??;
        let (state, cmd) = step(state, Event::GrovesChanged(rows));
        assert_eq!(cmd, Command::None);
        Ok(state)
    };
    state = next(state)?;
    let rust = GroveName::parse("rust").map_err(|e| e.to_string())?;
    let active = |state: &State| -> TestResult<Vec<(String, bool)>> {
        let view = browser(state)?;
        let section = view
            .sidebar
            .sections()
            .iter()
            .find(|s| s.heading == Some(Text::new("Groves")))
            .ok_or("service absent")?;
        Ok(section
            .rows
            .iter()
            .map(|row| {
                (
                    row.title.as_str().to_owned(),
                    row.trailing == Trailing::Dot(Tone::Ok),
                )
            })
            .collect())
    };
    assert_eq!(
        active(&state)?,
        [("rust".into(), false), ("work".into(), false)]
    );
    service.set_state(&rust, GroveState::Running, None);
    state = next(state)?;
    let volumes = state.places.volumes.clone();
    state = step(state, Event::VolumesChanged(Vec::new())).0;
    assert!(state.awaiting(request));
    state = step(
        state,
        Event::Listed(request, Ok(fixtures::listing(&fs, &path)?)),
    )
    .0;
    assert_eq!(
        active(&state)?,
        [("rust".into(), true), ("work".into(), false)]
    );
    assert_eq!(
        state
            .selection_summary()
            .ok_or("lost selection")?
            .to_string(),
        "“Pictures” selected, 1,206 items"
    );
    service.stop(&rust)?;
    state = next(state)?;
    assert_eq!(
        active(&state)?,
        [("rust".into(), false), ("work".into(), false)]
    );
    assert!(state.places.volumes.is_empty());
    state = step(state, Event::VolumesChanged(volumes.clone())).0;
    service.start(&rust)?;
    state = next(state)?;
    assert_eq!(
        active(&state)?,
        [("rust".into(), true), ("work".into(), false)]
    );
    service.fail_next(groves_core::port::PortError::Unavailable("offline".into()));
    service.set_state(&rust, GroveState::Stopped, None);
    state = next(state)?;
    assert!(state.places.groves.is_none());
    service.remove(&rust);
    state = next(state)?;
    assert_eq!(active(&state)?, [("work".into(), false)]);
    let view = browser(&state)?;
    let groves = view
        .entries
        .iter()
        .find(|item| item.key.name.as_str() == "Groves")
        .ok_or("no Groves folder")?;
    assert_eq!(
        groves.secondary,
        Some(Secondary::Folder(Contents::Groves(1)))
    );
    let selected = step(state.clone(), Event::Select(vec![groves.key.clone()])).0;
    assert_eq!(
        selected
            .selection_summary()
            .ok_or("no summary")?
            .to_string(),
        "“Groves” selected, 1 grove"
    );
    assert_eq!(state.places.volumes, volumes);
    drop(guard);
    service.remove(&GroveName::parse("work").map_err(|e| e.to_string())?);
    assert!(updates.borrow().is_empty());
    Ok(())
}

#[test]
fn grove_path_is_a_chip_and_relative_crumbs_only_for_a_known_grove() -> TestResult {
    use alder_view::{Chip, Dye, HeaderForm};
    let (home, fs) = fixtures::home()?;
    let root = Path::parse("/home/rowan/Groves/rust")?;
    let src = Path::parse("/home/rowan/Groves/rust/src")?;
    fs.list(&src)?;
    let state = step(home, Event::GoTo(src.clone())).0;
    let current = browser(&state)?;
    assert!(
        matches!(current.grove, Some(Chip::Grove { monogram, dye: Dye::Fen, ref name })
            if monogram.letter() == 'F' && name.as_str() == "rust")
    );
    let controls = controls_for(&state)?;
    let HeaderForm::Path(crumbs) = &controls.header.form else {
        return Err("not a path".into());
    };
    let [first, last] = crumbs.as_slice() else {
        return Err("expected two crumbs".into());
    };
    assert_eq!(first.text.as_str(), "rust");
    assert_eq!(first.label.as_str(), "Go to rust");
    assert_eq!(last.text.as_str(), "src");
    assert_eq!(controls.crumb(0), Some(Event::GoTo(root.clone())));
    assert_eq!(controls.crumb(1), Some(Event::GoTo(src)));
    let id = RowId::new("g-rust")?;
    assert_eq!(controls.places.selected(), Some(&id));
    assert_eq!(controls.place(&id), Some(Event::GoTo(root)));
    let absent = step(state, Event::GrovesChanged(None)).0;
    assert!(browser(&absent)?.grove.is_none());
    assert_eq!(controls_for(&absent)?.place(&id), None);
    assert_eq!(controls_for(&absent)?.crumb(0), controls.crumb(0));
    Ok(())
}

#[test]
fn unavailable_home_keeps_ordinary_folders_and_uses_no_grove_art_or_count() -> TestResult {
    let (state, fs) = fixtures::home_no_groves()?;
    assert_eq!(fixtures::named("home-no-groves")?, Some(state.clone()));
    assert_eq!(fs.list(&Path::parse("/home/rowan/Groves")?)?.len(), 4);
    let view = browser(&state)?;
    assert!(
        view.sidebar
            .sections()
            .iter()
            .all(|s| s.heading != Some(Text::new("Groves")))
    );
    let tile = view
        .entries
        .iter()
        .find(|item| item.key.name.as_str() == "Groves")
        .ok_or("no Groves folder")?;
    assert_eq!(tile.secondary, Some(Secondary::Folder(Contents::Items(4))));
    Ok(())
}

#[test]
fn project_row_and_marks_follow_the_listing_not_the_sort_position() -> TestResult {
    use project::{Change, Mark};
    let (state, fs) = fixtures::project()?;
    let view = browser(&state)?;
    let project = view.project.as_ref().ok_or("missing project")?;
    assert_eq!(project.checkout.branch, "main");
    assert_eq!(project.checkout.ahead_behind, Some((2, 0)));
    assert_eq!(
        project.checkout.detail(view.now),
        "4 changed, 1 new · last commit 2 hours ago"
    );
    assert_eq!(
        view.status_line().as_deref(),
        Some("7 folders, 7 files · 4 changed, 1 new")
    );
    assert_eq!(
        project
            .open_in
            .items
            .iter()
            .map(|i| i.job)
            .collect::<Vec<_>>(),
        [alder_view::Job::Terminal, alder_view::Job::VsCode]
    );
    let grid = step(state, Event::ViewChanged(ViewMode::Grid)).0;
    let sorted = step(
        grid,
        Event::SortChanged(Sort {
            descending: true,
            ..Sort::default()
        }),
    )
    .0;
    let changed = browser(&sorted)?;
    for (name, mark) in [
        ("design", Mark::Inside(1)),
        ("crates", Mark::Inside(1)),
        ("Justfile", Mark::File(Change::Added)),
        ("target", Mark::File(Change::Ignored)),
        ("README.md", Mark::File(Change::Modified)),
        ("Cargo.toml", Mark::File(Change::Modified)),
    ] {
        let entry = changed
            .entries
            .iter()
            .find(|e| e.key.name.as_str() == name)
            .ok_or("missing entry")?;
        assert_eq!(entry.git, Some(mark));
        assert!(mark.badge().is_none_or(|(_, tone)| tone != Tone::Accent));
    }
    let (pending, cmd) = step(sorted, Event::GoTo(view.path.clone()));
    let old = list(cmd)?.0;
    let (pending, cmd) = step(pending, Event::GoTo(view.path.clone()));
    let id = list(cmd)?.0;
    let loaded = step(
        pending,
        Event::Listed(id, Ok(fixtures::listing(&fs, &view.path)?)),
    )
    .0;
    assert_eq!(
        step(loaded.clone(), Event::ProjectRead(old, None)).0,
        loaded
    );
    let off = browser(&step(loaded, Event::ProjectRead(id, None)).0)?;
    assert!(off.project.is_none() && off.entries.iter().all(|e| e.git.is_none()));
    Ok(())
}

#[test]
fn a_pending_folder_handoff_survives_start_but_not_retargeting() -> TestResult {
    use groves_core::port::GroveState;
    let (state, _) = fixtures::grove_rust()?;
    let service = fixtures::groves();
    let rust = GroveName::parse("rust").map_err(|e| e.to_string())?;
    service.set_state(&rust, GroveState::Stopped, None);
    let stopped = step(
        state,
        Event::GrovesChanged(fixtures::sample_places(&service)?),
    )
    .0;
    let mut pending = stopped
        .doors(stopped.selection().first())
        .ok_or("missing folder")?;
    assert!(pending.follow_start(&stopped));
    service.set_state(&rust, GroveState::Running, None);
    let running = step(
        stopped.clone(),
        Event::GrovesChanged(fixtures::sample_places(&service)?),
    )
    .0;
    assert!(!pending.current(&running));
    assert!(pending.follow_start(&running));
    assert!(pending.current(&running));
    assert!(!pending.follow_start(&stopped));
    assert!(!pending.follow_start(&step(running.clone(), Event::GrovesChanged(None)).0));
    assert!(!pending.follow_start(&step(running.clone(), Event::Select(Vec::new())).0));
    let same = running.current().ok_or("missing home")?.clone();
    assert!(!pending.follow_start(&step(running, Event::GoTo(same)).0));
    Ok(())
}

#[test]
fn grove_rust_has_only_the_confirmed_home_and_selected_folder_doors() -> TestResult {
    use alder_apps::{
        door::{Door, Place},
        open::{Launch, Snapshot, Step},
    };
    use alder_view::Job;
    use groves_core::port::Groves;
    let (state, fs) = fixtures::grove_rust()?;
    let view = browser(&state)?;
    assert_eq!(fixtures::named("grove-rust")?, Some(state.clone()));
    assert_eq!(
        view.status_line().as_deref(),
        Some("5 folders, 7 files · 9.4 GB in this grove")
    );
    assert_eq!(
        view.selection.ok_or("no selection")?.to_string(),
        "“scratch” selected, 23 items"
    );
    assert_eq!(
        view.entries
            .iter()
            .map(|e| e.key.name.as_str())
            .collect::<Vec<_>>(),
        [
            "Projects",
            "scratch",
            "bench",
            "Downloads",
            "crates-cache",
            "flamegraph.svg",
            "tokenizer.rs",
            "perf-notes.md",
            "rust-toolchain.toml",
            "build.log",
            "hyperfine.json",
            "ideas.txt"
        ]
    );
    assert_eq!(fs.list(&view.path)?.len(), 30);
    let root = view.grove_home.ok_or("missing grove home")?;
    assert_eq!(root.status(), (Tone::Ok, Text::new("Running")));
    assert!(!root.can_start());
    let key = state.selection().first().ok_or("no scratch")?;
    let child = state.doors(Some(key)).ok_or("missing folder menu")?;
    let apps = fixtures::catalogue().ok_or("no catalogue")?;
    let service = fixtures::groves();
    let mut rows = service.list()?;
    let rust = GroveName::parse("rust").map_err(|e| e.to_string())?;
    for (doors, jobs) in [
        (&root, vec![Job::Terminal, Job::VsCode, Job::Groves]),
        (&child, vec![Job::Terminal, Job::VsCode]),
    ] {
        assert!(doors.current(&state));
        let menu = doors.open_in(&apps)?;
        assert_eq!(
            menu.items.iter().map(|item| item.job).collect::<Vec<_>>(),
            jobs
        );
        for item in menu.items {
            let pick = doors::Pick::Open(item.id);
            let steps = doors.plan(&pick, &apps, &apps, &rows).ok_or("no plan")?;
            assert!(
                doors
                    .plan(&pick, &apps, &Snapshot::default(), &rows)
                    .is_none()
            );
            assert!(doors.plan(&pick, &apps, &apps, &[]).is_none());
            match steps.as_slice() {
                [
                    Step::Launch(Launch::Door(Door::Terminal {
                        place: Place::Grove(g),
                        folder,
                    })),
                ] => {
                    assert_eq!(g, &rust);
                    assert_eq!(
                        folder.as_deref().and_then(std::path::Path::to_str),
                        Some(doors.folder().to_string().as_str())
                    );
                }
                [Step::Launch(Launch::Door(Door::Groves(g)))] => assert_eq!(g, &rust),
                [Step::Launch(Launch::Spawn { argv, .. })] => {
                    let uri = argv.last().ok_or("missing uri")?;
                    assert!(uri.ends_with(&doors.folder().to_string()));
                }
                _ => return Err("unexpected launch".into()),
            }
        }
    }
    let stale = step(state.clone(), Event::GoTo(view.path.clone())).0;
    assert!(!child.current(&stale));
    let (below, cmd) = step(state.clone(), Event::Activate(key.clone()));
    let (id, path) = list(cmd)?;
    let below = step(below, Event::Listed(id, Ok(fixtures::listing(&fs, &path)?))).0;
    assert!(browser(&below)?.grove_home.is_none() && !root.current(&below));
    let home = Path::parse("/home/rowan")?;
    assert!(project::offers(&home, &path, &apps, &[]).is_empty());
    assert!(project::offers(&home, &view.path, &apps, &rows).is_empty());
    let other = rows.iter_mut().find(|g| g.name == rust).ok_or("no rust")?;
    other.home = "/home/other/Groves/rust".into();
    assert!(project::offers(&home, &path, &apps, &rows).is_empty());
    for item in child.open_in(&apps)?.items {
        assert!(
            child
                .plan(&doors::Pick::Open(item.id), &apps, &apps, &rows)
                .is_none()
        );
    }
    service.remove(&rust);
    let removed = step(state, Event::GrovesChanged(groves::snapshot(&service)?)).0;
    assert!(!child.current(&removed) && browser(&removed)?.grove_home.is_none());
    Ok(())
}

#[test]
fn new_tab_shortcut_requires_a_selected_listed_folder() -> TestResult {
    let (home, _) = fixtures::home()?;
    let controls = controls_for(&home)?;
    let chord = alder_command::Chord::parse("Ctrl+Enter")?;
    assert!(controls.resolve(&chord, false).is_none());
    let open = controls.resolve(&chord, true).ok_or("no shortcut")?;
    assert_eq!(
        controls.event(&home, open),
        Some(Event::NewTab(Path::parse("/home/rowan/Pictures")?))
    );
    let file = home
        .entries()
        .iter()
        .find(|item| item.entry.kind == EntryKind::File)
        .ok_or("no file")?
        .key();
    let state = step(home, Event::Select(vec![file])).0;
    assert_eq!(controls.event(&state, open), None);
    let state = step(state, Event::Back).0;
    assert_eq!(controls.event(&state, open), None);
    Ok(())
}

#[test]
fn tabs_restore_keys_and_scroll_only_after_a_fresh_listing() -> TestResult {
    use alder_command::Chord;
    let (state, tree) = fixtures::project()?;
    let project = state.active_tab();
    let keys = state.selection().clone();
    let anchor = ScrollAnchor {
        entry: state.entries().get(3).ok_or("no anchor")?.key(),
        fraction: alder_view::Permille::new(107)?,
    };
    let state = step(state, Event::Scrolled(Some(anchor.clone()))).0;
    let key = |state: &State, chord: &str| -> TestResult<Event> {
        let controls = controls_for(state)?;
        let id = controls
            .resolve(&Chord::parse(chord)?, false)
            .ok_or("no shortcut")?;
        controls.event(state, id).ok_or_else(|| "no action".into())
    };
    let open = key(&state, "Ctrl+T")?;
    let (state, cmd) = step(state, open);
    let (id, home) = list(cmd)?;
    assert_eq!(Some(&home), state.places.home.as_ref());
    assert!(state.selection().is_empty() && state.scroll_anchor().is_none());
    let state = step(
        state,
        Event::Listed(id, Ok(fixtures::listing(&tree, &home)?)),
    )
    .0;
    let other = state.active_tab();
    let prev = key(&state, "Ctrl+PageUp")?;
    let state = step(state, prev).0;
    assert!(state.selection().is_empty());
    let next = key(&state, "Ctrl+PageDown")?;
    let state = step(state, next).0;
    assert_eq!(state.active_tab(), other);
    let close = key(&state, "Ctrl+W")?;
    let (state, cmd) = step(state, close);
    assert_eq!(state.active_tab(), project);
    let (id, path) = list(cmd)?;
    let mut listing = fixtures::listing(&tree, &path)?;
    listing
        .entries
        .retain(|item| item.entry.name.as_str() != "crates");
    let state = step(state, Event::Listed(id, Ok(listing))).0;
    assert_eq!(state.selection(), &keys);
    assert_eq!(state.scroll_anchor(), Some(&anchor));
    assert_eq!(state.position(&anchor.entry), Some(2));
    assert_eq!(browser(&state)?.mode, ViewMode::List);
    let state = step(state, Event::NewTab(home)).0;
    let (state, cmd) = step(state, Event::FocusTab(project));
    let (id, _) = list(cmd)?;
    let state = step(state, Event::Listed(id, Ok(Listing::default()))).0;
    assert!(state.selection().is_empty());
    assert!(state.scroll_anchor().is_none());
    Ok(())
}

#[test]
fn same_path_tabs_reject_old_listings_watches_projects_and_doors() -> TestResult {
    let (state, tree) = fixtures::grove_rust()?;
    let path = state.current().ok_or("no grove")?.clone();
    let first = state.active_tab();
    let mut door = state.doors(None).ok_or("no doors")?;
    let watched = state.request();
    let (state, cmd) = step(state, Event::GoTo(path.clone()));
    let pending = list(cmd)?.0;
    let (state, cmd) = step(state, Event::NewTab(path.clone()));
    let id = list(cmd)?.0;
    let stale = Event::Listed(pending, Err(FsError::Io));
    assert_eq!(step(state.clone(), stale), (state.clone(), Command::None));
    // Negative control: retagging the very same failure would replace this page.
    assert_ne!(
        step(state.clone(), Event::Listed(id, Err(FsError::Io))).0,
        state
    );
    let state = step(
        state,
        Event::Listed(id, Ok(fixtures::listing(&tree, &path)?)),
    )
    .0;
    assert!(!door.follow_start(&state));
    assert!(state.doors(None).is_some());
    let (state, cmd) = step(state, Event::CloseTab(first));
    assert_eq!(cmd, Command::Redraw);
    assert_eq!(state.request(), id);
    let project = browser(&fixtures::project()?.0)?
        .project
        .ok_or("missing project")?;
    let change = Change::Gone {
        path: path.join(&Name::new("scratch")?),
    };
    for event in [
        Event::Changed(watched, change.clone()),
        Event::ProjectRead(pending, Some(project.clone())),
        Event::Listed(pending, Ok(Listing::default())),
        Event::FocusTab(first),
        Event::CloseTab(first),
    ] {
        assert_eq!(step(state.clone(), event), (state.clone(), Command::None));
    }
    assert_ne!(
        step(state.clone(), Event::ProjectRead(id, Some(project))).0,
        state
    );
    assert!(matches!(
        step(state.clone(), Event::Changed(id, change)).1,
        Command::List(..)
    ));
    let last = state.active_tab();
    let (closed, cmd) = step(state, Event::CloseTab(last));
    assert_eq!(cmd, Command::CloseWindow);
    assert!(closed.current().is_none());
    for event in [
        Event::Listed(id, Ok(Listing::default())),
        Event::GoTo(path),
        Event::FocusTab(last),
    ] {
        assert_eq!(step(closed.clone(), event), (closed.clone(), Command::None));
    }
    Ok(())
}

fn show(paths: &[&str]) -> alder_apps::door::FilesDoor {
    alder_apps::door::FilesDoor::Show(paths.iter().map(std::path::PathBuf::from).collect())
}

fn names(state: &State) -> Vec<&str> {
    state.selection().iter().map(|k| k.name.as_str()).collect()
}

#[test]
fn a_door_groups_items_by_folder_and_refuses_what_it_cannot_read() -> TestResult {
    use crate::show::{Reveal, plan};
    let at = |folder: &str, list: &[&str]| -> TestResult<Reveal> {
        Ok(Reveal {
            folder: Path::parse(folder)?,
            names: list
                .iter()
                .map(|n| Name::new(n))
                .collect::<Result<_, _>>()?,
        })
    };
    let got = plan(&show(&[
        "/home/rowan/todo.txt",
        "/home/rowan/Documents/a.txt",
        "/home/rowan/keymap.svg",
        "/home/rowan/todo.txt",
        "/",
    ]));
    assert_eq!(got.refused, 0);
    assert_eq!(
        got.requests,
        [
            at("/home/rowan", &["todo.txt", "keymap.svg"])?,
            at("/home/rowan/Documents", &["a.txt"])?,
            at("/", &[])?,
        ]
    );
    // Relative, unnormalised and non-UTF-8 locations are counted and ignored, never guessed at.
    let bad = plan(&show(&["todo.txt", "/a/../b", "/a//b", "", "/ok/item"]));
    assert_eq!(bad.refused, 4);
    assert_eq!(bad.requests, [at("/ok", &["item"])?]);
    let raw = std::path::PathBuf::from(
        <std::ffi::OsString as std::os::unix::ffi::OsStringExt>::from_vec(vec![b'/', 0xff]),
    );
    assert_eq!(
        plan(&alder_apps::door::FilesDoor::Show(vec![raw])).refused,
        1
    );
    // Opening a folder selects nothing; showing nothing opens nothing.
    let open = plan(&alder_apps::door::FilesDoor::Open("/home/rowan".into()));
    assert_eq!(open.requests, [at("/home/rowan", &[])?]);
    assert_eq!(plan(&show(&[])), crate::show::Plan::default());
    let relative = plan(&alder_apps::door::FilesDoor::Open("rowan".into()));
    assert_eq!((relative.refused, relative.requests.len()), (1, 0));
    Ok(())
}

#[test]
fn showing_items_selects_and_scrolls_to_them_and_never_activates() -> TestResult {
    let (home, tree) = fixtures::home()?;
    let (state, cmd) = step(
        home,
        Event::Door(show(&["/home/rowan/todo.txt", "/home/rowan/Pictures"])),
    );
    let (id, folder) = list(cmd)?;
    assert_eq!(folder, Path::parse("/home/rowan")?);
    // The names wait for the listing: nothing is selected against an empty one.
    assert!(state.selection().is_empty() && state.scroll_anchor().is_none());
    let (state, cmd) = step(
        state,
        Event::Listed(id, Ok(fixtures::listing(&tree, &folder)?)),
    );
    assert_eq!(cmd, Command::None);
    assert_eq!(names(&state), ["Pictures", "todo.txt"]);
    let anchor = state.scroll_anchor().ok_or("no scroll")?;
    assert_eq!(anchor.fraction, alder_view::Permille::ZERO);
    assert!(state.selection().contains(&anchor.entry));
    // A refresh keeps the selection and does not reveal again.
    let (state, cmd) = step(state, Event::GoTo(folder.clone()));
    let (id, _) = list(cmd)?;
    let state = step(state, Event::Select(Vec::new())).0;
    let state = step(
        state,
        Event::Listed(id, Ok(fixtures::listing(&tree, &folder)?)),
    )
    .0;
    assert!(state.selection().is_empty());
    Ok(())
}

#[test]
fn a_missing_item_opens_its_folder_and_selects_nothing() -> TestResult {
    let (home, tree) = fixtures::home()?;
    let (state, cmd) = step(home, Event::Door(show(&["/home/rowan/gone.txt"])));
    let (id, folder) = list(cmd)?;
    let (state, _) = step(
        state,
        Event::Listed(id, Ok(fixtures::listing(&tree, &folder)?)),
    );
    assert!(state.selection().is_empty() && state.scroll_anchor().is_none());
    // A name from another folder is not matched here.
    let (state, cmd) = step(
        state,
        Event::Door(show(&["/home/rowan/Documents/todo.txt"])),
    );
    let (id, folder) = list(cmd)?;
    assert_eq!(folder, Path::parse("/home/rowan/Documents")?);
    let (state, _) = step(
        state,
        Event::Listed(id, Ok(fixtures::listing(&tree, &folder)?)),
    );
    assert!(state.selection().is_empty());
    Ok(())
}

#[test]
fn several_folders_make_tabs_and_each_selects_only_in_its_own_listing() -> TestResult {
    let (home, tree) = fixtures::home()?;
    let first = home.active_tab();
    let (state, cmd) = step(
        home,
        Event::Door(show(&[
            "/home/rowan/Documents/x",
            "/home/rowan/todo.txt",
            "/home/rowan/Downloads/y",
        ])),
    );
    let (id, folder) = list(cmd)?;
    assert_eq!(folder, Path::parse("/home/rowan/Documents")?);
    assert_eq!(state.parked.len(), 3);
    assert!(state.parked.contains_key(&first));
    let shown = state.active_tab();
    // Only the foreground tab lists. A late reply for another request changes nothing.
    let late = Event::Listed(RequestId(id.0 - 1), Ok(Listing::default()));
    assert_eq!(step(state.clone(), late), (state.clone(), Command::None));
    let (state, _) = step(
        state,
        Event::Listed(id, Ok(fixtures::listing(&tree, &folder)?)),
    );
    assert!(state.selection().is_empty());
    let second = state
        .parked
        .keys()
        .copied()
        .find(|t| *t > shown)
        .ok_or("no second tab")?;
    let (state, cmd) = step(state, Event::FocusTab(second));
    let (id, folder) = list(cmd)?;
    assert_eq!(folder, Path::parse("/home/rowan")?);
    let (state, _) = step(
        state,
        Event::Listed(id, Ok(fixtures::listing(&tree, &folder)?)),
    );
    assert_eq!(names(&state), ["todo.txt"]);
    Ok(())
}

#[test]
fn navigating_before_the_listing_arrives_drops_the_pending_selection() -> TestResult {
    let (home, tree) = fixtures::home()?;
    let (state, cmd) = step(home, Event::Door(show(&["/home/rowan/todo.txt"])));
    let (old, folder) = list(cmd)?;
    let (state, cmd) = step(state, Event::GoTo(Path::parse("/home/rowan/Documents")?));
    let (id, docs) = list(cmd)?;
    let stale = Event::Listed(old, Ok(fixtures::listing(&tree, &folder)?));
    assert_eq!(step(state.clone(), stale), (state.clone(), Command::None));
    let (state, _) = step(
        state,
        Event::Listed(id, Ok(fixtures::listing(&tree, &docs)?)),
    );
    assert!(state.selection().is_empty());
    let (state, cmd) = step(state, Event::Back);
    let (id, folder) = list(cmd)?;
    let (state, _) = step(
        state,
        Event::Listed(id, Ok(fixtures::listing(&tree, &folder)?)),
    );
    assert!(state.selection().is_empty(), "Back must not reveal again");
    // A failed listing drops them too.
    let (state, _) = step(state, Event::Door(show(&["/home/rowan/todo.txt"])));
    let id = state.request();
    let (state, _) = step(state, Event::Listed(id, Err(FsError::Io)));
    assert!(state.selection().is_empty());
    Ok(())
}

#[test]
fn a_folder_door_opens_a_tab_without_selecting() -> TestResult {
    let (home, tree) = fixtures::home()?;
    let door = alder_apps::door::FilesDoor::Open("/home/rowan/Documents".into());
    let (state, cmd) = step(home, Event::Door(door));
    let (id, folder) = list(cmd)?;
    let (state, _) = step(
        state,
        Event::Listed(id, Ok(fixtures::listing(&tree, &folder)?)),
    );
    assert_eq!(state.current(), Some(&folder));
    assert!(state.selection().is_empty());
    // Nothing usable, or no items: no command and no new tab.
    for door in [
        show(&[]),
        show(&["relative"]),
        alder_apps::door::FilesDoor::Open("x".into()),
    ] {
        assert_eq!(
            step(state.clone(), Event::Door(door)),
            (state.clone(), Command::None)
        );
    }
    Ok(())
}

#[test]
fn bookmarks_have_a_section_and_a_missing_one_says_so_and_still_goes_there() -> TestResult {
    use crate::bookmarks::BookmarkFile;
    let (home, _) = fixtures::home()?;
    let file = BookmarkFile::parse(
        "file:///work/Taxes%202026\nsftp://pi.local/x Pi\nfile:///mnt/stick Kingston\n",
    );
    let marks = file.resolve(|p| p != &Path::parse("/mnt/stick").unwrap_or_default());
    let (state, _) = step(home, Event::BookmarksChanged(marks));
    let controls = controls_for(&state)?;
    let sections = controls.places.sections();
    let section = sections
        .iter()
        .find(|s| {
            s.heading
                .as_ref()
                .is_some_and(|h| h.as_str() == "Bookmarks")
        })
        .ok_or("no Bookmarks section")?;
    let titles: Vec<_> = section.rows.iter().map(|r| r.title.as_str()).collect();
    assert_eq!(titles, ["Taxes 2026", "Kingston"]);
    let [there, gone] = section.rows.as_slice() else {
        return Err("two rows".into());
    };
    assert!(there.enabled && gone.enabled);
    assert_eq!(there.trailing, Trailing::None);
    assert_eq!(gone.trailing, Trailing::Text(Text::new("Not found")));
    assert!(gone.label.as_str().contains("not found"));
    assert_eq!(
        controls.place(&gone.id),
        Some(Event::GoTo(Path::parse("/mnt/stick")?))
    );
    Ok(())
}

#[test]
fn no_bookmarks_no_section_and_the_command_exists() -> TestResult {
    let (home, _) = fixtures::home()?;
    let controls = controls_for(&home)?;
    assert!(
        controls
            .places
            .sections()
            .iter()
            .all(|s| s.heading.as_ref().is_none_or(|h| h.as_str() != "Bookmarks"))
    );
    let id = alder_command::CommandId::new(controls::BOOKMARK_TOGGLE)?;
    assert!(controls.keys.table().get(&id).is_some());
    Ok(())
}

fn volume(
    id: u64,
    label: &str,
    mount: &str,
    free: u64,
    total: u64,
) -> TestResult<alder_fileops::Volume> {
    Ok(alder_fileops::Volume {
        id: alder_fileops::VolumeId::new(id),
        label: alder_fileops::Name::new(label)?,
        mount: Path::parse(mount)?,
        total: alder_fileops::Size::new(total),
        free: alder_fileops::Size::new(free),
        ejectable: false,
    })
}

/// The mounts of an installed bootc system, as the walk in #1270 saw them.
fn bootc_mounts() -> TestResult<Vec<alder_fileops::Volume>> {
    let gb = 1_000_000_000;
    Ok(vec![
        volume(1, "Filesystem root", "/", 0, 31_700_000)?,
        volume(2, "sysroot", "/sysroot", 56 * gb, 65 * gb)?,
        volume(3, "etc", "/etc", 56 * gb, 65 * gb)?,
        volume(4, "var", "/var", 56 * gb, 65 * gb)?,
        volume(5, "home", "/var/home", 56 * gb, 65 * gb)?,
        volume(6, "boot", "/boot", 2 * gb, 3 * gb)?,
        volume(7, "efi", "/boot/efi", 620_000_000, 629_000_000)?,
    ])
}

#[test]
fn a_bootc_systems_plumbing_mounts_are_not_devices() -> TestResult {
    let (mut state, _) = fixtures::home()?;
    state.places.volumes = bootc_mounts()?;
    let v = browser(&state)?;
    let devices = v
        .sidebar
        .sections()
        .iter()
        .find(|s| s.heading.as_ref().is_some_and(|h| h.as_str() == "Devices"))
        .ok_or("no Devices section")?;
    let titles: Vec<&str> = devices.rows.iter().map(|r| r.title.as_str()).collect();
    assert_eq!(titles, ["This computer"]);
    let trailing = format!("{:?}", devices.rows.first().ok_or("no row")?.trailing);
    assert!(trailing.contains("56 GB free"), "{trailing}");
    Ok(())
}

/// Whichever of the system's mounts hold the home, they are one row; what the person mounts stays.
#[test]
fn this_computer_is_listed_once_beside_the_persons_own_drives() -> TestResult {
    let gb = 1_000_000_000;
    for home in ["/home/tester", "/var/home/tester"] {
        let (mut state, _) = fixtures::home()?;
        state.places.home = Some(Path::parse(home)?);
        state.places.volumes = bootc_mounts()?;
        state
            .places
            .volumes
            .push(volume(8, "Archive", "/var/mnt/archive", gb, 2 * gb)?);
        let v = browser(&state)?;
        let devices = v
            .sidebar
            .sections()
            .iter()
            .find(|s| s.heading.as_ref().is_some_and(|h| h.as_str() == "Devices"))
            .ok_or("no Devices section")?;
        let titles: Vec<&str> = devices.rows.iter().map(|r| r.title.as_str()).collect();
        assert_eq!(titles, ["This computer", "Archive"], "{home}");
    }
    Ok(())
}

#[test]
fn a_separate_home_partition_is_not_a_second_drive() -> TestResult {
    let (mut state, _) = fixtures::home()?;
    state.places.home = Some(Path::parse("/home/tester")?);
    state.places.volumes = vec![
        volume(1, "Filesystem root", "/", 1, 2)?,
        volume(2, "home", "/home", 3_000_000_000, 4_000_000_000)?,
    ];
    let v = browser(&state)?;
    let devices = v
        .sidebar
        .sections()
        .iter()
        .find(|s| s.heading.as_ref().is_some_and(|h| h.as_str() == "Devices"))
        .ok_or("no Devices section")?;
    let [row] = devices.rows.as_slice() else {
        return Err("one row".into());
    };
    assert_eq!(row.title.as_str(), "This computer");
    let trailing = format!("{:?}", row.trailing);
    assert!(trailing.contains("3 GB free"), "{trailing}");
    Ok(())
}

#[test]
fn an_ordinary_systems_root_and_a_usb_stick_stay_devices() -> TestResult {
    let (mut state, _) = fixtures::home()?;
    let mut usb = volume(9, "KINGSTON", "/run/media/u/KINGSTON", 1, 2)?;
    usb.ejectable = true;
    state.places.volumes = vec![volume(1, "Laptop", "/", 1, 2)?, usb];
    let v = browser(&state)?;
    let devices = v
        .sidebar
        .sections()
        .iter()
        .find(|s| s.heading.as_ref().is_some_and(|h| h.as_str() == "Devices"))
        .ok_or("no Devices section")?;
    assert_eq!(devices.rows.len(), 2);
    Ok(())
}

#[test]
fn free_space_is_the_volume_holding_the_resolved_folder() -> TestResult {
    let (mut state, _) = fixtures::home()?;
    state.places.volumes = bootc_mounts()?;
    // `/home/...` is a symlink into `/var/home`: without the resolved path it matches `/`.
    state.listing.real = Some(Path::parse("/var/home/tester/Downloads")?);
    let v = browser(&state)?;
    assert!(
        v.status.to_string().ends_with("· 56 GB free of 65 GB"),
        "{}",
        v.status
    );
    state.listing.real = None;
    assert!(
        browser(&state)?
            .status
            .to_string()
            .contains("0 B free of 31.7 MB")
    );
    Ok(())
}
