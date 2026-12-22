use super::*;
use crate::{Activity, Axis, Command, Event, Target};
use proptest::prelude::*;

fn tab(state: &mut State) -> PaneId {
    let Command::Start(id, _) = state.event(Event::NewTab(Target::Host)) else {
        panic!()
    };
    id
}

fn end(ms: u64) -> Mark {
    Mark::End {
        at: Duration::from_millis(ms),
        status: Some(Status(0)),
        prompt: true,
    }
}

proptest! {
    #[test]
    fn tm5_blocks_are_what_was_marked(tape in prop::collection::vec((0..7u8, 0..60_000u64, any::<Option<u8>>()), 0..96)) {
        let mut state = State::default();
        let id = tab(&mut state);
        let mut prior = vec![];
        for (op, ms, code) in tape {
            let at = Duration::from_millis(ms);
            let mark = match op {
                0 => Mark::Prompt,
                1 | 2 => Mark::Start(at),
                3 | 4 => Mark::End { at, status: code.map(Status), prompt: op == 4 },
                5 => Mark::Coalesced(Status(code.unwrap_or(0))),
                _ => Mark::Lost,
            };
            let prompted = |m: Option<&Mark>| matches!(m, Some(Mark::Prompt | Mark::Coalesced(_) | Mark::End { prompt: true, .. }));
            let expected = match (mark, prior.last()) {
                (Mark::End { at, status, .. }, Some(Mark::Start(start))) if prompted(prior.iter().rev().nth(1)) =>
                    Some((status, at.checked_sub(*start))),
                (Mark::Coalesced(status), prev) if prompted(prev) => Some((Some(status), None)),
                _ => None,
            };
            let block = state.mark(id,mark,NOTIFY_AFTER);
            prop_assert_eq!(block.map(|b| (b.status,b.elapsed)),expected);
            prior.push(mark);
        }
    }

    #[test]
    fn tm6_one_notification(tape in prop::collection::vec((0..7u8, 0..20_001u64), 1..96), threshold in 1..15_000u64) {
        let mut state = State::default();
        let id = tab(&mut state);
        let other = tab(&mut state);
        let mut now = 0;
        let mut start = None;
        let mut ready = false;
        let mut hidden = true;
        for (op, delta) in tape {
            now += delta;
            let mut expected = false;
            let mark = match op {
                0 | 1 => { hidden = op == 0; state.event(Event::FocusPane(if hidden { other } else { id })); continue; }
                2 => { ready = true; start = None; Mark::Prompt }
                3 => { start = ready.then_some(now); ready = false; Mark::Start(Duration::from_millis(now)) }
                4 | 5 => {
                    expected = start.take().is_some_and(|t| hidden && now - t >= threshold);
                    ready = true;
                    end(now)
                }
                _ => { start = None; ready = false; Mark::Lost }
            };
            let block = state.mark(id,mark,Duration::from_millis(threshold));
            prop_assert_eq!(block.and_then(|b| b.notification).is_some(),expected);
        }
    }
}

#[test]
fn sibling_is_visible_and_only_a_hidden_end_at_threshold_notifies() {
    let mut state = State::default();
    let id = tab(&mut state);
    state.event(Event::Split {
        pane: id,
        axis: Axis::Horizontal,
        target: Target::Host,
    });
    state.mark(id, Mark::Prompt, NOTIFY_AFTER);
    state.mark(id, Mark::Start(Duration::ZERO), NOTIFY_AFTER);
    assert_eq!(
        state
            .mark(id, end(10_000), NOTIFY_AFTER)
            .unwrap()
            .notification,
        None
    );
    let owner = state.owner(id).unwrap();
    tab(&mut state);
    for ms in [1000, 1001, 9999, 10_000] {
        state.mark(id, Mark::Start(Duration::ZERO), NOTIFY_AFTER);
        let block = state.mark(id, end(ms), NOTIFY_AFTER).unwrap();
        assert_eq!(block.time_label().is_some(), ms > 1000);
        assert_eq!(block.notification.is_some(), ms >= 10_000);
        assert_eq!(state.tabs[&owner].activity(), Activity::Finished);
        assert!(state.mark(id, end(ms), NOTIFY_AFTER).is_none());
    }
    // Long hidden commands without a known status, or without a usable
    // timestamp pair, cannot generate a desktop message.
    for (start, finish) in [
        (
            Duration::ZERO,
            Mark::End {
                at: NOTIFY_AFTER,
                status: None,
                prompt: true,
            },
        ),
        (NOTIFY_AFTER, end(1)),
    ] {
        state.mark(id, Mark::Start(start), NOTIFY_AFTER);
        let block = state.mark(id, finish, NOTIFY_AFTER).unwrap();
        assert!(block.notification.is_none());
    }
    let block = state
        .mark(id, Mark::Coalesced(Status(1)), NOTIFY_AFTER)
        .unwrap();
    assert!(block.notification.is_none() && block.elapsed.is_none());
    crate::tests::confirmed(&mut state, Event::ClosePane(id));
    assert!(state.mark(id, Mark::Prompt, NOTIFY_AFTER).is_none());
}
