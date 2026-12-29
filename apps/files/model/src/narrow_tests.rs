//! Unit and property tests for the narrow-layout state machine (`15t-files-narrow`, #830).
use std::error::Error;

use alder_command::{Chord, CommandId};
use alder_fileops::{EntryKind, Name, Path};
use alder_view::Permille;
use proptest::prelude::*;

use crate::controls::Controls;
use crate::narrow::{
    LayoutMode, NarrowAffordance, NarrowPage, NarrowPrimaryAction, Presentation, details, footer,
    narrow_view, page_offers, parent_crumbs, row_subtitle, tab_switcher,
};
use crate::{
    BrowserView, Command, Event, ScrollAnchor, State, ViewMode, WindowView, fixtures, step, view,
};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

const BREAKPOINT_PX: u32 = 640;

fn browser(state: &State) -> TestResult<Box<BrowserView>> {
    match view(state)? {
        WindowView::Browser(view) => Ok(view),
        WindowView::Empty(_) => Err("expected browser view".into()),
    }
}

#[test]
fn layout_mode_threshold_is_strictly_below_breakpoint() {
    assert_eq!(LayoutMode::for_width(0, BREAKPOINT_PX), LayoutMode::Narrow);
    assert_eq!(
        LayoutMode::for_width(600, BREAKPOINT_PX),
        LayoutMode::Narrow
    );
    assert_eq!(
        LayoutMode::for_width(639, BREAKPOINT_PX),
        LayoutMode::Narrow
    );
    assert_eq!(LayoutMode::for_width(640, BREAKPOINT_PX), LayoutMode::Wide);
    assert_eq!(LayoutMode::for_width(641, BREAKPOINT_PX), LayoutMode::Wide);
    assert_eq!(LayoutMode::for_width(1000, BREAKPOINT_PX), LayoutMode::Wide);
}

#[test]
fn narrow_fixture_matches_15t_files_narrow() -> TestResult {
    let (state, _) = fixtures::narrow()?;
    assert_eq!(state.layout(), LayoutMode::Wide);
    assert_eq!(state.wide_mode(), ViewMode::Grid);
    assert_eq!(state.presentation(), Presentation::Grid);
    assert_eq!(
        state.current().map(ToString::to_string).as_deref(),
        Some("/home/test/Pictures")
    );
    let names: Vec<&str> = state
        .entries()
        .iter()
        .map(|item| item.entry.name.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "Lisbon",
            "Screenshots",
            "Wallpapers",
            "IMG_4790.HEIC",
            "IMG_4791.HEIC",
            "lease-renewal-2027.pdf",
        ]
    );
    let selected: Vec<&str> = state.selection().iter().map(|k| k.name.as_str()).collect();
    assert_eq!(selected, ["IMG_4791.HEIC"]);

    // Entering narrow mode switches presentation to two-line rows while remembering Grid.
    let (narrow_state, cmd) = step(state, Event::LayoutChanged(LayoutMode::Narrow));
    assert_eq!(cmd, Command::None);
    assert_eq!(narrow_state.presentation(), Presentation::NarrowRows);
    assert_eq!(narrow_state.wide_mode(), ViewMode::Grid);
    assert_eq!(narrow_state.narrow_page(), NarrowPage::Folder);

    let bview = browser(&narrow_state)?;
    let nview = narrow_view(&narrow_state, &bview, false, false, None)?;
    assert_eq!(nview.folder_title.as_str(), "Pictures");
    assert_eq!(nview.parent_crumbs.len(), 1);
    assert_eq!(nview.parent_crumbs[0].title.as_str(), "Home");
    assert_eq!(nview.footer.summary.as_str(), "1 selected, 3.1 MB");
    assert_eq!(nview.footer.primary, Some(NarrowPrimaryAction::Open));

    let by_name = |want: &str| {
        bview
            .entries
            .iter()
            .find(|e| e.key.name.as_str() == want)
            .map(row_subtitle)
            .map(|t| t.as_str().to_owned())
    };
    assert_eq!(
        by_name("IMG_4790.HEIC").as_deref(),
        Some("Today, 08:11 · 2.4 MB")
    );
    assert_eq!(
        by_name("IMG_4791.HEIC").as_deref(),
        Some("Today, 08:11 · 3.1 MB")
    );
    assert_eq!(by_name("Lisbon").as_deref(), Some("214 items"));
    assert_eq!(by_name("Screenshots").as_deref(), Some("312 items"));
    assert_eq!(by_name("Wallpapers").as_deref(), Some("18 items"));
    assert_eq!(
        by_name("lease-renewal-2027.pdf").as_deref(),
        Some("Yesterday, 18:20 · 214 KB")
    );
    assert!(fixtures::named("narrow")?.is_some());
    Ok(())
}

#[test]
fn narrow_page_stack_and_back_transitions() -> TestResult {
    let (state, fs) = fixtures::narrow()?;
    // Wide mode ignores narrow page navigation.
    let state = step(state, Event::NarrowNavigate(NarrowPage::Places)).0;
    assert_eq!(state.narrow_page(), NarrowPage::Folder);
    assert!(!state.can_narrow_back());

    // Enter narrow mode.
    let state = step(state, Event::LayoutChanged(LayoutMode::Narrow)).0;
    assert_eq!(state.narrow_stack(), &[NarrowPage::Folder]);
    assert!(!state.can_narrow_back());

    // Folder -> Places -> Back -> Folder.
    let state = step(state, Event::NarrowNavigate(NarrowPage::Places)).0;
    assert_eq!(state.narrow_page(), NarrowPage::Places);
    assert_eq!(
        state.narrow_stack(),
        &[NarrowPage::Folder, NarrowPage::Places]
    );
    assert!(state.can_narrow_back());
    // Navigating to the active page again does not push a duplicate.
    let state = step(state, Event::NarrowNavigate(NarrowPage::Places)).0;
    assert_eq!(
        state.narrow_stack(),
        &[NarrowPage::Folder, NarrowPage::Places]
    );
    let state = step(state, Event::NarrowBack).0;
    assert_eq!(state.narrow_page(), NarrowPage::Folder);
    assert!(!state.can_narrow_back());
    // Back at root Folder is a safe no-op.
    let state = step(state, Event::NarrowBack).0;
    assert_eq!(state.narrow_page(), NarrowPage::Folder);

    // Folder -> Details -> Places -> Back -> Details -> Back -> Folder.
    let state = step(state, Event::NarrowNavigate(NarrowPage::Details)).0;
    assert_eq!(
        state.narrow_stack(),
        &[NarrowPage::Folder, NarrowPage::Details]
    );
    let state = step(state, Event::NarrowNavigate(NarrowPage::Places)).0;
    assert_eq!(
        state.narrow_stack(),
        &[NarrowPage::Folder, NarrowPage::Details, NarrowPage::Places]
    );
    // Navigating back to an earlier page truncates to it without duplicates.
    let truncated = step(state.clone(), Event::NarrowNavigate(NarrowPage::Details)).0;
    assert_eq!(
        truncated.narrow_stack(),
        &[NarrowPage::Folder, NarrowPage::Details]
    );
    let state = step(state, Event::NarrowBack).0;
    assert_eq!(state.narrow_page(), NarrowPage::Details);
    let state = step(state, Event::NarrowBack).0;
    assert_eq!(state.narrow_page(), NarrowPage::Folder);

    // Picking a place (even the current folder) from Places navigates back to Folder.
    let state = step(state, Event::NarrowNavigate(NarrowPage::Places)).0;
    let here = state.current().ok_or("missing path")?.clone();
    let (state, cmd) = step(state, Event::GoTo(here));
    assert_eq!(state.narrow_page(), NarrowPage::Folder);
    let Command::List(req, path) = cmd else {
        return Err("expected reload listing".into());
    };
    let state = step(
        state,
        Event::Listed(req, Ok(fixtures::listing(&fs, &path)?)),
    )
    .0;
    assert_eq!(state.narrow_page(), NarrowPage::Folder);
    Ok(())
}

#[test]
fn resizing_across_639_and_640_preserves_folder_selection_scroll_and_view_mode() -> TestResult {
    for wide_mode in [ViewMode::Grid, ViewMode::List] {
        let (state, _) = fixtures::home()?;
        let state = step(state, Event::ViewChanged(wide_mode)).0;
        let selected_key = state.entries().get(3).ok_or("missing entry 3")?.key();
        let anchor_key = state.entries().get(5).ok_or("missing entry 5")?.key();
        let anchor = ScrollAnchor {
            entry: anchor_key,
            fraction: Permille::new(375)?,
        };
        let state = step(state, Event::Select(vec![selected_key.clone()])).0;
        let state = step(state, Event::Scrolled(Some(anchor.clone()))).0;
        let path_before = state.current().cloned();
        let entries_before = state.entries().to_vec();

        // Cross 640 -> 639 (Wide -> Narrow).
        let narrow = step(
            state,
            Event::LayoutChanged(LayoutMode::for_width(639, BREAKPOINT_PX)),
        )
        .0;
        assert_eq!(narrow.layout(), LayoutMode::Narrow);
        assert_eq!(narrow.presentation(), Presentation::NarrowRows);
        assert_eq!(narrow.wide_mode(), wide_mode);
        assert_eq!(narrow.current().cloned(), path_before);
        assert_eq!(narrow.entries(), entries_before.as_slice());
        assert!(narrow.selection().contains(&selected_key));
        assert_eq!(narrow.scroll_anchor(), Some(&anchor));

        // Open Details while narrow, then cross 639 -> 640 (Narrow -> Wide).
        let narrow = step(narrow, Event::NarrowNavigate(NarrowPage::Details)).0;
        assert_eq!(narrow.narrow_page(), NarrowPage::Details);
        let wide = step(
            narrow,
            Event::LayoutChanged(LayoutMode::for_width(640, BREAKPOINT_PX)),
        )
        .0;
        assert_eq!(wide.layout(), LayoutMode::Wide);
        assert_eq!(wide.narrow_page(), NarrowPage::Folder);
        assert_eq!(wide.wide_mode(), wide_mode);
        assert_eq!(
            wide.presentation(),
            match wide_mode {
                ViewMode::Grid => Presentation::Grid,
                ViewMode::List => Presentation::List,
            }
        );
        assert_eq!(wide.current().cloned(), path_before);
        assert_eq!(wide.entries(), entries_before.as_slice());
        assert!(wide.selection().contains(&selected_key));
        assert_eq!(wide.scroll_anchor(), Some(&anchor));
    }
    Ok(())
}

#[test]
fn changing_view_preference_while_narrow_keeps_two_line_rows_and_restores_on_wide() -> TestResult {
    let (state, _) = fixtures::narrow()?;
    let narrow = step(state, Event::LayoutChanged(LayoutMode::Narrow)).0;
    assert_eq!(narrow.wide_mode(), ViewMode::Grid);
    assert_eq!(narrow.presentation(), Presentation::NarrowRows);

    let narrow = step(narrow, Event::ViewChanged(ViewMode::List)).0;
    assert_eq!(narrow.wide_mode(), ViewMode::List);
    assert_eq!(narrow.presentation(), Presentation::NarrowRows);

    let wide = step(narrow, Event::LayoutChanged(LayoutMode::Wide)).0;
    assert_eq!(wide.wide_mode(), ViewMode::List);
    assert_eq!(wide.presentation(), Presentation::List);
    Ok(())
}

#[test]
fn narrow_keyboard_navigation_is_single_column_and_sort_commands_exist() -> TestResult {
    let (state, _) = fixtures::narrow()?;
    let narrow = step(state, Event::LayoutChanged(LayoutMode::Narrow)).0;
    let bview = browser(&narrow)?;
    let controls = Controls::new(&narrow, &bview)?;

    // Left/Right are not bound in single-column narrow rows; Up/Down step by 1.
    assert!(controls.resolve(&Chord::parse("Left")?, true).is_none());
    assert!(controls.resolve(&Chord::parse("Right")?, true).is_none());
    let up = controls
        .resolve(&Chord::parse("Up")?, true)
        .ok_or("Up missing")?;
    let event = controls.event_in_columns(&narrow, up, 6);
    // IMG_4791.HEIC is index 4; Up must step by 1 to IMG_4790.HEIC (index 3), not by 6.
    assert_eq!(event, Some(Event::Select(vec![narrow.entries()[3].key()])));

    // Sort commands are reachable in narrow mode even when the remembered wide mode is Grid.
    for id in ["sort.name", "sort.size", "sort.modified"] {
        let cmd = CommandId::new(id)?;
        assert!(
            controls.event(&narrow, &cmd).is_some(),
            "missing narrow sort command {id}"
        );
    }
    Ok(())
}

#[test]
fn parent_crumbs_and_tab_switcher_cover_all_ancestors_and_tabs() -> TestResult {
    let (state, fs) = fixtures::project()?;
    let (state, cmd) = step(state, Event::NewTab(Path::parse("/home/test/Downloads")?));
    let Command::List(req, path) = cmd else {
        return Err("expected list".into());
    };
    let state = step(
        state,
        Event::Listed(req, Ok(fixtures::listing(&fs, &path)?)),
    )
    .0;
    let bview = browser(&state)?;
    let tabs_before = tab_switcher(&bview);
    assert_eq!(tabs_before.len(), 2);
    assert_eq!(tabs_before.iter().filter(|t| t.active).count(), 1);
    assert_eq!(tabs_before[0].title.as_str(), "alder");
    assert!(!tabs_before[0].active);
    assert_eq!(tabs_before[1].title.as_str(), "Downloads");
    assert!(tabs_before[1].active);

    // Switch back to the project tab (`~/Projects/alder`) and verify parent crumbs.
    let project_tab = tabs_before[0].id;
    let (state, cmd) = step(state, Event::FocusTab(project_tab));
    let Command::List(req, path) = cmd else {
        return Err("expected list".into());
    };
    let state = step(
        state,
        Event::Listed(req, Ok(fixtures::listing(&fs, &path)?)),
    )
    .0;
    let bview = browser(&state)?;
    let crumbs = parent_crumbs(&bview)?;
    let titles: Vec<&str> = crumbs.iter().map(|c| c.title.as_str()).collect();
    assert_eq!(titles, ["Home", "Projects"]);
    assert_eq!(crumbs[0].icon.as_ref().map(|i| i.as_str()), Some("house"));
    assert_eq!(crumbs[1].path.to_string(), "/home/test/Projects");
    Ok(())
}

#[test]
fn narrow_footer_picks_single_primary_action_by_priority() -> TestResult {
    let (state, _) = fixtures::narrow()?;
    let narrow = step(state, Event::LayoutChanged(LayoutMode::Narrow)).0;
    let selected_view = browser(&narrow)?;

    // Single selection -> Open.
    let f = footer(&selected_view, true, None);
    assert_eq!(f.summary.as_str(), "1 selected, 3.1 MB");
    assert_eq!(f.primary, Some(NarrowPrimaryAction::Open));

    // Active job overrides Open / Paste so the user can reach the job popover.
    let conflict = fixtures::copy_conflict()?;
    let jobs_view = conflict
        .jobs
        .view(conflict.now, alder_domain::UtcOffset::UTC)?;
    let f = footer(&selected_view, true, Some(&jobs_view));
    assert!(matches!(
        f.primary,
        Some(NarrowPrimaryAction::Jobs {
            needs_attention: true,
            ..
        })
    ));

    // Clear selection -> compact folder counts; Paste if clipboard has items, else None.
    let cleared = step(narrow, Event::Select(Vec::new())).0;
    let cleared_view = browser(&cleared)?;
    let with_paste = footer(&cleared_view, true, None);
    assert_eq!(with_paste.summary.as_str(), "3 folders, 3 files");
    assert_eq!(with_paste.primary, Some(NarrowPrimaryAction::Paste));

    let without_paste = footer(&cleared_view, false, None);
    assert_eq!(without_paste.summary.as_str(), "3 folders, 3 files");
    assert_eq!(without_paste.primary, None);
    Ok(())
}

#[test]
fn details_page_handles_single_multi_and_folder_selection() -> TestResult {
    let (state, _) = fixtures::narrow()?;
    let state = step(state, Event::LayoutChanged(LayoutMode::Narrow)).0;

    // 1. Single file selected (IMG_4791.HEIC).
    let bview = browser(&state)?;
    let d = details(&state, &bview, false)?;
    assert_eq!(d.title.as_str(), "IMG_4791.HEIC");
    assert_eq!(d.selection_count, 1);
    assert!(!d.selected_is_folder);
    assert!(
        d.facts
            .iter()
            .any(|f| f.label.as_str() == "Size" && f.value.as_str() == "3.1 MB")
    );
    assert!(
        d.facts
            .iter()
            .any(|f| f.label.as_str() == "Where" && f.value.as_str() == "~/Pictures")
    );

    // 2. Single folder selected (Lisbon).
    let lisbon_name = Name::new("Lisbon")?;
    let lisbon = state
        .entries()
        .iter()
        .find(|i| i.entry.kind == EntryKind::Folder && i.entry.name == lisbon_name)
        .ok_or("missing Lisbon")?
        .key();
    let state = step(state, Event::Select(vec![lisbon.clone()])).0;
    let bview = browser(&state)?;
    let d = details(&state, &bview, false)?;
    assert_eq!(d.title.as_str(), "Lisbon");
    assert!(d.selected_is_folder);
    assert!(
        d.facts
            .iter()
            .any(|f| f.label.as_str() == "Contents" && f.value.as_str() == "214 items")
    );

    // 3. Multiple items selected.
    let second = state.entries()[4].key();
    let state = step(state, Event::Select(vec![lisbon, second])).0;
    let bview = browser(&state)?;
    let d = details(&state, &bview, false)?;
    assert_eq!(d.title.as_str(), "2 items selected");
    assert_eq!(d.selection_count, 2);

    // 4. Empty selection -> current folder details.
    let state = step(state, Event::Select(Vec::new())).0;
    let bview = browser(&state)?;
    let d = details(&state, &bview, true)?;
    assert_eq!(d.title.as_str(), "Pictures");
    assert_eq!(d.selection_count, 0);
    assert!(
        d.facts
            .iter()
            .any(|f| f.label.as_str() == "Bookmarked" && f.value.as_str() == "Yes")
    );
    assert!(
        d.facts
            .iter()
            .any(|f| f.label.as_str() == "Available space")
    );
    Ok(())
}

#[test]
fn every_narrow_page_declares_expected_affordances() {
    let folder = page_offers(NarrowPage::Folder);
    assert!(folder.contains(&NarrowAffordance::PlacesButton));
    assert!(folder.contains(&NarrowAffordance::ParentCrumbsMenu));
    assert!(folder.contains(&NarrowAffordance::SearchButton));
    assert!(folder.contains(&NarrowAffordance::DetailsButton));
    assert!(folder.contains(&NarrowAffordance::MainMenu));
    assert!(folder.contains(&NarrowAffordance::TwoLineRows));
    assert!(folder.contains(&NarrowAffordance::CompactFooter));

    let places = page_offers(NarrowPage::Places);
    assert!(places.contains(&NarrowAffordance::BackButton));
    assert!(places.contains(&NarrowAffordance::PlacesList));

    let details_offers = page_offers(NarrowPage::Details);
    assert!(details_offers.contains(&NarrowAffordance::BackButton));
    assert!(details_offers.contains(&NarrowAffordance::DetailsBody));
}

proptest! {
    #[test]
    fn narrow_state_machine_preserves_invariants_across_resizes_and_navigation(
        ops in prop::collection::vec((0..11u8, 0..1400u32), 1..80)
    ) {
        let (mut state, fs) = fixtures::narrow().map_err(|e| TestCaseError::fail(e.to_string()))?;
        for (op, width) in ops {
            match op {
                0 => {
                    // Resize across arbitrary logical widths around 640 px.
                    let before_path = state.current().cloned();
                    let before_entries = state.entries().to_vec();
                    let before_selection = state.selection().clone();
                    let before_anchor = state.scroll_anchor().cloned();
                    let before_wide_mode = state.wide_mode();
                    let mode = LayoutMode::for_width(width, BREAKPOINT_PX);
                    let (next, cmd) = step(state, Event::LayoutChanged(mode));
                    prop_assert_eq!(cmd, Command::None);
                    prop_assert_eq!(next.current().cloned(), before_path);
                    prop_assert_eq!(next.entries(), before_entries.as_slice());
                    prop_assert_eq!(next.selection(), &before_selection);
                    prop_assert_eq!(next.scroll_anchor().cloned(), before_anchor);
                    prop_assert_eq!(next.wide_mode(), before_wide_mode);
                    state = next;
                }
                1 => state = step(state, Event::NarrowNavigate(NarrowPage::Places)).0,
                2 => state = step(state, Event::NarrowNavigate(NarrowPage::Details)).0,
                3 => state = step(state, Event::NarrowNavigate(NarrowPage::Folder)).0,
                4 => state = step(state, Event::NarrowBack).0,
                5 => state = step(state, Event::ViewChanged(ViewMode::Grid)).0,
                6 => state = step(state, Event::ViewChanged(ViewMode::List)).0,
                7 => {
                    if let Some(item) = state.entries().get((width as usize) % state.entries().len().max(1)) {
                        let key = item.key();
                        state = step(state, Event::Select(vec![key.clone()])).0;
                        let frac = Permille::new((width % 1001) as u16)
                            .map_err(|e| TestCaseError::fail(e.to_string()))?;
                        state = step(state, Event::Scrolled(Some(ScrollAnchor { entry: key, fraction: frac }))).0;
                    }
                }
                8 => {
                    // Navigate to Home or Pictures and complete listing.
                    let target = if width.is_multiple_of(2) {
                        Path::parse("/home/test")
                    } else {
                        Path::parse("/home/test/Pictures")
                    }
                    .map_err(|e| TestCaseError::fail(e.to_string()))?;
                    let (loading, cmd) = step(state, Event::GoTo(target));
                    state = if let Command::List(req, path) = cmd {
                        let res = fixtures::listing(&fs, &path);
                        step(loading, Event::Listed(req, res)).0
                    } else {
                        loading
                    };
                    prop_assert_eq!(state.narrow_page(), NarrowPage::Folder);
                }
                9 => {
                    // Explicit 639 -> 640 -> 639 round trip preserves state and restores wide mode.
                    let snap_path = state.current().cloned();
                    let snap_sel = state.selection().clone();
                    let snap_anchor = state.scroll_anchor().cloned();
                    let snap_mode = state.wide_mode();
                    let at_639 = step(state, Event::LayoutChanged(LayoutMode::for_width(639, BREAKPOINT_PX))).0;
                    prop_assert_eq!(at_639.presentation(), Presentation::NarrowRows);
                    let at_640 = step(at_639, Event::LayoutChanged(LayoutMode::for_width(640, BREAKPOINT_PX))).0;
                    prop_assert_eq!(at_640.current().cloned(), snap_path);
                    prop_assert_eq!(at_640.selection(), &snap_sel);
                    prop_assert_eq!(at_640.scroll_anchor().cloned(), snap_anchor);
                    prop_assert_eq!(at_640.wide_mode(), snap_mode);
                    prop_assert_eq!(
                        at_640.presentation(),
                        Presentation::for_layout(LayoutMode::Wide, snap_mode)
                    );
                    state = at_640;
                }
                _ => {
                    state = step(state, Event::Select(Vec::new())).0;
                }
            }

            // Stack invariants hold after every single event.
            let stack = state.narrow_stack();
            prop_assert!(!stack.is_empty());
            prop_assert!(stack.len() <= 3);
            prop_assert_eq!(stack[0], NarrowPage::Folder);
            for (i, a) in stack.iter().enumerate() {
                for b in stack.iter().skip(i + 1) {
                    prop_assert_ne!(a, b);
                }
            }
            if state.layout().is_wide() {
                prop_assert_eq!(stack, &[NarrowPage::Folder]);
                prop_assert!(!state.can_narrow_back());
                prop_assert_eq!(
                    state.presentation(),
                    Presentation::for_layout(LayoutMode::Wide, state.wide_mode())
                );
            } else {
                prop_assert_eq!(state.presentation(), Presentation::NarrowRows);
            }
        }
    }
}
