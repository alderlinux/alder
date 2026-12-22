use proptest::prelude::*;

use super::*;

fn network(name: &str, security: Security, saved: Option<&str>) -> Network {
    Network {
        ssid: Ssid(name.into()),
        signal: Signal::Good,
        security,
        link: Link::Off,
        saved: saved.map(|s| ProfileId(s.into())),
    }
}

const LOCKED: Security = Security::Password { sae: false };

fn heard() -> NetworkHeard {
    NetworkHeard {
        wired: Some(Wired::Unplugged),
        radio: Radio::On(vec![
            network("cafe", Security::Open, None),
            network("guest", LOCKED, None),
            network("home", LOCKED, Some("/1")),
        ]),
        saved: vec![Saved {
            id: ProfileId("/1".into()),
            ssid: Ssid("home".into()),
            autoconnect: true,
            address: None,
        }],
        vpns: vec![Vpn {
            id: ProfileId("/2".into()),
            name: "Work".into(),
            kind: "WireGuard".into(),
            link: Link::Off,
        }],
        modem: None,
    }
}

fn open() -> NetworkState {
    let mut state = NetworkState::default();
    step(&mut state, NetworkEvent::Heard(heard()));
    state
}

fn submit_event(password: &str) -> NetworkEvent {
    NetworkEvent::Submit {
        name: String::new(),
        password: Password(password.into()),
    }
}

#[test]
fn st3_network_the_page_shows_what_the_service_says() {
    let view = view(&open()).unwrap();
    assert_eq!(
        view.list.wired.unwrap().detail.as_str(),
        "No cable plugged in"
    );
    let WifiPart::On(rows) = view.list.wifi else {
        panic!("on");
    };
    let details: Vec<&str> = rows.iter().map(|r| r.detail.as_str()).collect();
    assert_eq!(
        details,
        [
            "Saved · Good signal",
            "Good signal · Open, not encrypted",
            "Good signal"
        ]
    );
    assert!(rows[0].locked && !rows[1].locked && rows[2].locked);
    assert_eq!(view.list.vpns[0].detail.as_str(), "WireGuard · Off");
    assert!(view.list.modem.is_none());
}

#[test]
fn st3_network_a_switch_moves_only_when_the_service_says_so() {
    let fake = FakeNetwork::new(heard());
    let mut state = open();
    let command = step(&mut state, NetworkEvent::SetWifi(false)).unwrap();
    assert!(matches!(view(&state).unwrap().list.wifi, WifiPart::On(_)));
    fake.apply(&command);
    step(&mut state, NetworkEvent::Heard(fake.read()));
    assert!(matches!(view(&state).unwrap().list.wifi, WifiPart::Off(_)));
}

#[test]
fn a_wrong_password_keeps_the_sheet_and_nothing_is_remembered() {
    let mut state = open();
    let guest = Ssid("guest".into());
    assert_eq!(step(&mut state, NetworkEvent::Choose(guest.clone())), None);
    let command = step(&mut state, submit_event("not the one"));
    assert!(matches!(command, Some(NetworkCommand::Join { .. })));
    let made = ProfileId("/9".into());
    let command = step(
        &mut state,
        NetworkEvent::Joined {
            ssid: guest,
            outcome: JoinOutcome::Rejected,
            made: Some(made.clone()),
        },
    );
    assert_eq!(command, Some(NetworkCommand::Forget(made)));
    let sheet = view(&state).unwrap().sheet.unwrap();
    assert_eq!(sheet.title.as_str(), "Join “guest”");
    assert_eq!(
        sheet.problem.unwrap().0.as_str(),
        "That password was not accepted."
    );
    assert!(!sheet.joining);
}

#[test]
fn a_right_password_closes_the_sheet() {
    let mut state = open();
    let guest = Ssid("guest".into());
    step(&mut state, NetworkEvent::Choose(guest.clone()));
    step(&mut state, submit_event("long enough"));
    let command = step(
        &mut state,
        NetworkEvent::Joined {
            ssid: guest,
            outcome: JoinOutcome::Joined,
            made: Some(ProfileId("/9".into())),
        },
    );
    assert_eq!(command, None);
    assert!(view(&state).unwrap().sheet.is_none());
}

#[test]
fn a_short_password_is_not_sent() {
    let mut state = open();
    step(&mut state, NetworkEvent::Choose(Ssid("guest".into())));
    assert_eq!(step(&mut state, submit_event("short")), None);
    assert!(view(&state).unwrap().sheet.unwrap().problem.is_some());
}

#[test]
fn a_saved_network_connects_and_an_open_one_is_joined_at_once() {
    let mut state = open();
    assert_eq!(
        step(&mut state, NetworkEvent::Choose(Ssid("home".into()))),
        Some(NetworkCommand::Connect(ProfileId("/1".into())))
    );
    assert!(matches!(
        step(&mut state, NetworkEvent::Choose(Ssid("cafe".into()))),
        Some(NetworkCommand::Join { password: None, .. })
    ));
}

#[test]
fn forgetting_asks_the_service_and_leaves_its_page() {
    let fake = FakeNetwork::new(heard());
    let mut state = open();
    let home = ProfileId("/1".into());
    step(&mut state, NetworkEvent::Open(home.clone()));
    assert!(view(&state).unwrap().detail.is_some());
    let command = step(&mut state, NetworkEvent::Forget(home)).unwrap();
    fake.apply(&command);
    step(&mut state, NetworkEvent::Heard(fake.read()));
    assert!(view(&state).unwrap().detail.is_none());
    assert!(fake.read().saved.is_empty());
}

#[test]
fn a_vpn_that_would_not_connect_says_why_with_the_switch_off() {
    let mut state = open();
    let work = ProfileId("/2".into());
    step(&mut state, NetworkEvent::SetVpn(work.clone(), true));
    step(
        &mut state,
        NetworkEvent::VpnEnded(work, Some("the login was refused.".into())),
    );
    let row = view(&state).unwrap().list.vpns.remove(0);
    assert!(row.failed && !row.on);
    assert_eq!(
        row.detail.as_str(),
        "Could not connect: the login was refused."
    );
}

#[test]
fn a_password_does_not_print() {
    let event = submit_event("hunter2 hunter2");
    assert!(!format!("{event:?}").contains("hunter2"));
}

fn any_event() -> impl Strategy<Value = NetworkEvent> {
    let name = prop_oneof![Just("cafe"), Just("guest"), Just("home"), Just("gone")];
    let id = prop_oneof![Just("/1"), Just("/2"), Just("/9")].prop_map(|s| ProfileId(s.into()));
    prop_oneof![
        Just(NetworkEvent::Heard(heard())),
        Just(NetworkEvent::Heard(NetworkHeard::default())),
        name.clone()
            .prop_map(|n| NetworkEvent::Choose(Ssid(n.into()))),
        id.clone().prop_map(NetworkEvent::Open),
        id.clone().prop_map(NetworkEvent::Forget),
        Just(NetworkEvent::Back),
        Just(NetworkEvent::Hidden),
        Just(NetworkEvent::Dismiss),
        "[a-z]{0,10}".prop_map(|p| submit_event(&p)),
        (name, any::<bool>(), proptest::option::of(id)).prop_map(|(n, ok, made)| {
            NetworkEvent::Joined {
                ssid: Ssid(n.into()),
                outcome: if ok {
                    JoinOutcome::Joined
                } else {
                    JoinOutcome::Rejected
                },
                made,
            }
        }),
    ]
}

/// What must hold after any step: a join that failed leaves the profile it made deleted, and
/// no password is ever held.
fn forgets_what_failed(
    stepper: impl Fn(&mut NetworkState, NetworkEvent) -> Option<NetworkCommand>,
    events: Vec<NetworkEvent>,
) -> bool {
    let mut state = NetworkState::default();
    events.into_iter().all(|event| {
        let failed = match &event {
            NetworkEvent::Joined {
                outcome: JoinOutcome::Rejected | JoinOutcome::Failed(_),
                made,
                ..
            } => made.clone(),
            _ => None,
        };
        let command = stepper(&mut state, event);
        view(&state).is_ok() && failed.is_none_or(|id| command == Some(NetworkCommand::Forget(id)))
    })
}

proptest! {
    #[test]
    fn a_failed_join_is_never_remembered(events in proptest::collection::vec(any_event(), 0..40)) {
        prop_assert!(forgets_what_failed(step, events));
    }
}

#[test]
fn the_forgetting_check_catches_a_page_that_keeps_the_profile() {
    let keeps = |state: &mut NetworkState, event: NetworkEvent| match event {
        NetworkEvent::Joined { .. } => None,
        other => step(state, other),
    };
    let events = vec![NetworkEvent::Joined {
        ssid: Ssid("guest".into()),
        outcome: JoinOutcome::Rejected,
        made: Some(ProfileId("/9".into())),
    }];
    assert!(!forgets_what_failed(keeps, events));
}
