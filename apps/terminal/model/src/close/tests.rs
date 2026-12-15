use crate::*;
use alder_view::Emphasis;
use proptest::prelude::*;

fn panes(state: &State) -> Vec<PaneId> {
    match view(state).unwrap() {
        WindowView::Empty(_) => Vec::new(),
        WindowView::Tabs(tabs) => tabs
            .into_iter()
            .flat_map(|t| t.panes.into_iter().map(|p| p.id))
            .collect(),
    }
}

fn answer(state: &State, yes: bool) -> Event {
    let (id, dialog) = state.close_question().unwrap();
    let action = if yes {
        dialog.confirm()
    } else {
        dialog.cancel()
    };
    Event::CloseAnswered(id, action.id.clone())
}

proptest! {
    #[test]
    fn tm10_no_silent_kill(tape in prop::collection::vec((0..16u8, any::<usize>(), 0..4u8), 1..96)) {
        check_close_tape(tape);
    }
}

fn check_close_tape(tape: Vec<(u8, usize, u8)>) {
    let mut state = fixtures::three_splits().unwrap();
    let mut jobs = BTreeMap::new();
    let mut answers: Vec<Event> = Vec::new();
    // Independently record the offered scope from the public tab views.
    let mut offer: Option<(CloseId, Vec<PaneId>, Vec<Foreground>)> = None;
    for (op, n, job) in tape {
        let before = panes(&state);
        let mut remove = Vec::new();
        let mut requested = Vec::new();
        let focus = state.focused();
        let event = if before.is_empty() || op == 0 {
            Event::ChooseHost
        } else {
            let pane = before[n % before.len()];
            let WindowView::Tabs(tabs) = view(&state).unwrap() else {
                panic!()
            };
            let tab = tabs
                .iter()
                .find(|t| t.panes.iter().any(|p| p.id == pane))
                .unwrap();
            match op {
                1 => Event::Split {
                    pane,
                    axis: Axis::Vertical,
                    target: Target::Host,
                },
                2 => Event::FocusPane(pane),
                3 => {
                    remove.push(pane);
                    Event::SessionExited(pane)
                }
                4 => {
                    requested.push(pane);
                    Event::ClosePane(pane)
                }
                5 => {
                    requested.push(focus.unwrap());
                    Event::CloseFocused
                }
                6 => {
                    requested.extend(tab.panes.iter().map(|p| p.id));
                    Event::CloseTab(tab.id)
                }
                7 => {
                    requested = before.clone();
                    Event::CloseWindow
                }
                8 if !answers.is_empty() => answers[n % answers.len()].clone(),
                9..=11 if offer.is_some() => answer(&state, op != 9),
                12 => Event::CommandStarted(pane),
                13 => Event::CommandFinished(pane),
                _ => {
                    match job {
                        0 => {
                            jobs.remove(&pane);
                        }
                        1 => {
                            jobs.insert(pane, Foreground::Idle);
                        }
                        2 => {
                            jobs.insert(pane, Foreground::Busy);
                        }
                        _ => {
                            jobs.insert(pane, Foreground::Unknown);
                        }
                    }
                    Event::Output(pane)
                }
            }
        };
        let observed = |targets: &[PaneId]| {
            targets
                .iter()
                .map(|p| jobs.get(p).copied().unwrap_or(Foreground::Unknown))
                .collect::<Vec<_>>()
        };
        let asking =
            !requested.is_empty() && observed(&requested).iter().any(|j| *j != Foreground::Idle);
        if !requested.is_empty() {
            offer = None;
            if !asking {
                remove = requested.clone();
            }
        }
        if let Event::CloseAnswered(id, _) = &event
            && let Some((current, targets, evidence)) = &offer
            && id == current
        {
            if event == answer(&state, true) && observed(targets) == *evidence {
                remove = targets.clone();
            }
            offer = None;
        }
        let (next, command) = step_with_foregrounds(state, event, &jobs);
        let after = panes(&next);
        for pane in before {
            assert_eq!(after.contains(&pane), !remove.contains(&pane));
        }
        assert_eq!(command == Command::CloseWindow, after.is_empty());
        if asking {
            let yes = answer(&next, true);
            assert!(!answers.contains(&yes));
            answers.push(yes.clone());
            let (id, _) = next.close_question().unwrap();
            offer = Some((id, requested.clone(), observed(&requested)));
        } else if focus != next.focused()
            || offer
                .as_ref()
                .is_some_and(|(_, ids, _)| ids.iter().any(|id| !after.contains(id)))
        {
            offer = None;
        }
        assert_eq!(next.close_question().is_some(), offer.is_some());
        state = next;
    }
}

#[test]
fn mixed_background_tab_counts_only_its_busy_panes_and_cancel_is_one_shot() {
    let mut state = fixtures::three_splits().unwrap();
    let tab = state.active.unwrap();
    let ids = panes(&state);
    state.event(Event::NextTab);
    let focused = state.focused();
    let mut jobs = BTreeMap::from([
        (ids[0], Foreground::Idle),
        (ids[1], Foreground::Busy),
        (ids[2], Foreground::Busy),
    ]);
    let request = Event::CloseTab(tab);
    let (state, _) = step_with_foregrounds(state, request.clone(), &jobs);
    let (_, dialog) = state.close_question().unwrap();
    assert_eq!(dialog.title().as_str(), "Close this tab?");
    assert!(
        dialog
            .body()
            .as_str()
            .contains("2 running commands in rust and work")
    );
    assert_eq!(dialog.confirm().emphasis, Emphasis::Danger);
    assert_eq!(dialog.cancel().text.as_str(), "Cancel");
    let old = answer(&state, true);
    let cancel = answer(&state, false);
    let (state, _) = step_with_foregrounds(state, cancel, &jobs);
    assert!(state.close_question().is_none());
    let (state, _) = step_with_foregrounds(state, request.clone(), &jobs);
    let (state, _) = step_with_foregrounds(state, old, &jobs);
    assert_eq!(panes(&state), ids);
    let yes = answer(&state, true);
    jobs.insert(ids[0], Foreground::Unknown);
    let (state, _) = step_with_foregrounds(state, yes, &jobs);
    assert!(state.close_question().is_none());
    assert_eq!(panes(&state), ids);
    let (state, _) = step_with_foregrounds(state, request, &jobs);
    let body = state.close_question().unwrap().1.body().as_str();
    assert!(body.contains("may still be running in rust and work"));
    assert!(!body.contains('2'));
    let yes = answer(&state, true);
    let (state, _) = step_with_foregrounds(state, yes, &jobs);
    assert_eq!(panes(&state), ids[3..]);
    assert_eq!(state.focused(), focused);
}

#[test]
fn window_includes_hidden_tabs_and_rechecks_waiting_panes_and_replacements() {
    let mut state = fixtures::new_tab_menu().unwrap();
    let stopped = state
        .menu()
        .iter()
        .find(|g| g.info.state == GroveState::Stopped)
        .unwrap()
        .info
        .clone();
    let Command::WatchGrove(id, _) = state.event(Event::DefaultRead(Ok(Some(stopped)))) else {
        panic!()
    };
    state.event(Event::ChooseHost);
    for event in [
        Event::GroveStatus(id, Some(GroveState::Running)),
        Event::SpawnFailed(id),
    ] {
        state.event(Event::CloseWindow);
        let body = state.close_question().unwrap().1.body().as_str();
        for name in ["work", "rust", "Alder (system)"] {
            assert!(body.contains(name));
        }
        let stale = answer(&state, true);
        assert!(matches!(state.event(event), Command::Start(..)));
        assert!(state.close_question().is_none());
        assert_eq!(step(state.clone(), stale), (state.clone(), Command::None));
    }
    state.event(Event::CloseWindow);
    let yes = answer(&state, true);
    assert_eq!(state.event(yes), Command::CloseWindow);
    assert!(panes(&state).is_empty());
}

#[test]
fn missing_evidence_is_not_idle_even_after_a_prompt() {
    let mut state = fixtures::host_only().unwrap();
    let id = state.focused().unwrap();
    state.event(Event::Mark(id, blocks::Mark::Prompt));
    assert_eq!(state.event(Event::CloseFocused), Command::None);
    let stale = answer(&state, true);
    state.event(Event::SessionExited(id));
    state.event(Event::ChooseHost);
    assert!(state.close_question().is_none());
    assert_eq!(step(state.clone(), stale), (state.clone(), Command::None));
    let jobs = BTreeMap::from([(state.focused().unwrap(), Foreground::Idle)]);
    assert_eq!(
        step_with_foregrounds(state, Event::CloseFocused, &jobs).1,
        Command::CloseWindow
    );
}

#[test]
fn a_different_foreground_group_invalidates_a_busy_answer() {
    let state = fixtures::host_only().unwrap();
    let pane = state.focused().unwrap();
    let jobs = |id| {
        [(
            pane,
            Foreground::Group(std::num::NonZeroI32::new(id).unwrap()),
        )]
        .into()
    };
    let (state, _) = step_with_foregrounds(state, Event::CloseFocused, &jobs(123));
    let body = state.close_question().unwrap().1.body().as_str();
    assert!(body.contains("foreground work in Alder (system)"));
    assert!(!body.contains("123"));
    let yes = answer(&state, true);
    let (still_open, cmd) = step_with_foregrounds(state.clone(), yes.clone(), &jobs(456));
    assert_eq!(cmd, Command::None);
    assert_eq!(still_open.focused(), Some(pane));
    assert!(still_open.close_question().is_none());
    assert_eq!(
        step_with_foregrounds(state, yes, &jobs(123)).1,
        Command::CloseWindow
    );
}

#[test]
fn moving_focus_and_back_does_not_revive_a_pane_question() {
    let mut state = fixtures::three_splits().unwrap();
    let pane = state.focused().unwrap();
    state.event(Event::CloseFocused);
    let stale = answer(&state, true);
    state.event(Event::NextTab);
    state.event(Event::FocusPane(pane));
    assert!(state.close_question().is_none());
    assert_eq!(step(state.clone(), stale), (state, Command::None));
}
