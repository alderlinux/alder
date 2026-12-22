//! One managed row and one owner at a time. The facts supplied by the edge
//! (authority, identity, quiescence and a fresh inspection) are inputs here.

use super::*;
use proptest::prelude::*;

const OWNER: OwnerEpoch = OwnerEpoch(1);
const OTHER: OwnerEpoch = OwnerEpoch(2);

fn target() -> Target {
    Target {
        name: GroveName::parse("work").unwrap(),
        grove: GroveId::parse("ab").unwrap(),
        container: ContainerId([1; 32]),
    }
}

fn replacement() -> Target {
    Target {
        container: ContainerId([2; 32]),
        ..target()
    }
}

fn reconciled(observed: kernel::State) -> Event {
    Event::Reconciled(OWNER, Serial(0), target(), observed)
}

fn initial(observed: kernel::State) -> State {
    let (state, _) = step(State::new(OWNER), Event::Acquired(OWNER));
    step(state, reconciled(observed)).0
}

fn request(intent: Intent) -> Event {
    Event::Request(OWNER, target(), intent)
}

fn effect(action: Action) -> Effect {
    Effect {
        job: Job {
            owner: OWNER,
            serial: Serial(1),
        },
        target: target(),
        action,
    }
}

#[test]
fn needs_authority_then_reconciliation_and_no_conflicting_work() {
    let cold = State::new(OWNER);
    let (waiting, _) = step(cold.clone(), Event::Acquired(OWNER));
    for state in [
        cold.clone(),
        step(cold.clone(), reconciled(kernel::State::Stopped)).0,
        step(cold, Event::Acquired(OTHER)).0,
        waiting.clone(),
        step(
            waiting,
            Event::Reconciled(OTHER, Serial(0), target(), kernel::State::Running),
        )
        .0,
        initial(kernel::State::Updating(kernel::Origin::Stopped)),
        initial(kernel::State::ImageMissing),
    ] {
        for intent in [Intent::Start, Intent::Entry] {
            let (next, cmd) = step(state.clone(), request(intent));
            assert!(matches!(cmd, Command::Refused(_)));
            assert_eq!(next, state);
        }
    }
}

#[test]
fn failed_job_needs_new_reconciliation_and_a_new_serial() {
    let first = effect(Action::Start);
    let (pending, _) = step(initial(kernel::State::Stopped), request(Intent::Entry));
    let (failed, cmd) = step(pending, Event::Reply(first.clone(), Report::Failed));
    assert_eq!(cmd, Command::Finished(first.clone(), Outcome::Failed));
    let (still_failed, _) = step(failed.clone(), reconciled(kernel::State::Stopped));
    assert_eq!(still_failed, failed);
    assert!(matches!(
        step(failed.clone(), request(Intent::Start)).1,
        Command::Refused(_)
    ));
    let (idle, _) = step(
        failed,
        Event::Reconciled(OWNER, Serial(1), replacement(), kernel::State::Stopped),
    );
    assert_eq!(
        step(idle.clone(), request(Intent::Start)).1,
        Command::Refused(Refusal::Mismatch)
    );
    let (pending, cmd) = step(idle, Event::Request(OWNER, replacement(), Intent::Start));
    let mut second = first.clone();
    second.job.serial = Serial(2);
    second.target = replacement();
    assert_eq!(cmd, Command::Dispatch(second));
    assert_eq!(
        step(pending.clone(), Event::Reply(first, Report::Started)),
        (pending, Command::None)
    );
}

#[test]
fn success_does_not_cache_readiness_or_reuse_a_job() {
    let (pending, _) = step(initial(kernel::State::Running), request(Intent::Start));
    let inspect = effect(Action::Inspect);
    let reply = Event::Reply(inspect.clone(), Report::Ready(target()));
    let (done, cmd) = step(pending, reply.clone());
    assert_eq!(cmd, Command::Finished(inspect.clone(), Outcome::Ready));
    let (pending, cmd) = step(done, request(Intent::Entry));
    let mut next = inspect;
    next.job.serial = Serial(2);
    assert_eq!(cmd, Command::Dispatch(next));
    assert_eq!(step(pending.clone(), reply), (pending, Command::None));
}

#[test]
fn exhausted_serials_do_not_wrap() {
    let mut idle = initial(kernel::State::Stopped);
    idle.last = Serial(u64::MAX);
    assert_eq!(
        step(idle.clone(), request(Intent::Start)),
        (idle, Command::Refused(Refusal::Exhausted))
    );
}

// Every event here must leave the in-flight operation unchanged, including
// a plausible result with just one wrong field in the correlation key.
fn interruptions(action: Action) -> impl Strategy<Value = (Event, Command)> {
    let pending = effect(action);
    let (success, wrong_step, wrong_report) = match action {
        Action::Start => (Report::Started, Action::Inspect, Report::Ready(target())),
        Action::Inspect => (Report::Ready(target()), Action::Start, Report::Started),
    };
    let mut events = vec![
        (request(Intent::Start), Command::Joined(pending.job)),
        (request(Intent::Entry), Command::Joined(pending.job)),
        (
            request(Intent::OtherMutation),
            Command::Refused(Refusal::Conflict),
        ),
        (
            Event::Request(OTHER, target(), Intent::Start),
            Command::Refused(Refusal::Unavailable),
        ),
        (Event::Lost(OTHER), Command::None),
        (reconciled(kernel::State::Running), Command::None),
        (Event::Reply(pending.clone(), wrong_report), Command::None),
        (
            Event::Reply(effect(wrong_step), Report::Failed),
            Command::None,
        ),
    ];
    let mut old_owner = pending.clone();
    old_owner.job.owner = OTHER;
    let mut old_job = pending.clone();
    old_job.job.serial = Serial(2);
    for stale in [old_owner, old_job] {
        events.push((Event::Reply(stale, success.clone()), Command::None));
    }
    for other in [
        replacement(),
        Target {
            grove: GroveId::parse("cd").unwrap(),
            ..target()
        },
        Target {
            name: GroveName::parse("other").unwrap(),
            ..target()
        },
    ] {
        events.push((
            Event::Request(OWNER, other.clone(), Intent::Entry),
            Command::Refused(Refusal::Mismatch),
        ));
        let stale = Effect {
            target: other,
            ..pending.clone()
        };
        events.push((Event::Reply(stale, success.clone()), Command::None));
    }
    prop::sample::select(events)
}

type Reducer = fn(State, Event) -> (State, Command);

// Check the externally observable tape, not the reducer's phase. In particular
// there is exactly one dispatch per required step and just one shared result.
fn race(
    run: Reducer,
    running: bool,
    entry_first: bool,
    starting: &[(Event, Command)],
    inspecting: &[(Event, Command)],
) -> bool {
    let (row, first) = if running {
        (kernel::State::Running, effect(Action::Inspect))
    } else {
        (kernel::State::Stopped, effect(Action::Start))
    };
    let (a, b) = if entry_first {
        (Intent::Entry, Intent::Start)
    } else {
        (Intent::Start, Intent::Entry)
    };
    let mut tape = vec![
        (request(a), Command::Dispatch(first.clone())),
        (request(b), Command::Joined(first.job)),
    ];
    let inspect = effect(Action::Inspect);
    if !running {
        tape.extend_from_slice(starting);
        let started = Event::Reply(first, Report::Started);
        tape.push((started.clone(), Command::Dispatch(inspect.clone())));
        tape.push((started, Command::None));
    }
    tape.extend_from_slice(inspecting);
    let ready = Event::Reply(inspect.clone(), Report::Ready(target()));
    tape.push((ready.clone(), Command::Finished(inspect, Outcome::Ready)));
    tape.push((ready, Command::None));
    let mut state = initial(row);
    for (event, expected) in tape {
        let (next, actual) = run(state, event);
        if actual != expected {
            return false;
        }
        state = next;
    }
    true
}

proptest! {
    #[test]
    fn start_and_entry_join_until_the_expected_inspection(
        running in any::<bool>(), entry_first in any::<bool>(),
        starting in prop::collection::vec(interruptions(Action::Start), 0..24),
        inspecting in prop::collection::vec(interruptions(Action::Inspect), 0..24),
    ) {
        prop_assert!(race(step, running, entry_first, &starting, &inspecting));
    }

    #[test]
    fn loss_or_uncertainty_blocks_all_continuations_and_retries(
        inspecting in any::<bool>(), lost in any::<bool>(),
        tail in prop::collection::vec(interruptions(Action::Inspect), 0..24),
    ) {
        let events = tail.into_iter().map(|(event, _)| event);
        prop_assert!(stays_blocked(step, inspecting, lost, events));
    }
}

fn stays_blocked(
    run: Reducer,
    inspecting: bool,
    lost: bool,
    tail: impl Iterator<Item = Event>,
) -> bool {
    let (mut state, _) = run(initial(kernel::State::Stopped), request(Intent::Start));
    let start = effect(Action::Start);
    let started = Event::Reply(start.clone(), Report::Started);
    let pending = if inspecting {
        state = run(state, started.clone()).0;
        effect(Action::Inspect)
    } else {
        start
    };
    let end = if lost {
        Event::Lost(OWNER)
    } else {
        Event::Reply(pending.clone(), Report::Unknown)
    };
    let (blocked, result) = run(state, end);
    if result != Command::Finished(pending, Outcome::Unknown) {
        return false;
    }
    let late = [
        started,
        Event::Reply(effect(Action::Inspect), Report::Ready(target())),
        Event::Acquired(OWNER),
        Event::Reconciled(OWNER, Serial(1), target(), kernel::State::Stopped),
        request(Intent::Start),
        request(Intent::Entry),
    ];
    late.into_iter().chain(tail).all(|event| {
        let expected = if matches!(event, Event::Request(..)) {
            Command::Refused(Refusal::Unavailable)
        } else {
            Command::None
        };
        run(blocked.clone(), event) == (blocked.clone(), expected)
    })
}

#[test]
fn catches_reopening_admission_after_an_unknown_outcome() {
    let passes = |run| stays_blocked(run, false, false, std::iter::empty());
    assert!(passes(step));
    assert!(!passes(|state, event| {
        let (mut next, cmd) = step(state, event);
        if next.phase == Phase::Uncertain {
            next.phase = Phase::Reconciling;
        }
        (next, cmd)
    }));
}

#[test]
fn inspection_failure_or_replacement_is_not_success() {
    let (pending, _) = step(initial(kernel::State::Stopped), request(Intent::Start));
    let (inspecting, _) = step(
        pending,
        Event::Reply(effect(Action::Start), Report::Started),
    );
    let inspect = effect(Action::Inspect);
    for (report, outcome) in [
        (Report::Failed, Outcome::Failed),
        (Report::Ready(replacement()), Outcome::Replaced),
    ] {
        let (done, result) = step(inspecting.clone(), Event::Reply(inspect.clone(), report));
        assert_eq!(result, Command::Finished(inspect.clone(), outcome));
        assert!(matches!(
            step(done, request(Intent::Entry)).1,
            Command::Refused(_)
        ));
    }
}

#[test]
fn race_catches_independent_entry_optimistic_completion_and_name_only_feedback() {
    let stale = Effect {
        target: replacement(),
        ..effect(Action::Start)
    };
    let noise = [(Event::Reply(stale, Report::Started), Command::None)];
    let passes = |run| race(run, false, false, &noise, &[]);
    assert!(passes(step));
    assert!(!passes(|state, event| {
        if event == request(Intent::Entry) {
            return (state, Command::Dispatch(effect(Action::Start)));
        }
        step(state, event)
    }));
    assert!(!passes(|state, event| {
        if event == Event::Reply(effect(Action::Start), Report::Started) {
            return (
                state,
                Command::Finished(effect(Action::Start), Outcome::Ready),
            );
        }
        step(state, event)
    }));
    assert!(!passes(|state, mut event| {
        if let Event::Reply(key, _) = &mut event {
            if key.target.name == target().name {
                key.target = target();
            }
        }
        step(state, event)
    }));
}
