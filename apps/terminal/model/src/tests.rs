use super::*;
use alder_view::{Chip, ViewError};
use proptest::prelude::*;
use std::collections::BTreeSet;

// Exercise removal and focus through the actual confirmation path.
pub(super) fn confirmed(state: &mut State, event: Event) -> Command {
    let command = state.event(event);
    if let Some((id, dialog)) = state.close_question() {
        assert_eq!(command, Command::None);
        state.event(Event::CloseAnswered(id, dialog.confirm().id.clone()))
    } else {
        command
    }
}

fn leaves(tree: &Tree, ids: &mut Vec<PaneId>) {
    match tree {
        Tree::Pane(s) => ids.push(s.id),
        Tree::Split(_, a, b) => {
            leaves(a, ids);
            leaves(b, ids);
        }
    }
}
fn sibling(tree: &Tree, id: PaneId) -> Option<&Tree> {
    let Tree::Split(_, a, b) = tree else {
        return None;
    };
    match (&**a, &**b) {
        (Tree::Pane(s), _) if s.id == id => Some(b),
        (_, Tree::Pane(s)) if s.id == id => Some(a),
        _ => sibling(a, id).or_else(|| sibling(b, id)),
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
    fn tm1_tree_is_valid(tape in prop::collection::vec((0..18u8, any::<usize>()), 1..96)) {
        let mut state = State::default();
        let mut running = BTreeSet::new();
        for (op, n) in tape {
            let before = ids(&state);
            let event = if before.is_empty() || op == 0 { Event::NewTab(Target::Host) } else {
                let pane = before[n % before.len()];
                let owner = state.owner(pane).unwrap();
                match op {
                    1 | 2 => Event::Split { pane, target: Target::Host, axis: if op == 1 {Axis::Horizontal} else {Axis::Vertical} },
                    3 => Event::ClosePane(pane), 4 => Event::SessionExited(pane), 5 => Event::CloseTab(owner),
                    6 => Event::FocusPane(pane), 7 => Event::FocusTab(owner),
                    8 => Event::CommandFinished(pane), 9 => Event::CommandStarted(pane),
                    10 => Event::Title(pane, Text::new("build")),
                    11 => Event::Directory(pane, PathBuf::from("/work")),
                    12 => Event::TargetsChanged(vec![]),
                    13 => Event::MoveFocus(Direction::Left), 14 => Event::MoveFocus(Direction::Right),
                    15 => Event::MoveFocus(Direction::Up), 16 => Event::MoveFocus(Direction::Down),
                    _ => Event::Started,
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
            if let Event::CommandStarted(id) = event {
                running.insert(id);
            } else if let Event::CommandFinished(id) = event {
                running.remove(&id);
            }
            // A surviving tab remembers a selection even when another tab is active.
            let expected = match event {
                Event::ClosePane(id) | Event::SessionExited(id) => {
                    let owner = state.owner(id).unwrap();
                    let tab = &state.tabs[&owner];
                    sibling(&tab.root, id).map(|other| {
                        let mut allowed = Vec::new();
                        if tab.selected == id {
                            leaves(other, &mut allowed);
                        } else {
                            allowed.push(tab.selected);
                        }
                        (owner, allowed)
                    })
                }
                _ => None,
            };
            let mut next = state;
            let cmd = confirmed(&mut next, event);
            assert_valid(&next);
            if let Some((owner, allowed)) = expected {
                prop_assert!(allowed.contains(&next.tabs[&owner].selected));
            }
            if let WindowView::Tabs(tabs) = view(&next).unwrap() {
                for tab in tabs {
                    let mut panes = Vec::new();
                    leaves(next.tree(tab.id).unwrap(), &mut panes);
                    prop_assert!(tab.panes.iter().map(|view|view.id).eq(panes.iter().copied()));
                    prop_assert!(tab.panes.iter().any(|view| view.id==tab.pane && view.target==tab.target));
                    prop_assert_eq!(tab.activity == Activity::Running, panes.iter().any(|id| running.contains(id)));
                    prop_assert!(!tab.current || tab.activity != Activity::Finished);
                }
            }
            if !removed.is_empty() {
                prop_assert_eq!(ids(&next), before.into_iter().filter(|id| !removed.contains(id)).collect::<Vec<_>>());
                prop_assert!(removed_tab.is_none_or(|id| next.tree(id).is_none()));
            }
            prop_assert_eq!(cmd == Command::CloseWindow, next.tabs.is_empty());
            state = next;
        }
    }
}

fn split(state: &mut State, pane: PaneId, axis: Axis) -> PaneId {
    state.event(Event::Split {
        pane,
        axis,
        target: Target::Host,
    });
    state.focused().unwrap()
}

#[test]
fn closing_a_pane_focuses_the_near_edge_of_its_sibling() {
    let mut state = State::default();
    state.event(Event::NewTab(Target::Host));
    let a = state.focused().unwrap();
    let b = split(&mut state, a, Axis::Horizontal);
    let c = split(&mut state, b, Axis::Horizontal);
    // a | (b | c): closing b promotes c, not the equally close a.
    for (closed, expected) in [(a, b), (b, c), (c, b)] {
        let (mut next, _) = step(state.clone(), Event::FocusPane(closed));
        confirmed(&mut next, Event::ClosePane(closed));
        assert_eq!(next.focused(), Some(expected));
    }
    confirmed(&mut state, Event::ClosePane(b));
    assert_eq!(state.focused(), Some(c));
}

#[test]
fn an_exiting_session_promotes_the_last_leaf_on_its_left_even_while_hidden() {
    let mut state = State::default();
    state.event(Event::NewTab(Target::Host));
    let left = state.focused().unwrap();
    let right = split(&mut state, left, Axis::Horizontal);
    let bottom = split(&mut state, left, Axis::Vertical);
    state.event(Event::FocusPane(right));
    state.event(Event::NewTab(Target::Host));
    let visible = state.focused();
    state.event(Event::SessionExited(right));
    assert_eq!(state.focused(), visible);
    state.event(Event::FocusTab(TabId(left)));
    assert_eq!(state.focused(), Some(bottom));
}

fn mark(state: &State, id: TabId) -> Activity {
    let WindowView::Tabs(tabs) = view(state).unwrap() else {
        panic!("expected tabs")
    };
    tabs.iter().find(|tab| tab.id == id).unwrap().activity
}

#[test]
fn a_background_finish_waits_for_other_panes_and_a_visit_acknowledges_it() {
    let mut state = State::default();
    state.event(Event::NewTab(Target::Host));
    let a = state.focused().unwrap();
    let tab = TabId(a);
    state.event(Event::Split {
        pane: a,
        axis: Axis::Horizontal,
        target: Target::Host,
    });
    let b = state.focused().unwrap();
    state.event(Event::Split {
        pane: b,
        axis: Axis::Vertical,
        target: Target::Host,
    });
    state.event(Event::NewTab(Target::Host));
    state.event(Event::CommandStarted(a));
    state.event(Event::CommandStarted(b));
    state.event(Event::CommandFinished(b));
    assert_eq!(mark(&state, tab), Activity::Running);
    let mut visited = state.clone();
    visited.event(Event::FocusTab(tab));
    assert_eq!(mark(&visited, tab), Activity::Running);
    visited.event(Event::NewTab(Target::Host));
    confirmed(&mut visited, Event::ClosePane(a));
    assert_eq!(mark(&visited, tab), Activity::Quiet);
    state.event(Event::SessionExited(a));
    assert_eq!(mark(&state, tab), Activity::Finished);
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

proptest! {
    #[test]
    fn cycling_wraps_in_strip_order_and_acknowledges_hidden_output(count in 2usize..24, pick in any::<usize>()) {
        let mut state = State::default();
        for _ in 0..count {
            state.event(Event::NewTab(Target::Host));
        }
        let order = ids(&state);
        let i = pick % count;
        let here = order[i];
        let next = order[(i + 1) % count];
        state.event(Event::FocusPane(here));
        state.event(Event::Output(here));
        state.event(Event::Output(next));
        prop_assert_eq!(mark(&state, TabId(here)), Activity::Quiet);
        prop_assert_eq!(mark(&state, TabId(next)), Activity::Unseen);
        state.event(Event::NextTab);
        prop_assert_eq!(state.focused(), Some(next));
        state.event(Event::PreviousTab);
        prop_assert_eq!(state.focused(), Some(here));
        prop_assert_eq!(mark(&state, TabId(next)), Activity::Quiet);
        confirmed(&mut state, Event::CloseCurrent);
        let before = state.clone();
        state.event(Event::Output(here));
        prop_assert_eq!(&state, &before);
        prop_assert!(!ids(&state).contains(&here));
    }
}
