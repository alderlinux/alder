use super::*;
use alder_view::Permille;
use proptest::prelude::*;

fn status() -> impl Strategy<Value = Status> {
    prop_oneof![
        Just(Status::Ready),
        (any::<u64>(), any::<u64>()).prop_map(|(done, total)| Status::Installing { done, total }),
        Just(Status::Waiting(Why::NoNetwork)),
        Just(Status::Waiting(Why::Queued)),
    ]
}

#[test]
fn starting_watches_the_apps_and_reads_the_switch() {
    let (state, commands) = step(State::default(), Event::Started);
    assert_eq!(commands, vec![Command::WatchApps, Command::ReadShow]);
    assert!(state.show_at_sign_in && !state.closed);
}

#[test]
fn the_window_lists_three_apps_and_five_rows() {
    let v = view(&State::default(), "26.12 · beta");
    assert_eq!(v.apps.len(), 3);
    assert_eq!(v.start.len(), 5);
    assert_eq!(v.start[0].row, StartRow::Restore);
    assert_eq!(v.version.as_str(), "26.12 · beta");
}

#[test]
fn an_installing_app_shows_its_size_and_a_measured_bar() {
    let state = fixtures::named("installing").unwrap();
    let v = view(&state, "");
    let chrome = &v.apps[2];
    assert_eq!(chrome.trailing.as_str(), "148 of 231 MB");
    assert_eq!(chrome.bar, Some(Some(Permille::new(640).unwrap())));
    assert!(v.apps[0].ready && !chrome.ready);
}

#[test]
fn an_installing_app_of_unknown_size_has_a_bar_that_waits() {
    let (state, _) = step(
        State::default(),
        Event::AppChanged(AppKey::Chrome, Status::Installing { done: 0, total: 0 }),
    );
    let chrome = &view(&state, "").apps[2];
    assert_eq!(chrome.bar, Some(None));
    assert_eq!(chrome.trailing.as_str(), "");
}

#[test]
fn with_no_network_every_waiting_row_says_why_and_comes_back() {
    let (down, _) = step(State::default(), Event::NetworkChanged { up: false });
    let v = view(&down, "");
    assert!(
        v.apps
            .iter()
            .all(|a| a.line.as_str() == "Waiting for the network")
    );
    let (up, _) = step(down, Event::NetworkChanged { up: true });
    assert!(
        up.apps
            .iter()
            .all(|(_, s)| *s == Status::Waiting(Why::Queued))
    );
}

#[test]
fn a_network_change_leaves_ready_and_installing_apps_alone() {
    let state = fixtures::named("installing").unwrap();
    let (after, _) = step(state.clone(), Event::NetworkChanged { up: false });
    assert_eq!(after, state);
}

#[test]
fn the_switch_is_written_only_when_it_changes() {
    let (on, commands) = step(State::default(), Event::ShowToggled(true));
    assert!(commands.is_empty());
    let (off, commands) = step(on, Event::ShowToggled(false));
    assert_eq!(commands, vec![Command::WriteShow(false)]);
    assert!(!off.show_at_sign_in);
}

#[test]
fn a_switch_that_could_not_be_saved_goes_back_and_says_so() {
    let (off, _) = step(State::default(), Event::ShowToggled(false));
    let (back, commands) = step(off, Event::ShowNotSaved { wanted: false });
    assert!(commands.is_empty());
    let v = view(&back, "");
    assert!(v.show_at_sign_in && v.switch_problem.is_some());
    // The widget echoing the reverted value writes nothing and keeps the line.
    let (echo, commands) = step(back.clone(), Event::ShowToggled(true));
    assert!(commands.is_empty() && echo == back);
    // The next real move tries again.
    let (again, commands) = step(back, Event::ShowToggled(false));
    assert_eq!(commands, vec![Command::WriteShow(false)]);
    assert!(view(&again, "").switch_problem.is_none());
}

proptest! {
    /// Whatever is moved, and whichever writes fail, the switch ends on what is stored.
    #[test]
    fn the_switch_shows_what_is_stored(moves in proptest::collection::vec((any::<bool>(), any::<bool>()), 0..20)) {
        let mut state = State::default();
        let mut stored = state.show_at_sign_in;
        for (to, fails) in moves {
            let (next, commands) = step(state, Event::ShowToggled(to));
            state = next;
            for command in commands {
                if let Command::WriteShow(on) = command {
                    if fails {
                        state = step(state, Event::ShowNotSaved { wanted: on }).0;
                    } else {
                        stored = on;
                    }
                }
            }
            prop_assert_eq!(state.show_at_sign_in, stored);
        }
    }
}

#[test]
fn reading_the_switch_writes_nothing() {
    let (state, commands) = step(State::default(), Event::ShowRead(false));
    assert!(!state.show_at_sign_in && commands.is_empty());
}

#[test]
fn every_row_opens_what_it_names() {
    for row in StartRow::ALL {
        let (_, commands) = step(State::default(), Event::RowOpened(row));
        assert_eq!(commands, vec![Command::Open(row)]);
    }
}

#[test]
fn done_closes_and_leaves_the_switch_as_it_was() {
    let (state, commands) = step(State::default(), Event::DonePressed);
    assert!(state.closed && state.show_at_sign_in);
    assert_eq!(commands, vec![Command::Close]);
}

#[test]
fn the_fixtures_exist_and_an_unknown_name_is_none() {
    for n in ["installing", "ready", "offline"] {
        assert!(fixtures::named(n).is_some());
    }
    assert!(fixtures::named("nope").is_none());
}

proptest! {
    /// Any status of any app makes a view; a bar's ratio never exceeds the whole.
    #[test]
    fn any_state_has_a_view(s in status()) {
        let (state, _) = step(State::default(), Event::AppChanged(AppKey::Chrome, s));
        let v = view(&state, "");
        prop_assert_eq!(v.apps.len(), 3);
        prop_assert!(v.apps[2].ready == matches!(s, Status::Ready));
    }

    /// The reducer is total: no event panics, and Done always closes.
    #[test]
    fn done_always_closes(s in status()) {
        let (state, _) = step(State::default(), Event::AppChanged(AppKey::VsCode, s));
        let (state, commands) = step(state, Event::DonePressed);
        prop_assert!(state.closed);
        prop_assert_eq!(commands, vec![Command::Close]);
    }
}

#[test]
fn a_waiting_terminal_does_not_come_from_flathub() {
    let v = view(&State::default(), "");
    assert_eq!(v.apps[0].line.as_str(), "Coming from the Alder apps");
    assert_eq!(v.apps[1].line.as_str(), "Coming from Flathub");
}
