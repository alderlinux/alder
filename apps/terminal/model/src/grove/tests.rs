use crate::*;
use alder_view::Chip;
use groves_core::fake::{FakeGroves, Request};
use groves_core::port::{Groves, Row};
use proptest::prelude::*;

fn scripted(name: &str, state: &str) -> FakeGroves {
    let chosen = Row {
        name: name.into(),
        image: "quay.io/toolbx/ubuntu-toolbox:26.04".into(),
        state: state.into(),
        updates: -1,
        is_default: true,
    };
    let other = Row {
        name: "not-default".into(),
        is_default: false,
        ..chosen.clone()
    };
    FakeGroves::new("/Groves", &[other, chosen])
}

fn default_tab(state: &mut State, port: &dyn Groves) -> Command {
    assert_eq!(state.event(Event::NewDefaultTab), Command::ReadDefault);
    state.event(Event::DefaultRead(port.default_grove()))
}

// TM2 concerns a usable default. A reported but deleting, broken or
// missing grove, like a refused start, cannot provide the requested shell.
proptest! {
    #[test]
    fn tm2_grove_first(tape in prop::collection::vec((0..13u8, "[a-z0-9]{1,12}"), 1..32)) {
        let mut state = State::default();
        for (op, name) in tape {
            let port = match op {
                0 => FakeGroves::unavailable(),
                1 => FakeGroves::default(),
                2..=4 => scripted(&name, "stopped"),
                5 => scripted(&name, "future-version"),
                7 => scripted(&name, "error"),
                8 => scripted(&name, "image-missing"),
                9 => scripted(&name, "deleting"),
                10 => scripted(&name, "creating"),
                11 => scripted(&name, "updating"),
                _ => scripted(&name, "running"),
            };
            if op == 6 { port.fail_next(PortError::Malformed("list".into())); }
            let count = state.tabs.len();
            let mut command = default_tab(&mut state, &port);
            if matches!(op, 2..=4 | 10) {
                let Command::WatchGrove(id, grove) = command else {panic!("expected watch before entry")};
                prop_assert_eq!(grove.as_str(), name.as_str());
                let WindowView::Tabs(tabs) = view(&state).unwrap() else {panic!("waiting tab missing")};
                prop_assert!(tabs.last().unwrap().title.as_str().contains("Starting"));
                if op == 10 {
                    prop_assert_eq!(state.event(Event::GroveStatus(id, Some(GroveState::Creating))), Command::None);
                    port.set_state(&grove, GroveState::Stopped, None);
                }
                let status = port.default_grove().unwrap().map(|g| g.state);
                prop_assert_eq!(state.event(Event::GroveStatus(id, status)), Command::StartGrove(id));
                prop_assert_eq!(state.event(Event::GroveStatus(id, Some(GroveState::Stopped))), Command::None);
                if op == 3 { port.fail_next(PortError::Unavailable("gone".into())); }
                if op == 4 { port.remove(&grove); }
                let started = port.start(&grove);
                let status = started.ok().and_then(|()| port.default_grove().unwrap().map(|g| g.state));
                command = state.event(Event::GroveStatus(id, status));
                prop_assert_eq!(port.requests(), vec![Request::Start(grove)]);
            } else {
                prop_assert!(port.requests().is_empty());
            }
            let Command::Start(id, target) = command else {panic!("no session")};
            prop_assert_eq!(state.tabs.len(), count + 1);
            prop_assert_eq!(state.focused(), Some(id));
            let WindowView::Tabs(tabs) = view(&state).unwrap() else {panic!("no tabs")};
            let tab = tabs.last().unwrap();
            if matches!(op, 0 | 1 | 3 | 4 | 6..=9) {
                prop_assert_eq!(target, Target::Host);
                let Chip::Tag {icon: Some(icon), text} = &tab.target else {panic!("unmarked host")};
                prop_assert_eq!((icon.as_str(), text.as_str()), ("lock", "Alder (system)"));
            } else {
                let Target::Grove {name: actual, ..} = target else {panic!("lost default")};
                prop_assert_eq!(actual.as_str(), name.as_str());
                let Chip::Grove {name: label, monogram, dye} = &tab.target else {panic!("missing grove")};
                prop_assert_eq!(label.as_str(), name.as_str());
                prop_assert_eq!(monogram.letter(), actual.monogram());
                prop_assert_eq!(*dye, Dye::Ochre);
            }
        }
    }
}

#[test]
fn waiting_requires_readiness_and_preserves_the_selected_tab() {
    let port = scripted("work", "stopped");
    let mut state = State::default();
    let Command::WatchGrove(pane, name) = default_tab(&mut state, &port) else {
        panic!("not waiting")
    };
    assert_eq!(
        state.event(Event::GroveStatus(pane, Some(GroveState::Stopped))),
        Command::StartGrove(pane)
    );
    state.event(Event::NewTab(Target::Host));
    let current = state.focused();
    for status in [
        GroveState::Stopped,
        GroveState::Creating,
        GroveState::Other("starting".into()),
    ] {
        assert_eq!(
            state.event(Event::GroveStatus(pane, Some(status))),
            Command::None
        );
    }
    assert!(
        matches!(state.event(Event::GroveStatus(pane, Some(GroveState::Running))), Command::Start(id, Target::Grove {name: requested, ..}) if id == pane && requested == name)
    );
    assert_eq!(state.focused(), current);
    // Late deadline, removal and duplicate readiness cannot replace a live session.
    let before = state.clone();
    assert_eq!(state.event(Event::GroveDeadline(pane, None)), Command::None);
    port.remove(&name);
    for status in [None, Some(GroveState::Running)] {
        assert_eq!(state.event(Event::GroveStatus(pane, status)), Command::None);
        assert_eq!(state, before);
    }
    assert!(matches!(
        default_tab(&mut state, &port),
        Command::Start(_, Target::Host)
    ));
    assert_eq!(state.event(Event::SessionExited(pane)), Command::None);
    assert_eq!(state.tabs.len(), 2);
}

#[test]
fn a_closed_wait_cannot_start_and_a_failed_wait_falls_back_once() {
    let port = scripted("work", "stopped");
    let mut state = State::default();
    let Command::WatchGrove(closed, _) = default_tab(&mut state, &port) else {
        panic!("not waiting")
    };
    state.event(Event::CloseCurrent);
    let Command::WatchGrove(id, _) = default_tab(&mut state, &port) else {
        panic!("not waiting")
    };
    assert_eq!(
        state.event(Event::GroveStatus(closed, Some(GroveState::Running))),
        Command::None
    );
    let Command::Start(host, Target::Host) = state.event(Event::GroveStatus(id, None)) else {
        panic!("not on host")
    };
    assert_ne!(id, host);
    assert_eq!(
        state.event(Event::GroveStatus(id, Some(GroveState::Running))),
        Command::None
    );
    assert_eq!(state.focused(), Some(host));
    assert_eq!(state.event(Event::SpawnFailed(host)), Command::CloseWindow);
}

#[test]
fn only_failure_to_spawn_can_replace_a_grove_not_a_child_exit() {
    let port = scripted("work", "running");
    let mut state = State::default();
    let Command::Start(id, Target::Grove { .. }) = default_tab(&mut state, &port) else {
        panic!("missing default")
    };
    let tab = state.active;
    assert_eq!(
        state.clone().event(Event::SessionExited(id)),
        Command::CloseWindow
    );
    let Command::Start(host, Target::Host) = state.event(Event::SpawnFailed(id)) else {
        panic!("missing host fallback")
    };
    assert_ne!(host, id);
    assert_eq!(state.active, tab);
    assert_eq!(state.event(Event::SessionExited(id)), Command::None);
    assert_eq!(state.event(Event::SpawnFailed(id)), Command::None);
    assert_eq!(state.focused(), Some(host));
    assert_eq!(
        state.event(Event::SessionExited(host)),
        Command::CloseWindow
    );
}

#[test]
fn creation_can_complete_without_a_second_start_and_a_deadline_rechecks_readiness() {
    let port = scripted("work", "creating");
    for status in [
        GroveState::Running,
        GroveState::Updating,
        GroveState::Stopped,
        GroveState::Creating,
        GroveState::Other("later".into()),
    ] {
        let mut state = State::default();
        let Command::WatchGrove(id, _) = default_tab(&mut state, &port) else {
            panic!("not watching")
        };
        let ready = matches!(status, GroveState::Running | GroveState::Updating);
        let command = state.event(Event::GroveDeadline(id, Some(status)));
        if ready {
            assert!(matches!(command, Command::Start(_, Target::Grove { .. })));
        } else {
            assert!(matches!(command, Command::Start(_, Target::Host)));
        }
    }
}

// The tab already carries the grove's chip, so a shell title that begins with the grove's own
// name ("rust: ~/Projects") is shown without it; other titles are untouched.
#[test]
fn a_title_does_not_repeat_the_grove_name() {
    let port = scripted("rust", "running");
    let mut state = State::default();
    let Command::Start(id, Target::Grove { .. }) = default_tab(&mut state, &port) else {
        panic!("missing default")
    };
    for (reported, shown) in [
        ("rust: ~/Projects", "~/Projects"),
        ("rust:~/Projects", "~/Projects"),
        ("rust", "rust"),
        ("rustc: ~/Projects", "rustc: ~/Projects"),
        ("user@rust: ~", "user@rust: ~"),
        ("cargo watch", "cargo watch"),
    ] {
        state.event(Event::Title(id, Text::new(reported)));
        let WindowView::Tabs(tabs) = view(&state).unwrap() else {
            panic!("no tabs")
        };
        assert_eq!(tabs[0].title.as_str(), shown, "{reported}");
        assert_eq!(tabs[0].panes[0].title.as_str(), shown, "{reported}");
    }
}
