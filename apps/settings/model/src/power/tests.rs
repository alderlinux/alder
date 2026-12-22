//! The Power page shows the machine and the files, and asks only what they allow.

use alder_config::areas::power::SCHEMA;
use alder_config::{FakeConfig, Source};
use proptest::prelude::*;

use super::*;
use crate::{Body, Command, Event, Page, State, fixtures, step as app_step, view as app_view};

fn page(state: &State) -> Power {
    match app_view(state).unwrap().body {
        Body::Power(page) => *page,
        _ => panic!("not the Power page"),
    }
}

fn send(state: State, event: PowerEvent) -> (State, Command) {
    app_step(state, Event::Power(event))
}

/// One event through the app, with the machine and the store answering.
fn drive(state: State, port: &FakePower, store: &FakeConfig, event: PowerEvent) -> State {
    let (state, command) = send(state, event);
    match command {
        Command::Power(PowerCommand::Mode(mode)) => {
            port.set_mode(mode);
            send(state, PowerEvent::Heard(port.read())).0
        }
        Command::Power(PowerCommand::Write(setting)) => {
            let state = send(state, write_power(store, setting)).0;
            send(state, power_report(store)).0
        }
        _ => state,
    }
}

fn open(port: &FakePower, store: &FakeConfig) -> State {
    let state = app_step(State::default(), Event::Select(Page::Power)).0;
    let state = send(state, PowerEvent::Heard(port.read())).0;
    send(state, power_report(store)).0
}

fn texts(row: &ChoiceRow) -> Vec<(Option<&str>, &str)> {
    row.choices
        .iter()
        .map(|c| {
            (
                c.caption.as_ref().map(Text::as_str),
                c.options[c.selected].0.as_str(),
            )
        })
        .collect()
}

#[test]
fn a_laptop_is_the_mockup() {
    let page = page(&fixtures::power());
    let battery = page.battery.unwrap();
    assert_eq!(battery.words.as_str(), "82% · about 5 h 20 min left");
    assert!(!battery.in_taskbar, "off by default");
    let modes: Vec<(&str, bool)> = page
        .modes
        .iter()
        .map(|m| (m.title.as_str(), m.chosen))
        .collect();
    assert_eq!(
        modes,
        [
            ("Power saver", false),
            ("Balanced", true),
            ("Performance", false)
        ]
    );
    assert_eq!(
        texts(&page.idle[0]),
        [
            (Some("On battery"), "5 min"),
            (Some("Plugged in"), "10 min")
        ]
    );
    assert_eq!(
        texts(&page.idle[1]),
        [
            (Some("On battery"), "15 min"),
            (Some("Plugged in"), "Never")
        ]
    );
    assert_eq!(texts(&page.lid.unwrap()), [(None, "Sleep")]);
    assert_eq!(page.button, None);
    assert_eq!(page.notice, None);
}

#[test]
fn a_computer_without_a_battery_is_the_other_mockup() {
    let page = page(&fixtures::power_desktop());
    assert_eq!(page.battery, None);
    assert_eq!(page.lid, None);
    assert_eq!(texts(&page.idle[0]), [(None, "10 min")]);
    assert_eq!(texts(&page.idle[1]), [(None, "Never")]);
    assert_eq!(
        page.idle[1].detail.as_ref().map(Text::as_str),
        Some("Open apps stay as they are.")
    );
    assert_eq!(texts(&page.button.unwrap()), [(None, "Ask what to do")]);
}

#[test]
fn only_offered_modes_are_listed_and_asked_for() {
    let heard = PowerHeard {
        mode: Some(Profile::Balanced),
        offered: vec![Profile::Balanced, Profile::PowerSaver],
        ..PowerHeard::default()
    };
    let port = FakePower::new(heard);
    let state = open(&port, &FakeConfig::new());
    assert_eq!(page(&state).modes.len(), 2);
    let (_, command) = send(state, PowerEvent::ChooseMode(Profile::Performance));
    assert_eq!(command, Command::None);
}

#[test]
fn a_file_another_tool_keeps_is_not_written() {
    let store = FakeConfig::new();
    store.manage(&SCHEMA);
    let port = FakePower::new(fixtures::power_heard());
    let state = open(&port, &store);
    assert!(page(&state).notice.is_some());
    assert!(page(&state).lid.unwrap().choices[0].read_only);
    let (_, command) = send(state, PowerEvent::Choose(Setting::Lid(LidAction::Lock)));
    assert_eq!(command, Command::None);
}

#[test]
fn a_time_the_file_holds_is_offered_even_when_unusual() {
    let store = FakeConfig::new();
    store.put(&SCHEMA, Source::User, "[sleep]\nbattery = 90\n");
    let port = FakePower::new(fixtures::power_heard());
    let page = page(&open(&port, &store));
    assert_eq!(texts(&page.idle[1])[0].1, "90 min");
}

fn mode() -> impl Strategy<Value = Profile> {
    prop_oneof![
        Just(Profile::PowerSaver),
        Just(Profile::Balanced),
        Just(Profile::Performance)
    ]
}

fn setting() -> impl Strategy<Value = Setting> {
    let supply = prop_oneof![Just(Supply::Battery), Just(Supply::PluggedIn)];
    let minutes = prop_oneof![Just(0u16), Just(1), Just(5), Just(10), Just(60), Just(1440)];
    prop_oneof![
        any::<bool>().prop_map(Setting::Percent),
        (supply.clone(), minutes.clone()).prop_map(|(s, m)| Setting::ScreenOff(s, m)),
        (supply, minutes).prop_map(|(s, m)| Setting::Sleep(s, m)),
        proptest::sample::select(LidAction::ALL.to_vec()).prop_map(Setting::Lid),
        proptest::sample::select(ButtonAction::ALL.to_vec()).prop_map(Setting::Button),
    ]
}

#[derive(Clone, Debug)]
enum Step {
    Click(PowerEvent),
    Elsewhere(Setting),
    ElsewhereMode(Profile),
}

fn steps() -> impl Strategy<Value = Vec<Step>> {
    let one = prop_oneof![
        mode().prop_map(|m| Step::Click(PowerEvent::ChooseMode(m))),
        setting().prop_map(|s| Step::Click(PowerEvent::Choose(s))),
        setting().prop_map(Step::Elsewhere),
        mode().prop_map(Step::ElsewhereMode),
    ];
    proptest::collection::vec(one, 0..30)
}

/// Runs the steps and checks the page against the machine and the files after each.
fn check(
    steps: Vec<Step>,
    click: impl Fn(State, &FakePower, &FakeConfig, PowerEvent) -> State,
) -> Result<(), TestCaseError> {
    let port = FakePower::new(fixtures::power_heard());
    let store = FakeConfig::new();
    let mut state = open(&port, &store);
    for one in steps {
        match one {
            Step::Click(event) => state = click(state, &port, &store, event),
            Step::Elsewhere(setting) => {
                write_power(&store, setting);
                state = send(state, power_report(&store)).0;
            }
            Step::ElsewhereMode(mode) => {
                port.set_mode(mode);
                state = send(state, PowerEvent::Heard(port.read())).0;
            }
        }
        prop_assert_eq!(page(&state), page(&open(&port, &store)));
    }
    Ok(())
}

proptest! {
    #[test]
    fn st3_power_shows_the_file_and_the_service(steps in steps()) {
        check(steps, drive)?;
    }
}

#[test]
fn st3_the_property_catches_a_power_page_that_shows_the_click() {
    // The mutant draws the switch as clicked and never writes.
    let mutant = |mut state: State, _: &FakePower, _: &FakeConfig, event: PowerEvent| {
        if let PowerEvent::Choose(Setting::Percent(on)) = event {
            let early = FakeConfig::new();
            write_power(&early, Setting::Percent(on));
            state = send(state, power_report(&early)).0;
        }
        state
    };
    let found =
        proptest::test_runner::TestRunner::default().run(&steps(), |steps| check(steps, mutant));
    assert!(found.is_err());
}
