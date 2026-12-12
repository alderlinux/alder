use super::*;
use alder_view::{Chip, ViewError};
use proptest::prelude::*;
use std::collections::BTreeSet;

fn leaves(tree: &Tree, ids: &mut Vec<PaneId>) {
    match tree {
        Tree::Pane(s) => ids.push(s.id),
        Tree::Split(_, a, b) => {
            leaves(a, ids);
            leaves(b, ids);
        }
    }
}
fn ids(state: &State) -> Vec<PaneId> {
    let mut ids = Vec::new();
    for tab in state.tabs.values() {
        leaves(&tab.root, &mut ids);
    }
    ids
}
fn assert_valid(state: &State) {
    let ids = ids(state);
    assert_eq!(ids.len(), ids.iter().collect::<BTreeSet<_>>().len());
    assert_eq!(
        ids.iter()
            .filter(|id| Some(**id) == state.focused())
            .count(),
        usize::from(!state.tabs.is_empty())
    );
    for tab in state.tabs.values() {
        assert!(tab.root.get(tab.selected).is_some());
    }
}

proptest! {
    #[test]
    fn arbitrary_tab_and_pane_events_preserve_focus_and_tree(tape in prop::collection::vec((0..9u8, any::<usize>()), 1..96)) {
        let mut state = State::default();
        for (op, n) in tape {
            let before = ids(&state);
            let event = if before.is_empty() || op == 0 { Event::NewTab(Target::Host) } else {
                let pane = before[n % before.len()];
                let owner = state.owner(pane).unwrap();
                match op {
                    1 | 2 => Event::Split { pane, target: Target::Host, axis: if op == 1 {Axis::Horizontal} else {Axis::Vertical} },
                    3 => Event::ClosePane(pane), 4 => Event::SessionExited(pane), 5 => Event::CloseTab(owner),
                    6 => Event::FocusPane(pane), 7 => Event::FocusTab(owner), _ => Event::CommandFinished(pane),
                }
            };
            let (removed, removed_tab) = match event {
                Event::ClosePane(pane) | Event::SessionExited(pane) => {
                    let owner = state.owner(pane).unwrap();
                    (vec![pane], matches!(state.tree(owner), Some(Tree::Pane(_))).then_some(owner))
                }
                Event::CloseTab(id) => { let mut r = vec![]; leaves(state.tree(id).unwrap(), &mut r); (r, Some(id)) }
                _ => (Vec::new(), None),
            };
            let (next, cmd) = step(state, event);
            assert_valid(&next);
            if !removed.is_empty() {
                prop_assert_eq!(ids(&next), before.into_iter().filter(|id| !removed.contains(id)).collect::<Vec<_>>());
                prop_assert!(removed_tab.is_none_or(|id| next.tree(id).is_none()));
            }
            prop_assert_eq!(cmd == Command::CloseWindow, next.tabs.is_empty());
            state = next;
        }
    }
}

#[test]
fn fixture_matches_the_mockup_in_display_order() -> Result<(), ViewError> {
    let state = fixtures::named("three-tabs").unwrap();
    let WindowView::Tabs(tabs) = view(&state)? else {
        panic!("expected tabs")
    };
    let presentation: Vec<_> = tabs
        .iter()
        .map(|t| {
            let Chip::Grove {
                name,
                monogram,
                dye,
            } = &t.target
            else {
                panic!("expected grove")
            };
            (
                name.as_str(),
                monogram.letter(),
                *dye,
                t.title.as_str(),
                t.current,
                t.activity,
            )
        })
        .collect();
    assert_eq!(
        presentation,
        [
            ("work", 'U', Dye::Ochre, "alder", true, Activity::Quiet),
            (
                "work",
                'U',
                Dye::Ochre,
                "hugo server",
                false,
                Activity::Running
            ),
            (
                "rust",
                'F',
                Dye::Slate,
                "cargo watch",
                false,
                Activity::Quiet
            )
        ]
    );
    assert_eq!(state.targets().count(), 3);
    assert_eq!(state.targets().last(), Some(&Target::Host));
    let hidden = tabs[1].pane;
    let (state, _) = step(state, Event::CommandFinished(hidden));
    let WindowView::Tabs(tabs) = view(&state)? else {
        panic!("expected tabs")
    };
    assert_eq!(tabs[1].activity, Activity::Finished);
    let (state, _) = step(state, Event::FocusPane(hidden));
    let (state, _) = step(state, Event::FocusTab(tabs[0].id));
    let WindowView::Tabs(tabs) = view(&state)? else {
        panic!("expected tabs")
    };
    assert_eq!(tabs[1].activity, Activity::Quiet);
    Ok(())
}

#[test]
fn session_updates_do_not_retarget_after_exit() -> Result<(), ViewError> {
    let (s, Command::Start(old, Target::Host)) =
        step(fixtures::empty(), Event::NewTab(Target::Host))
    else {
        panic!("expected start")
    };
    let (s, _) = step(s, Event::Directory(old, PathBuf::from("/work")));
    assert_eq!(
        s.tree(TabId(old)).unwrap().first().directory.as_deref(),
        Some(std::path::Path::new("/work"))
    );
    let (s, command) = step(s, Event::SessionExited(old));
    assert_eq!(command, Command::CloseWindow);
    let (s, _) = step(s, Event::NewTab(Target::Host));
    let (next, command) = step(s.clone(), Event::Title(old, Text::new("late")));
    assert_eq!((next, command), (s.clone(), Command::None));
    let WindowView::Tabs(tabs) = view(&s)? else {
        panic!("expected tab")
    };
    assert!(
        matches!(&tabs[0].target, Chip::Tag { icon: Some(icon), text } if icon.as_str() == "lock" && text.as_str() == "Alder (system)")
    );
    Ok(())
}

#[test]
fn starting_changes_nothing_and_asks_for_nothing() {
    assert_eq!(
        step(fixtures::empty(), Event::Started),
        (fixtures::empty(), Command::None)
    );
}

#[test]
fn the_empty_model_says_no_shell_is_running() {
    assert!(
        matches!(view(&fixtures::empty()), Ok(WindowView::Empty(v)) if v.title.as_str() == "No shell running" && v.actions.is_empty())
    );
}
