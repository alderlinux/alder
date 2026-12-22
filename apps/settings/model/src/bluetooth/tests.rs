use proptest::prelude::*;

use super::*;

fn id(n: u8) -> DeviceId {
    DeviceId(format!("/org/bluez/hci0/dev_{n}"))
}

fn device(n: u8, paired: bool) -> Device {
    Device {
        id: id(n),
        name: format!("Device {n}"),
        kind: Kind::Headphones,
        paired,
        connected: false,
        battery: None,
        audio: None,
        takes_files: true,
    }
}

fn heard() -> BluetoothHeard {
    BluetoothHeard {
        adapter: Adapter::On {
            name: "Laptop".to_owned(),
        },
        devices: vec![device(0, true), device(1, false), device(2, false)],
    }
}

fn started() -> BluetoothState {
    let mut state = BluetoothState::default();
    step(&mut state, BluetoothEvent::Heard(heard()));
    state
}

fn any_event() -> impl Strategy<Value = BluetoothEvent> {
    let n = 0..3_u8;
    prop_oneof![
        Just(BluetoothEvent::Heard(heard())),
        n.clone().prop_map(|n| BluetoothEvent::Pair(id(n))),
        n.clone()
            .prop_map(|n| BluetoothEvent::Asks(id(n), Ask::Confirm("123456".to_owned()))),
        Just(BluetoothEvent::Confirm),
        Just(BluetoothEvent::Dismiss),
        n.prop_map(|n| BluetoothEvent::PairEnded(id(n), None)),
    ]
}

/// A number is confirmed only when a person pressed Pair, for the device they chose to pair.
fn confirms_only_what_was_chosen(
    events: &[BluetoothEvent],
    step: impl Fn(&mut BluetoothState, BluetoothEvent) -> Option<BluetoothCommand>,
) -> bool {
    let mut state = started();
    let mut chosen = None;
    events.iter().all(|event| {
        let command = step(&mut state, event.clone());
        match command {
            Some(BluetoothCommand::Pair(device)) => chosen = Some(device),
            Some(BluetoothCommand::Confirm(device)) => {
                return *event == BluetoothEvent::Confirm && chosen.as_ref() == Some(&device);
            }
            _ => {}
        }
        true
    })
}

proptest! {
    #[test]
    fn bt1_only_a_person_confirms_a_pairing(events in prop::collection::vec(any_event(), 0..30)) {
        prop_assert!(confirms_only_what_was_chosen(&events, step));
    }
}

#[test]
fn bt1_the_check_catches_an_agent_that_says_yes_by_itself() {
    let eager = |state: &mut BluetoothState, event: BluetoothEvent| match event {
        BluetoothEvent::Asks(device, _) => Some(BluetoothCommand::Confirm(device)),
        other => step(state, other),
    };
    let asked = BluetoothEvent::Asks(id(1), Ask::Confirm("1".to_owned()));
    assert!(!confirms_only_what_was_chosen(&[asked], eager));
}

#[test]
fn a_pairing_nobody_started_is_refused_and_one_given_up_says_nothing() {
    let mut state = started();
    let asked = BluetoothEvent::Asks(id(2), Ask::Confirm("1".to_owned()));
    assert_eq!(
        step(&mut state, asked),
        Some(BluetoothCommand::CancelPair(id(2)))
    );
    assert_eq!(
        step(&mut state, BluetoothEvent::Pair(id(1))),
        Some(BluetoothCommand::Pair(id(1)))
    );
    state.leave();
    let late = BluetoothEvent::PairEnded(id(1), Some("cancelled".to_owned()));
    assert_eq!(step(&mut state, late), None);
    assert_eq!(view(&state).unwrap().list.notice, None);
}

#[test]
fn an_unsupported_codec_is_not_asked_for_and_the_list_dims_it() {
    let mut state = BluetoothState::default();
    let mut headset = device(0, true);
    headset.connected = true;
    headset.audio = Some(Audio {
        used_for: Use::Music,
        takes_calls: false,
        in_use: Some(Codec::Ldac),
        chosen: None,
        supported: vec![Codec::Ldac, Codec::Sbc],
    });
    let account = BluetoothHeard {
        devices: vec![headset],
        ..heard()
    };
    step(&mut state, BluetoothEvent::Heard(account));
    step(&mut state, BluetoothEvent::Open(id(0)));
    for event in [
        BluetoothEvent::SetCodec(id(0), Some(Codec::Lc3)),
        BluetoothEvent::SetCodec(id(0), None),
        BluetoothEvent::UseFor(id(0), Use::Calls),
    ] {
        assert_eq!(step(&mut state, event), None);
    }
    assert_eq!(
        step(
            &mut state,
            BluetoothEvent::SetCodec(id(0), Some(Codec::Sbc))
        ),
        Some(BluetoothCommand::Codec(id(0), Some(Codec::Sbc)))
    );
    let sound = view(&state).unwrap().detail.unwrap().sound.unwrap();
    let dimmed: Vec<_> = sound
        .codecs
        .iter()
        .filter(|row| !row.supported)
        .map(|row| row.title.as_str())
        .collect();
    assert_eq!(dimmed, ["AAC", "aptX", "LC3"]);
}

#[test]
fn a_forgotten_device_leaves_its_page() {
    let mut state = started();
    step(&mut state, BluetoothEvent::Open(id(0)));
    assert!(view(&state).unwrap().detail.is_some());
    let without = BluetoothHeard {
        devices: Vec::new(),
        ..heard()
    };
    step(&mut state, BluetoothEvent::Heard(without));
    assert!(view(&state).unwrap().detail.is_none());
}

#[test]
fn an_arriving_file_is_asked_about_then_counted_then_found() {
    let at = |arrival| file_notice("Pixel 9", "trip.mp4", 212_000_000, arrival);
    assert_eq!(
        at(Arrival::Offered).body,
        "trip.mp4, 212 MB. It is saved to Downloads."
    );
    let going = at(Arrival::Receiving(96_000_000));
    assert_eq!(going.body, "trip.mp4, 96 of 212 MB.");
    assert_eq!(going.progress, Some(45));
    assert_eq!(at(Arrival::Done).actions, [("show", "Show in Files")]);
    assert_eq!(
        file_notice("a", "b", 0, Arrival::Receiving(9)).progress,
        Some(0)
    );
}
