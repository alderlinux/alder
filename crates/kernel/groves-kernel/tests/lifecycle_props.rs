//! P1..P8 as property tests over the lifecycle machine. Tested, not proved.

use groves_kernel::{
    offered, step, Cause, Command, DeletePermit, Event, Operation, Origin, ResetPermit, State,
};
use proptest::prelude::*;

fn origin() -> impl Strategy<Value = Origin> {
    prop_oneof![Just(Origin::Stopped), Just(Origin::Running)]
}

fn operation() -> impl Strategy<Value = Operation> {
    prop_oneof![
        Just(Operation::Creating),
        Just(Operation::Starting),
        origin().prop_map(Operation::Updating),
        Just(Operation::Deleting),
    ]
}

fn state() -> impl Strategy<Value = State> {
    prop_oneof![
        Just(State::Creating),
        Just(State::Stopped),
        Just(State::Running),
        origin().prop_map(State::Updating),
        operation().prop_map(|op| State::Error(op, Cause("x".into()))),
        Just(State::ImageMissing),
        Just(State::Deleting),
    ]
}

fn event() -> impl Strategy<Value = Event> {
    prop_oneof![
        Just(Event::Create),
        Just(Event::Created),
        Just(Event::CancelRequested),
        Just(Event::Cancelled),
        Just(Event::Failed(Cause("boom".into()))),
        Just(Event::Start),
        Just(Event::Stop),
        Just(Event::ObservedRunning),
        Just(Event::ObservedStopped),
        Just(Event::Update),
        Just(Event::Finished),
        Just(Event::TryAgain),
        any::<bool>().prop_map(|b| Event::Dismiss {
            observed_running: b
        }),
        Just(Event::Reset(ResetPermit::confirmed_by_dialog())),
        Just(Event::ObservedMissing),
        Just(Event::Recreate),
        any::<bool>().prop_map(|b| Event::Delete(DeletePermit::confirmed_by_dialog(b))),
        Just(Event::Deleted),
    ]
}

proptest! {
    // P1: the machine is total; any event sequence is handled without panic,
    // and a rejected event leaves the state as it was.
    #[test]
    fn p1_total(events in prop::collection::vec(event(), 0..60)) {
        let mut current: Option<State> = None;
        for e in events {
            if let Ok(t) = step(current.as_ref(), e) {
                current = t.state;
            }
        }
    }

    // P2: the card offers exactly what the machine accepts.
    #[test]
    fn p2_offered_equals_accepted(s in state()) {
        let a = offered(&s);
        prop_assert_eq!(a.start, step(Some(&s), Event::Start).is_ok());
        prop_assert_eq!(a.stop, step(Some(&s), Event::Stop).is_ok());
        prop_assert_eq!(a.update, step(Some(&s), Event::Update).is_ok());
        prop_assert_eq!(a.delete, step(Some(&s), Event::Delete(DeletePermit::confirmed_by_dialog(false))).is_ok());
        prop_assert_eq!(a.reset, step(Some(&s), Event::Reset(ResetPermit::confirmed_by_dialog())).is_ok());
        if matches!(s, State::Creating | State::Updating(_) | State::Deleting) {
            prop_assert!(!a.reset && !a.delete);
        }
    }

    // P3: Updating returns to where it came from.
    #[test]
    fn p3_update_returns_to_origin(o in origin()) {
        let from = match o { Origin::Stopped => State::Stopped, Origin::Running => State::Running };
        let t = step(Some(&from), Event::Update).unwrap();
        let u = t.state.unwrap();
        prop_assert_eq!(&u, &State::Updating(o));
        let t = step(Some(&u), Event::Finished).unwrap();
        prop_assert_eq!(t.state, Some(from));
    }

    // P4: only Cancelled (from Creating) and Deleted (from Deleting) make a grove absent.
    #[test]
    fn p4_absence_only_by_cancel_or_delete(s in state(), e in event()) {
        if let Ok(t) = step(Some(&s), e.clone()) {
            if t.state.is_none() {
                prop_assert!(
                    matches!((&s, &e), (State::Creating, Event::Cancelled) | (State::Deleting, Event::Deleted))
                );
            }
        }
    }

    // P5: Deleting is reached only through a confirmed Delete (or retry of a failed delete).
    #[test]
    fn p5_deleting_needs_permit(s in state(), e in event()) {
        if let Ok(t) = step(Some(&s), e.clone()) {
            if t.state == Some(State::Deleting) && s != State::Deleting {
                let by_delete = matches!(e, Event::Delete(_));
                let by_retry = matches!((&s, &e), (State::Error(Operation::Deleting, _), Event::TryAgain));
                prop_assert!(by_delete || by_retry);
            }
        }
    }

    // P6: Open actions are never offered while Creating, Deleting or Image missing,
    // nor after a failed creation.
    #[test]
    fn p6_open_actions(s in state()) {
        let a = offered(&s);
        let blocked = matches!(s, State::Creating | State::Deleting | State::ImageMissing
            | State::Error(Operation::Creating, _));
        prop_assert_eq!(a.open_terminal, !blocked);
        prop_assert_eq!(a.open_code, !blocked);
    }

    // P7: observing the same fact twice equals observing it once.
    #[test]
    fn p7_observation_idempotent(s in state()) {
        for ev in [Event::ObservedMissing, Event::ObservedRunning, Event::ObservedStopped] {
            if let Ok(t1) = step(Some(&s), ev.clone()) {
                if let Some(s1) = t1.state {
                    if let Ok(t2) = step(Some(&s1), ev.clone()) {
                        prop_assert_eq!(t2.state, Some(s1));
                    }
                }
            }
        }
    }

    // P8: a transition into Error always carries a cause, and Error's try-again
    // re-enters the operation that failed.
    #[test]
    fn p8_try_again_reenters(op in operation()) {
        let s = State::Error(op, Cause("c".into()));
        let t = step(Some(&s), Event::TryAgain).unwrap();
        let want = match op {
            Operation::Creating => State::Creating,
            Operation::Starting => State::Running,
            Operation::Updating(o) => State::Updating(o),
            Operation::Deleting => State::Deleting,
        };
        prop_assert_eq!(t.state, Some(want));
    }
}

#[test]
fn create_flow() {
    let t = step(None, Event::Create).unwrap();
    assert_eq!(t.command, Command::CreateContainer);
    let t = step(t.state.as_ref(), Event::Created).unwrap();
    assert_eq!(t.state, Some(State::Running));
}

#[test]
fn absent_rejects_everything_but_create() {
    assert!(step(None, Event::Start).is_err());
    assert!(step(None, Event::Deleted).is_err());
}

#[test]
fn names_parse() {
    use groves_kernel::{GroveName, ImageDigest, ImageRef};
    assert!(GroveName::parse("rust-2").is_ok());
    assert!(GroveName::parse("Rust").is_err());
    assert!(GroveName::parse("-x").is_err());
    assert!(GroveName::parse("").is_err());
    assert!(ImageRef::parse("--privileged").is_err());
    assert_eq!(
        ImageRef::parse("quay.io/toolbx/ubuntu-toolbox:26.04")
            .unwrap()
            .short(),
        "ubuntu-toolbox:26.04"
    );
    assert!(ImageDigest::parse(&format!("sha256:{}", "a".repeat(64))).is_ok());
    assert!(ImageDigest::parse("sha256:zz").is_err());
}
