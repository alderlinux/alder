//! The door's cases (#1350): a grove, a grove with a folder, the host.
use super::*;
use crate::{Command, Event, State, WindowView, step, view};
use groves_core::kernel::GroveName;
use std::path::PathBuf;

fn work() -> GroveName {
    GroveName::parse("work").unwrap()
}

fn row(state: GroveState) -> GroveInfo {
    GroveInfo {
        name: work(),
        monogram: 'W',
        dye: Tile::Ochre,
        state,
        updates: None,
        is_default: false,
        home: "/home/u/Groves/work".into(),
    }
}

fn open(folder: Option<&str>, rows: Vec<GroveInfo>) -> (State, Command) {
    let folder = folder.map(PathBuf::from);
    let (state, command) = step(State::default(), Event::OpenGrove(work(), folder));
    let Command::ReadGrove(name, place) = command else {
        panic!("not the menu's route: {command:?}");
    };
    step(state, Event::GroveRead(name, place, rows))
}

#[test]
fn a_grove_door_takes_the_menu_route_into_the_grove() {
    let (mut state, command) = open(None, vec![row(GroveState::Running)]);
    assert!(matches!(
        command,
        Command::Start(_, Target::Grove { name, .. }) if name == work()
    ));
    assert_eq!(state.take_notice(), None);
    let (_, command) = open(None, vec![row(GroveState::Stopped)]);
    assert!(matches!(command, Command::WatchGrove(_, name) if name == work()));
}

#[test]
fn only_a_folder_that_is_not_the_groves_own_is_said_unused_and_only_once() {
    for own in ["/home/u/Groves/work", "/home/u/Groves/work/Projects"] {
        let (mut state, _) = open(Some(own), vec![row(GroveState::Running)]);
        assert_eq!(state.take_notice(), None, "{own}");
    }
    let (mut state, command) = open(Some("/home/u/other"), vec![row(GroveState::Running)]);
    assert!(matches!(command, Command::Start(_, Target::Grove { .. })));
    assert!(state.take_notice().unwrap().as_str().contains("not used"));
    assert_eq!(state.take_notice(), None);
}

#[test]
fn a_grove_that_cannot_be_opened_never_becomes_a_host_tab() {
    for rows in [vec![], vec![row(GroveState::Error)]] {
        let (mut state, command) = open(Some("/x"), rows);
        assert!(matches!(command, Command::Notice(_)), "{command:?}");
        assert_eq!(state.focused(), None);
        assert_eq!(state.take_notice(), None);
    }
}

#[test]
fn a_failed_start_of_the_only_tab_keeps_the_window_to_say_why() {
    let (state, command) = open(None, vec![row(GroveState::Stopped)]);
    let Command::WatchGrove(id, _) = command else {
        panic!("not watched: {command:?}");
    };
    let (state, command) = step(state, Event::GroveStatus(id, None));
    assert!(matches!(command, Command::Notice(_)), "{command:?}");
    assert!(matches!(view(&state), Ok(WindowView::Empty(_))));
}

#[test]
fn a_host_door_starts_in_its_folder() {
    let (state, command) = step(State::default(), Event::OpenHost(Some("/srv/x".into())));
    let Command::StartAt(id, folder) = command else {
        panic!("not started there: {command:?}");
    };
    assert_eq!(folder, PathBuf::from("/srv/x"));
    assert_eq!(state.focused(), Some(id));
    let (_, command) = step(state, Event::OpenHost(None));
    assert!(matches!(command, Command::Start(_, Target::Host)));
}
