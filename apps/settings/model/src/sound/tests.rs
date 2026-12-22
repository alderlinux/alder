//! ST3: the Sound page shows what the server last said, and asks only about that.

use alder_view::Text;
use proptest::prelude::*;

use super::*;
use crate::{Body, Command, Event, Page, State, fixtures, step as app_step, view as app_view};

fn page(state: &State) -> Sound {
    match app_view(state).unwrap().body {
        Body::Sound(page) => *page,
        _ => panic!("not the Sound page"),
    }
}

/// One event through the app, with the machine answering.
fn drive(state: State, port: &FakeSound, event: SoundEvent) -> State {
    let (state, command) = app_step(state, Event::Sound(event));
    match command {
        Command::Sound(command) => {
            port.apply(&command);
            app_step(state, Event::Sound(SoundEvent::Heard(port.read()))).0
        }
        _ => state,
    }
}

fn open(port: &FakeSound) -> State {
    let state = app_step(State::default(), Event::Select(Page::Sound)).0;
    app_step(state, Event::Sound(SoundEvent::Heard(port.read()))).0
}

#[test]
fn the_fixture_reads_as_the_mockup() {
    let page = page(&fixtures::sound());
    let titles: Vec<&str> = page.outputs.iter().map(|r| r.title.as_str()).collect();
    assert_eq!(titles, ["WH-1000XM5", "Laptop speakers", "Desk display"]);
    let details: Vec<&str> = page.outputs.iter().map(|r| r.detail.as_str()).collect();
    assert_eq!(
        details,
        ["Bluetooth headset · Music", "Built in", "Over HDMI"]
    );
    assert_eq!(page.volume.map(|v| v.percent), Some(65));
    assert_eq!(page.test, Some(Text::new("Test")));
    assert_eq!(page.tone, None);
    assert_eq!(page.balance, None);
    let inputs: Vec<(&str, &str)> = page
        .inputs
        .iter()
        .map(|r| (r.title.as_str(), r.detail.as_str()))
        .collect();
    assert_eq!(
        inputs,
        [
            ("Laptop microphone", "Built in"),
            (
                "WH-1000XM5 microphone",
                "Choosing it switches the headset to calls"
            )
        ]
    );
    assert_eq!(page.input_volume.map(|v| v.percent), Some(70));
    assert_eq!(page.level, Some(38));
    let apps: Vec<(&str, u8)> = page
        .apps
        .iter()
        .map(|a| (a.title.as_str(), a.volume.percent))
        .collect();
    assert_eq!(apps, [("Chrome", 100), ("System sounds", 50)]);
}

#[test]
fn the_test_tone_names_its_speaker_and_stops() {
    let page_then = page(&fixtures::sound_test());
    assert_eq!(page_then.test, Some(Text::new("Stop")));
    assert_eq!(
        page_then.tone.as_ref().map(|t| t.words.as_str()),
        Some("Playing a test tone: left speaker")
    );
    assert_eq!(page_then.balance, Some(Balance::CENTRE));
    assert!(page_then.inputs.is_empty() && page_then.apps.is_empty());
    assert_eq!(page_then.level, None);

    let port = FakeSound::new(fixtures::sound_heard());
    let state = drive(open(&port), &port, SoundEvent::Test);
    assert_eq!(port.tone(), Some(Side::Left));
    let state = drive(state, &port, SoundEvent::ToneOn(Side::Right));
    assert_eq!(port.tone(), Some(Side::Right));
    assert_eq!(
        page(&state).tone.map(|t| t.words),
        Some(Text::new("Playing a test tone: right speaker"))
    );
    let state = drive(state, &port, SoundEvent::Test);
    assert_eq!(port.tone(), None);
    assert_eq!(page(&state).test, Some(Text::new("Test")));
}

#[test]
fn leaving_the_page_stops_the_tone() {
    let port = FakeSound::new(fixtures::sound_heard());
    let state = drive(open(&port), &port, SoundEvent::Test);
    let (state, command) = app_step(state, Event::Select(Page::Power));
    assert_eq!(command, Command::Sound(SoundCommand::StopTone));
    assert_eq!(state.sound().tone(), None);
    let (_, command) = app_step(state, Event::Sound(SoundEvent::Test));
    assert_eq!(command, Command::None, "no tone from a page not shown");
}

#[test]
fn a_change_made_elsewhere_is_what_the_page_shows() {
    let port = FakeSound::new(fixtures::sound_heard());
    let state = open(&port);
    port.apply(&SoundCommand::Volume(12, Balance::CENTRE));
    port.apply(&SoundCommand::UseOutput(DeviceId("hdmi".into())));
    let state = app_step(state, Event::Sound(SoundEvent::Heard(port.read()))).0;
    let page = page(&state);
    assert_eq!(page.volume.map(|v| v.percent), Some(12));
    assert_eq!(
        page.outputs.iter().find(|r| r.chosen).map(|r| &r.id.0[..]),
        Some("hdmi")
    );
}

#[test]
fn one_app_is_one_row() {
    let mut heard = fixtures::sound_heard();
    heard.streams.push(Stream {
        id: StreamId(43),
        app: "Chrome".into(),
        icon: None,
        volume: Loudness {
            percent: 30,
            muted: true,
        },
    });
    let port = FakeSound::new(heard);
    let state = open(&port);
    let apps = page(&state).apps;
    assert_eq!(apps.len(), 2);
    assert_eq!(apps[0].streams, [StreamId(41), StreamId(43)]);
    assert!(!apps[0].volume.muted, "muted only when every stream is");
}

#[test]
fn a_headset_in_music_is_not_listened_to_until_chosen() {
    let mut heard = fixtures::sound_heard();
    heard.input = Some(DeviceId("headset-mic".into()));
    let port = FakeSound::new(heard.clone());
    let state = open(&port);
    assert_eq!(
        state.sound().meter(),
        None,
        "opening the page switches nothing"
    );

    heard.input = Some(DeviceId("mic".into()));
    let port = FakeSound::new(heard);
    let state = open(&port);
    assert_eq!(state.sound().meter(), Some(&DeviceId("mic".into())));
    let chosen = DeviceId("headset-mic".into());
    let state = drive(state, &port, SoundEvent::ChooseInput(chosen.clone()));
    assert_eq!(state.sound().meter(), Some(&chosen));
}

fn id() -> impl Strategy<Value = DeviceId> {
    prop_oneof![
        Just("headset"),
        Just("speakers"),
        Just("hdmi"),
        Just("mic"),
        Just("gone")
    ]
    .prop_map(|s| DeviceId(s.to_owned()))
}

fn side() -> impl Strategy<Value = Side> {
    prop_oneof![Just(Side::Left), Just(Side::Right)]
}

fn event() -> impl Strategy<Value = SoundEvent> {
    let ids = proptest::collection::vec((40u32..45).prop_map(StreamId), 0..3);
    prop_oneof![
        id().prop_map(SoundEvent::ChooseOutput),
        id().prop_map(SoundEvent::ChooseInput),
        any::<u8>().prop_map(SoundEvent::SetVolume),
        Just(SoundEvent::ToggleMute),
        any::<u8>().prop_map(SoundEvent::SetInputVolume),
        any::<i32>().prop_map(SoundEvent::SetBalance),
        (ids.clone(), any::<u8>()).prop_map(|(i, p)| SoundEvent::SetAppVolume(i, p)),
        ids.prop_map(SoundEvent::ToggleAppMute),
        Just(SoundEvent::Test),
        side().prop_map(SoundEvent::ToneOn),
        Just(SoundEvent::ToneEnded),
        any::<u8>().prop_map(SoundEvent::Level),
        any::<(bool, bool)>().prop_map(|(output, streams)| {
            let mut heard = fixtures::sound_heard();
            if !output {
                heard.outputs.clear();
                heard.output = None;
                heard.volume = None;
                heard.balance = None;
            }
            if !streams {
                heard.streams.clear();
            }
            SoundEvent::Heard(heard)
        }),
    ]
}

/// A command names only what was last heard, and asks for no more than full volume.
fn holds(command: &SoundCommand, heard: &Heard) -> bool {
    let stream = |ids: &[StreamId]| {
        ids.iter()
            .all(|id| heard.streams.iter().any(|s| s.id == *id))
    };
    match command {
        SoundCommand::UseOutput(id) => heard.outputs.iter().any(|d| d.id == *id),
        SoundCommand::UseInput(id) => heard.inputs.iter().any(|d| d.id == *id),
        SoundCommand::Volume(p, _) | SoundCommand::Balance(p, _) => {
            *p <= 100 && heard.output.is_some()
        }
        SoundCommand::InputVolume(p) => *p <= 100 && heard.input.is_some(),
        SoundCommand::AppVolume(ids, p) => *p <= 100 && stream(ids),
        SoundCommand::AppMute(ids, _) => stream(ids),
        SoundCommand::ToggleMute | SoundCommand::PlayTone(_) => heard.output.is_some(),
        SoundCommand::StopTone => true,
    }
}

proptest! {
    #[test]
    fn st3_commands_name_only_what_was_heard(events in proptest::collection::vec(event(), 0..40)) {
        let mut state = SoundState::default();
        let mut playing = false;
        step(&mut state, SoundEvent::Heard(fixtures::sound_heard()));
        for event in events {
            let ended = event == SoundEvent::ToneEnded;
            let command = step(&mut state, event);
            if let (Some(command), Some(heard)) = (&command, &state.heard) {
                prop_assert!(holds(command, heard), "{command:?} against {heard:?}");
            }
            match command {
                Some(SoundCommand::PlayTone(_)) => playing = true,
                Some(SoundCommand::StopTone) => playing = false,
                _ => {}
            }
            if ended {
                playing = false;
            }
            // The page says Stop exactly while a tone the app asked for plays, and never
            // without an output.
            prop_assert_eq!(state.tone.is_some(), playing);
            if state.heard.as_ref().is_some_and(|h| h.output.is_none()) {
                prop_assert_eq!(state.tone, None);
            }
        }
    }
}

#[test]
fn st3_the_property_catches_a_page_that_trusts_the_click() {
    // The mutant asks for whatever row was clicked, listed or not.
    let mutant = |state: &mut SoundState, event: SoundEvent| match event {
        SoundEvent::ChooseOutput(id) => Some(SoundCommand::UseOutput(id)),
        other => step(state, other),
    };
    let heard = fixtures::sound_heard();
    let found = proptest::test_runner::TestRunner::default().run(
        &proptest::collection::vec(event(), 0..40),
        |events| {
            let mut state = SoundState::default();
            mutant(&mut state, SoundEvent::Heard(heard.clone()));
            for event in events {
                let command = mutant(&mut state, event);
                if let (Some(command), Some(heard)) = (&command, &state.heard) {
                    prop_assert!(holds(command, heard));
                }
            }
            Ok(())
        },
    );
    assert!(found.is_err());
}

proptest! {
    #[test]
    fn st3_shows_the_service(
        steps in proptest::collection::vec((event(), any::<bool>()), 0..30),
    ) {
        let port = FakeSound::new(fixtures::sound_heard());
        let mut state = open(&port);
        for (event, elsewhere) in steps {
            // The page's own reports are replaced by the server's.
            if matches!(event, SoundEvent::Heard(_)) {
                continue;
            }
            if elsewhere {
                // Someone else makes the same change, and the server signals it.
                let mut other = state.sound().clone();
                if let Some(command) = step(&mut other, event) {
                    port.apply(&command);
                    state = app_step(state, Event::Sound(SoundEvent::Heard(port.read()))).0;
                }
            } else {
                state = drive(state, &port, event);
            }
            prop_assert_eq!(state.sound().heard.as_ref(), Some(&port.read()));
        }
    }
}
