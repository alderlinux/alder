use crate::*;
use alder_view::Chip;
use proptest::prelude::*;

fn split(s: &mut State, axis: Axis) -> PaneId {
    let Command::Start(id, Target::Host) = s.event(Event::SplitCurrent(axis)) else {
        panic!("host split")
    };
    id
}

fn host() -> (State, PaneId) {
    let (s, Command::Start(id, _)) = step(State::default(), Event::ChooseHost) else {
        panic!("host tab")
    };
    (s, id)
}

#[test]
fn direction_crosses_the_shared_edge_with_most_overlap_without_wrapping() {
    use Axis::{Horizontal, Vertical};
    use Direction::*;
    let (mut s, left) = host();
    assert!(!s.is_split());
    let upper = split(&mut s, Horizontal);
    let lower = split(&mut s, Vertical);
    assert!(s.is_split());
    for (direction, expected) in [
        (Right, lower),
        (Up, upper),
        (Up, upper),
        (Left, left),
        (Down, left),
        (Right, upper),
        (Down, lower),
    ] {
        s.event(Event::MoveFocus(direction));
        assert_eq!(s.focused(), Some(expected));
    }
    let Tree::Split(_, _, right) = s.tree(TabId(left)).unwrap() else {
        panic!()
    };
    let Tree::Split(divider, _, _) = **right else {
        panic!()
    };
    s.event(Event::Resize(divider.id, Share::new(1, 4).unwrap()));
    s.event(Event::MoveFocus(Left));
    let bottom_left = split(&mut s, Vertical);
    s.event(Event::MoveFocus(Right));
    assert_eq!(s.focused(), Some(lower));
    s.event(Event::MoveFocus(Up));
    s.event(Event::MoveFocus(Left));
    assert_eq!(s.focused(), Some(left));
    s.event(Event::FocusPane(bottom_left));
    crate::tests::confirmed(&mut s, Event::CloseFocused);
    s.event(Event::MoveFocus(Right));
    assert_eq!(s.focused(), Some(lower));
    crate::tests::confirmed(&mut s, Event::CloseFocused);
    let before = s.clone();
    s.event(Event::Resize(divider.id, Share::new(1, 2).unwrap()));
    assert_eq!(s, before);
    crate::tests::confirmed(&mut s, Event::CloseFocused);
    assert_eq!(s.focused(), Some(left));
    assert_eq!(
        crate::tests::confirmed(&mut s, Event::CloseFocused),
        Command::CloseWindow
    );
}

#[test]
fn named_splits_recheck_the_original_leaf_and_wait_without_substitution() {
    let mut s = fixtures::new_tab_menu().unwrap();
    let original = s.clone();
    let pane = s.focused().unwrap();
    let place = Placement::Split(pane, Axis::Vertical);
    let rows = || {
        original
            .menu()
            .iter()
            .map(|r| r.info.clone())
            .collect::<Vec<_>>()
    };
    let work = GroveName::parse("work").unwrap();
    let data = GroveName::parse("data").unwrap();
    assert_eq!(
        s.event(Event::SplitCurrent(Axis::Vertical)),
        Command::ReadGrove(work.clone(), place)
    );
    assert_eq!(
        s.event(Event::SplitGrove(data.clone(), Axis::Vertical)),
        Command::ReadGrove(data.clone(), place)
    );
    assert!(matches!(
        s.event(Event::GroveRead(data.clone(), place, vec![])),
        Command::Notice(_)
    ));
    assert_eq!(s, original);
    s.event(Event::NextTab);
    let switched = s.clone();
    assert_eq!(
        s.event(Event::GroveRead(data.clone(), place, rows())),
        Command::None
    );
    assert_eq!(s, switched);
    s.event(Event::PreviousTab);
    for cancel in [false, true] {
        let Command::WatchGrove(id, _) = s.event(Event::GroveRead(data.clone(), place, rows()))
        else {
            panic!()
        };
        assert_eq!(
            s.event(Event::GroveStatus(id, Some(GroveState::Stopped))),
            Command::StartGrove(id)
        );
        if cancel {
            assert_eq!(s.event(Event::CloseFocused), Command::None);
            assert!(s.close_question().is_none());
        } else {
            assert!(matches!(
                s.event(Event::GroveDeadline(id, None)),
                Command::Notice(_)
            ));
        }
        assert_eq!(
            s.event(Event::GroveStatus(id, Some(GroveState::Running))),
            Command::None
        );
        assert_eq!(s.focused(), Some(pane));
        assert_eq!(view(&s), view(&original));
    }
    let Command::Start(id, Target::Grove { name, .. }) =
        s.event(Event::GroveRead(work.clone(), place, rows()))
    else {
        panic!()
    };
    assert_eq!(name, work);
    s.event(Event::NextTab);
    let active = s.focused();
    assert!(matches!(
        s.event(Event::SpawnFailed(id)),
        Command::Notice(_)
    ));
    assert_eq!(s.focused(), active);
    assert_eq!(view(&s), view(&switched));
}

proptest! {
    #[test]
    fn resizing_preserves_every_session_and_clamps_both_sides(start in any::<i32>(), total in 2..=i32::MAX, extent in 2..=i32::MAX) {
        let share = Share::new(start,total).unwrap();
        prop_assert!((1..extent).contains(&share.position(extent).unwrap()));
        let (mut s,a) = host();
        let b = split(&mut s,Axis::Horizontal);
        let Tree::Split(divider,_,_) = *s.tree(TabId(a)).unwrap() else { panic!() };
        let before = view(&s);
        prop_assert_eq!(s.event(Event::Resize(divider.id,share)),Command::None);
        prop_assert_eq!(view(&s),before);
        prop_assert_eq!(s.focused(),Some(b));
        s.event(Event::MoveFocus(Direction::Left));
        prop_assert_eq!(s.focused(),Some(a));
        s.event(Event::MoveFocus(Direction::Right));
        prop_assert_eq!(s.focused(),Some(b));
    }
}

#[test]
fn three_splits_preserves_all_five_sessions_and_follows_the_selected_leaf() {
    let mut s = fixtures::named("three-splits").unwrap();
    let WindowView::Tabs(tabs) = view(&s).unwrap() else {
        panic!()
    };
    let [current, release, site] = tabs.as_slice() else {
        panic!()
    };
    assert_eq!(release.activity, Activity::Finished);
    assert_eq!(site.activity, Activity::Quiet);
    assert_eq!(current.activity, Activity::Running);
    let [left, top, bottom] = current.panes.as_slice() else {
        panic!()
    };
    assert_eq!(s.focused(), Some(left.id));
    for (pane, name, dir) in [
        (left, "rust", "~/Projects/alder"),
        (top, "rust", "~/Projects/alder/crates/snap"),
        (bottom, "work", "~/Projects/site"),
    ] {
        assert!(matches!(&pane.target,Chip::Grove {name:actual,..} if actual.as_str()==name));
        assert_eq!(pane.detail.as_str(), dir);
        assert!(!fixtures::recording(pane).is_empty());
    }
    s.event(Event::MoveFocus(Direction::Right));
    assert_eq!(s.focused(), Some(top.id));
    s.event(Event::MoveFocus(Direction::Down));
    assert_eq!(s.focused(), Some(bottom.id));
    s.event(Event::NextTab);
    s.event(Event::PreviousTab);
    let WindowView::Tabs(returned) = view(&s).unwrap() else {
        panic!()
    };
    let [current, release, site] = returned.as_slice() else {
        panic!()
    };
    assert_eq!(current.pane, bottom.id);
    assert_eq!(current.target, bottom.target);
    assert_eq!(current.title, bottom.title);
    assert_eq!(
        current.panes.len() + release.panes.len() + site.panes.len(),
        5
    );
    assert_eq!(release.activity, Activity::Quiet);
}

#[test]
fn a_host_split_spawn_failure_is_not_a_reason_to_start_another_shell() {
    let (mut state, first) = host();
    let second = split(&mut state, Axis::Vertical);
    let before = view(&state);
    let failed = split(&mut state, Axis::Horizontal);
    assert!(matches!(
        state.event(Event::SpawnFailed(failed)),
        Command::Notice(_)
    ));
    assert_eq!(state.focused(), Some(second));
    assert_eq!(view(&state), before);
    assert_eq!(state.event(Event::SessionExited(failed)), Command::None);
    assert_eq!(state.event(Event::SessionExited(second)), Command::None);
    assert_eq!(state.focused(), Some(first));
}

#[test]
fn failure_of_the_original_tab_launch_does_not_take_focus_from_a_new_sibling() {
    let (mut s, previous) = host();
    let Command::Start(original, Target::Host) = s.event(Event::ChooseHost) else {
        panic!()
    };
    let sibling = split(&mut s, Axis::Horizontal);
    assert!(matches!(
        s.event(Event::SpawnFailed(original)),
        Command::Notice(_)
    ));
    assert_eq!(s.focused(), Some(sibling));
    assert_eq!(
        crate::tests::confirmed(&mut s, Event::CloseFocused),
        Command::None
    );
    assert_eq!(s.focused(), Some(previous));
}
