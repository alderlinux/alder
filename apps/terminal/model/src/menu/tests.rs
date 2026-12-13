use crate::*;
use groves_core::{
    fake::FakeGroves,
    port::{Groves, Row},
};
use proptest::prelude::*;
use std::collections::BTreeSet;

fn port(rows: &[(String, bool)]) -> FakeGroves {
    let rows = rows
        .iter()
        .map(|(name, is_default)| Row {
            name: name.clone(),
            image: "ubuntu:latest".into(),
            state: "running".into(),
            updates: -1,
            is_default: *is_default,
        })
        .collect::<Vec<_>>();
    FakeGroves::new("/Groves", &rows)
}

proptest! {
    #[test]
    fn tm4_targets_ordered(rows in prop::collection::vec(("[a-d]{1,3}", any::<bool>()), 0..55)) {
        let port = port(&rows);
        let default = port.default_grove().unwrap().map(|g| g.name);
        let (state, _) = step(State::default(), Event::TargetsChanged(port.list().unwrap()));
        let names = rows.iter().map(|(name,_)| name.as_str()).collect::<BTreeSet<_>>();
        let first = default.as_ref().map(GroveName::as_str);
        let expected = first.into_iter().chain(names.into_iter().filter(|&name| Some(name) != first)).map(Some).chain([None]).collect::<Vec<_>>();
        let actual = state.targets().map(|target| match target {
            Target::Host => None, Target::Grove {name,..} => Some(name.as_str())
        }).collect::<Vec<_>>();
        prop_assert_eq!(actual, expected);
        for (position,row) in (1..).zip(state.menu()) {
            prop_assert_eq!(row.info.is_default, Some(&row.info.name) == default.as_ref());
            let key = if row.info.is_default { Some(MenuKey::Default) } else if position <= 9 {Some(MenuKey::Number(position))} else {None};
            prop_assert_eq!(row.key,key);
        }
    }
}

#[test]
fn filter_does_not_renumber_or_change_a_choice() {
    let state = fixtures::new_tab_menu().unwrap();
    let names = state
        .menu()
        .iter()
        .map(|row| row.info.name.as_str())
        .collect::<Vec<_>>();
    assert_eq!(names, ["work", "data", "rust", "sandbox"]);
    let row = state
        .menu()
        .iter()
        .find(|row| row.matches(" RUs "))
        .unwrap();
    assert_eq!(row.key, Some(MenuKey::Number(3)));
    let name = row.info.name.clone();
    let mut state = state.clone();
    assert_eq!(
        state.event(Event::ChooseGrove(name.clone())),
        Command::ReadGrove(name.clone(), Placement::Tab)
    );
    let list = port(&[("rust".into(), true), ("other".into(), false)])
        .list()
        .unwrap();
    assert!(
        matches!(state.event(Event::GroveRead(name.clone(), Placement::Tab, list)), Command::Start(_, Target::Grove {name: actual, ..}) if actual == name)
    );
}

#[test]
fn stale_or_failed_explicit_choices_never_fall_back_or_disturb_a_live_tab() {
    let mut state = fixtures::new_tab_menu().unwrap();
    let before = state.clone();
    let name = GroveName::parse("data").unwrap();
    assert!(matches!(
        state.event(Event::GroveRead(name.clone(), Placement::Tab, vec![])),
        Command::Notice(_)
    ));
    assert_eq!(state, before);
    let list = state
        .menu()
        .iter()
        .map(|r| r.info.clone())
        .collect::<Vec<_>>();
    let Command::WatchGrove(id, selected) =
        state.event(Event::GroveRead(name.clone(), Placement::Tab, list.clone()))
    else {
        panic!("must wait")
    };
    assert_eq!(selected, name);
    assert_eq!(
        state.event(Event::GroveStatus(id, Some(GroveState::Stopped))),
        Command::StartGrove(id)
    );
    assert!(matches!(
        state.event(Event::GroveStatus(id, None)),
        Command::Notice(_)
    ));
    assert_eq!(state.focused(), before.focused());
    assert_eq!(view(&state), view(&before));
    let Command::Start(id, Target::Grove { .. }) = state.event(Event::GroveRead(
        GroveName::parse("work").unwrap(),
        Placement::Tab,
        list,
    )) else {
        panic!("must enter")
    };
    assert!(matches!(
        state.event(Event::SpawnFailed(id)),
        Command::Notice(_)
    ));
    assert_eq!(state.focused(), before.focused());
    assert_eq!(view(&state), view(&before));
    assert_eq!(state.event(Event::SpawnFailed(id)), Command::None);
    assert_eq!(state.event(Event::OpenGroves), Command::OpenGroves);
    assert!(matches!(
        state.event(Event::ChooseHost),
        Command::Start(_, Target::Host)
    ));
}

#[test]
fn filtering_can_reach_a_grove_beyond_the_numbered_keys() {
    let names = (1..=12)
        .map(|i| (format!("grove-{i:02}"), false))
        .collect::<Vec<_>>();
    let port = port(&names);
    let rows = port.list().unwrap();
    let (mut state, _) = step(State::default(), Event::TargetsChanged(rows.clone()));
    let name = GroveName::parse("grove-11").unwrap();
    let row = state.menu().iter().find(|row| row.matches("11")).unwrap();
    assert_eq!(row.key, None);
    assert_eq!(
        state.menu_choice(MenuKey::Number(1)),
        Some(Event::ChooseGrove(GroveName::parse("grove-01").unwrap()))
    );
    assert_eq!(state.menu_choice(MenuKey::Number(10)), None);
    assert_eq!(
        state.event(Event::ChooseGrove(row.info.name.clone())),
        Command::ReadGrove(name.clone(), Placement::Tab)
    );
    assert!(
        matches!(state.event(Event::GroveRead(name.clone(), Placement::Tab, rows)),Command::Start(_,Target::Grove{name:target,..}) if target==name)
    );
}

#[test]
fn a_failed_background_choice_does_not_steal_focus_or_end_another_session() {
    let mut state = fixtures::new_tab_menu().unwrap();
    let rows = state.menu().iter().map(|r| r.info.clone()).collect();
    let name = GroveName::parse("sandbox").unwrap();
    let Command::WatchGrove(id, _) = state.event(Event::GroveRead(name, Placement::Tab, rows))
    else {
        panic!("must wait")
    };
    state.event(Event::PreviousTab);
    let active = state.focused();
    assert!(matches!(
        state.event(Event::GroveDeadline(id, Some(GroveState::Creating))),
        Command::Notice(_)
    ));
    assert_eq!(state.focused(), active);
    assert_eq!(
        state.event(Event::GroveStatus(id, Some(GroveState::Running))),
        Command::None
    );
    let Command::Start(host, Target::Host) = state.event(Event::ChooseHost) else {
        panic!("no host")
    };
    assert!(matches!(
        state.event(Event::SpawnFailed(host)),
        Command::Notice(_)
    ));
    assert_eq!(state.focused(), active);
}
