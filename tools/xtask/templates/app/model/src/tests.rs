use super::*;
use proptest::prelude::*;
use proptest::strategy::ValueTree;

/// One of each event the model has, with the arguments it takes drawn too: valid ids, stale
/// ids and ids that never existed. When you add a variant to [`Event`], `kind` below stops
/// compiling; add it there, and draw it here.
fn arb_event() -> impl Strategy<Value = Event> {
    prop_oneof![Just(Event::Started)]
}

/// No wildcard: this is what makes a new `Event` variant a compile error until it is listed,
/// and so until `arb_event` draws it.
fn kind(event: &Event) -> &'static str {
    match event {
        Event::Started => "started",
    }
}

#[test]
fn the_strategy_draws_every_kind_of_event() {
    let mut runner = proptest::test_runner::TestRunner::deterministic();
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..256 {
        if let Ok(tree) = arb_event().new_tree(&mut runner) {
            seen.insert(kind(&tree.current()));
        }
    }
    // Keep this list in step with `kind`: it is the list of variants.
    assert_eq!(seen.into_iter().collect::<Vec<_>>(), ["started"]);
}

proptest! {
    /// Whatever happened, the model still has a state, a command and a drawable view.
    #[test]
    fn any_events_leave_a_state_with_a_view(events in prop::collection::vec(arb_event(), 0..64)) {
        let mut state = State::default();
        for event in events {
            let (next, _command) = step(state, event);
            prop_assert!(view(&next).is_ok());
            state = next;
        }
    }
}

#[test]
fn starting_changes_nothing_and_asks_for_nothing() {
    let (next, command) = step(fixtures::empty(), Event::Started);
    assert_eq!(next, fixtures::empty());
    assert_eq!(command, Command::None);
}

#[test]
fn every_fixture_can_be_named_and_drawn() {
    for name in fixtures::NAMES {
        let state = fixtures::named(name);
        assert!(state.is_some(), "fixture {name} has no arm in `named`");
        assert!(
            state.is_some_and(|s| view(&s).is_ok()),
            "fixture {name} has no view the window can draw"
        );
    }
    assert!(fixtures::named("no such fixture").is_none());
}
