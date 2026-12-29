use super::*;
use crate::{Axis, Command, Event, Placement, State, Target, WindowView, step, view};
use alder_config::{ConfigStore, FakeConfig, Layer, Source, Value, resolve};
use alder_view::{ActionId, Dye};
use groves_core::fake::FakeGroves;
use groves_core::port::{GroveState, Groves, PortError, Row};
use proptest::prelude::*;

fn read(text: &str) -> Settings {
    let (config, _) = resolve(
        &SCHEMA,
        &[Layer {
            source: Source::User,
            text,
        }],
    );
    Settings::from_config(&config)
}

#[test]
fn the_defaults_are_the_rfcs() {
    assert_eq!(read(""), Settings::default());
    assert_eq!(SCHEMA.area.name(), "apps/terminal");
}

#[test]
fn every_default_fits_its_kind() {
    for key in SCHEMA.keys {
        assert_eq!(
            key.kind.coerce(&key.default_value()),
            Ok(key.default_value()),
            "{}",
            key.path
        );
    }
}

#[test]
fn a_file_changes_the_values_it_names() {
    let s = read(
        "[text]\nsize = 16\nfont = \"Iosevka\"\n[cursor]\nshape = \"bar\"\nblink = true\n\
         [colours]\ntheme = \"dark\"\n[scrollback]\nlines = 500\n[tabs]\nwhen-stopped = \"ask\"\n\
         without-grove = \"groves\"\n[commands]\nnotify = false\nnotify-after = 3\nmarks = false\n",
    );
    assert_eq!(s.size, 16.0);
    assert_eq!(s.font, "Iosevka");
    assert_eq!(s.cursor, CursorShape::Bar);
    assert!(s.blink);
    assert_eq!(s.theme, Theme::Dark);
    assert_eq!(s.scrollback, 500);
    assert_eq!(s.when_stopped, WhenStopped::Ask);
    assert_eq!(s.without_grove, WithoutGrove::Groves);
    assert!(!s.notify && !s.marks);
    assert_eq!(s.notify_after, 3);
    assert!(s.ligatures && s.colour_by_grove);
}

#[test]
fn a_bad_value_gives_the_default_for_that_key_only() {
    let (config, diagnostics) = resolve(
        &SCHEMA,
        &[Layer {
            source: Source::User,
            text: "[text]\nsize = 500\n[cursor]\nshape = \"star\"\nblink = true\n",
        }],
    );
    let s = Settings::from_config(&config);
    assert_eq!(s.size, 13.5);
    assert_eq!(s.cursor, CursorShape::Block);
    assert!(s.blink);
    assert_eq!(diagnostics.len(), 2);
}

#[test]
fn the_theme_follows_the_desk_only_when_asked() {
    assert!(Theme::Desk.dark(true) && !Theme::Desk.dark(false));
    assert!(!Theme::Light.dark(true) && Theme::Dark.dark(false));
}

#[test]
fn a_store_writes_one_key_and_a_watcher_sees_it() {
    let store = FakeConfig::new();
    let watch = store.watch(&SCHEMA);
    store.set(&SCHEMA, &SIZE, Value::Num(15.0)).unwrap();
    let update = watch.drain().pop().unwrap();
    assert_eq!(update.changed, ["text.size"]);
    assert_eq!(Settings::from_config(&update.config).size, 15.0);
}

fn grove_row(name: &str, state: &str, is_default: bool) -> Row {
    Row {
        name: name.into(),
        image: "quay.io/toolbx/ubuntu-toolbox:26.04".into(),
        state: state.into(),
        updates: -1,
        is_default,
    }
}

#[test]
fn when_stopped_ask_prompts_before_starting_and_toggles_live() {
    let port = FakeGroves::new("/Groves", &[grove_row("work", "stopped", true)]);
    let info = port.default_grove().unwrap().unwrap();
    let mut state = State::default();

    // Toggling to Ask live makes opening a stopped grove ask instead of starting.
    state.apply_settings(&read("[tabs]\nwhen-stopped = \"ask\"\n"));
    assert_eq!(state.when_stopped(), WhenStopped::Ask);

    let (state, cmd) = step(state, Event::DefaultRead(Ok(Some(info.clone()))));
    assert_eq!(cmd, Command::None);
    assert!(state.focused().is_none());
    let (start_id, confirm) = state.start_question().expect("start confirmation");
    assert_eq!(confirm.title().as_str(), "Start work?");
    let start_action = confirm.confirm().id.clone();
    let cancel_action = confirm.cancel().id.clone();

    // Stale or cancel answers never start the grove.
    let (mut cancelled, cmd) = step(state.clone(), Event::StartAnswered(start_id, cancel_action));
    assert_eq!(cmd, Command::None);
    assert!(cancelled.start_question().is_none());
    assert!(cancelled.focused().is_none());

    // Confirming starts watching the stopped grove and opens its pane.
    let (confirmed, cmd) = step(state, Event::StartAnswered(start_id, start_action.clone()));
    let Command::WatchGrove(pane, name) = cmd else {
        panic!("expected WatchGrove, got {cmd:?}");
    };
    assert_eq!(name.as_str(), "work");
    assert!(confirmed.start_question().is_none());
    assert_eq!(confirmed.focused(), Some(pane));
    // Replaying the same StartId is a no-op.
    let (after_replay, replay_cmd) = step(
        confirmed.clone(),
        Event::StartAnswered(start_id, start_action),
    );
    assert_eq!(replay_cmd, Command::None);
    assert_eq!(after_replay, confirmed);
    // Once confirmed, GroveStatus(Stopped) requests StartGrove.
    let (_, start_cmd) = step(
        confirmed,
        Event::GroveStatus(pane, Some(GroveState::Stopped)),
    );
    assert_eq!(start_cmd, Command::StartGrove(pane));

    // A running grove does not ask even when when-stopped = "ask".
    let running_port = FakeGroves::new("/Groves", &[grove_row("work", "running", true)]);
    let running_info = running_port.default_grove().unwrap().unwrap();
    let (running_state, cmd) = step(
        cancelled.clone(),
        Event::DefaultRead(Ok(Some(running_info))),
    );
    assert!(matches!(cmd, Command::Start(_, Target::Grove { .. })));
    assert!(running_state.start_question().is_none());

    // Toggling back to Start live starts stopped groves without asking.
    cancelled.apply_settings(&read("[tabs]\nwhen-stopped = \"start\"\n"));
    let (started, cmd) = step(cancelled, Event::DefaultRead(Ok(Some(info))));
    assert!(matches!(cmd, Command::WatchGrove(_, _)));
    assert!(started.start_question().is_none());
}

#[test]
fn when_stopped_ask_for_split_invalidates_if_focus_changes() {
    let port = FakeGroves::new("/Groves", &[grove_row("work", "stopped", false)]);
    let rows = port.list().unwrap();
    let name = rows[0].name.clone();
    let (mut state, Command::Start(first, _)) = step(State::default(), Event::NewTab(Target::Host))
    else {
        panic!("expected host tab");
    };
    state.set_when_stopped(WhenStopped::Ask);
    let (state, cmd) = step(
        state,
        Event::GroveRead(name, Placement::Split(first, Axis::Horizontal), rows),
    );
    assert_eq!(cmd, Command::None);
    let (start_id, confirm) = state.start_question().expect("split start confirmation");
    assert!(confirm.body().as_str().contains("split"));
    let start_action = confirm.confirm().id.clone();

    // Opening another tab changes focus and invalidates the split confirmation.
    let (state, _) = step(state, Event::NewTab(Target::Host));
    assert!(state.start_question().is_none());
    let (_, cmd) = step(state, Event::StartAnswered(start_id, start_action));
    assert_eq!(cmd, Command::None);

    // Menu status text reflects when-stopped live.
    let (menu_state, _) = step(
        State::default(),
        Event::TargetsChanged(port.list().unwrap()),
    );
    let row = &menu_state.menu()[0];
    assert_eq!(
        row.status_for(WhenStopped::Start).1.as_str(),
        "stopped, starts on open"
    );
    assert_eq!(row.status_for(WhenStopped::Ask).1.as_str(), "stopped");
}

#[test]
fn without_grove_switches_live_between_host_and_groves() {
    let mut state = State::default();
    assert_eq!(state.without_grove(), WithoutGrove::Host);

    // Default Host opens Alder (system) when no grove exists.
    let (after_host, cmd) = step(state.clone(), Event::DefaultRead(Ok(None)));
    assert!(matches!(cmd, Command::Start(_, Target::Host)));
    assert!(after_host.focused().is_some());

    // Live toggle to Groves opens Groves when Groves answers with no default grove.
    state.apply_settings(&read("[tabs]\nwithout-grove = \"groves\"\n"));
    assert_eq!(state.without_grove(), WithoutGrove::Groves);
    let (after_groves, cmd) = step(state.clone(), Event::DefaultRead(Ok(None)));
    assert_eq!(cmd, Command::OpenGroves);
    assert!(after_groves.focused().is_none());

    // If Groves itself is unavailable, Terminal still falls back to Alder (system).
    let (_, cmd) = step(
        state.clone(),
        Event::DefaultRead(Err(PortError::Unavailable("down".into()))),
    );
    assert!(matches!(cmd, Command::Start(_, Target::Host)));

    // Live toggle back to Host restores host opening.
    state.apply_settings(&read("[tabs]\nwithout-grove = \"host\"\n"));
    let (_, cmd) = step(state, Event::DefaultRead(Ok(None)));
    assert!(matches!(cmd, Command::Start(_, Target::Host)));
}

#[test]
fn colour_by_grove_updates_open_tab_and_split_accents_live() {
    let port = FakeGroves::new("/Groves", &[grove_row("work", "running", true)]);
    let info = port.default_grove().unwrap().unwrap();
    let (state, Command::Start(first, _)) =
        step(State::default(), Event::DefaultRead(Ok(Some(info.clone()))))
    else {
        panic!("expected grove tab");
    };
    let grove_target = Target::from_info(&info).unwrap();
    let (state, _) = step(
        state,
        Event::Split {
            pane: first,
            axis: Axis::Horizontal,
            target: Target::Host,
        },
    );
    let (mut state, _) = step(
        state,
        Event::Split {
            pane: first,
            axis: Axis::Vertical,
            target: grove_target,
        },
    );

    let WindowView::Tabs(tabs) = view(&state).unwrap() else {
        panic!("expected tabs");
    };
    assert_eq!(tabs[0].accent, Some(Dye::Ochre));
    assert_eq!(tabs[0].panes[0].accent, Some(Dye::Ochre));
    assert_eq!(tabs[0].panes[1].accent, Some(Dye::Ochre));
    assert_eq!(tabs[0].panes[2].accent, None);

    // Disable colour-by-grove live: all tab and split accents become neutral (None).
    state.apply_settings(&read("[tabs]\ncolour-by-grove = false\n"));
    let WindowView::Tabs(tabs) = view(&state).unwrap() else {
        panic!("expected tabs");
    };
    assert_eq!(tabs[0].accent, None);
    assert!(tabs[0].panes.iter().all(|p| p.accent.is_none()));

    // Re-enable colour-by-grove live: grove accents return, host stays None.
    state.apply_settings(&read("[tabs]\ncolour-by-grove = true\n"));
    let WindowView::Tabs(tabs) = view(&state).unwrap() else {
        panic!("expected tabs");
    };
    assert_eq!(tabs[0].accent, Some(Dye::Ochre));
    assert_eq!(tabs[0].panes[0].accent, Some(Dye::Ochre));
    assert_eq!(tabs[0].panes[1].accent, Some(Dye::Ochre));
    assert_eq!(tabs[0].panes[2].accent, None);
}

#[test]
fn marks_and_ligatures_settings_parse_and_toggle_live() {
    let mut state = State::default();
    assert!(state.marks());
    let disabled = read("[commands]\nmarks = false\n[text]\nligatures = false\n");
    assert!(!disabled.marks && !disabled.ligatures);
    state.apply_settings(&disabled);
    assert!(!state.marks());

    let enabled = read("[commands]\nmarks = true\n[text]\nligatures = true\n");
    assert!(enabled.marks && enabled.ligatures);
    state.apply_settings(&enabled);
    assert!(state.marks());
}

proptest! {
    #[test]
    fn live_settings_toggles_preserve_invariants(
        colour_by_grove in any::<bool>(),
        marks in any::<bool>(),
        ask_stopped in any::<bool>(),
        open_groves in any::<bool>(),
        confirm_start in any::<bool>(),
    ) {
        let settings = Settings {
            colour_by_grove,
            marks,
            when_stopped: if ask_stopped { WhenStopped::Ask } else { WhenStopped::Start },
            without_grove: if open_groves { WithoutGrove::Groves } else { WithoutGrove::Host },
            ..Settings::default()
        };

        let mut state = State::default();
        state.apply_settings(&settings);
        prop_assert_eq!(state.colour_by_grove(), colour_by_grove);
        prop_assert_eq!(state.marks(), marks);
        prop_assert_eq!(state.when_stopped(), settings.when_stopped);
        prop_assert_eq!(state.without_grove(), settings.without_grove);

        // Without grove behavior follows without-grove exactly.
        let (_, empty_cmd) = step(state.clone(), Event::DefaultRead(Ok(None)));
        if open_groves {
            prop_assert_eq!(empty_cmd, Command::OpenGroves);
        } else {
            prop_assert!(matches!(empty_cmd, Command::Start(_, Target::Host)));
        }

        // Stopped grove behavior follows when-stopped exactly.
        let port = FakeGroves::new("/Groves", &[grove_row("work", "stopped", true)]);
        let info = port.default_grove().unwrap().unwrap();
        let (stopped_state, stopped_cmd) = step(state.clone(), Event::DefaultRead(Ok(Some(info))));
        if ask_stopped {
            prop_assert_eq!(stopped_cmd, Command::None);
            let (id, confirm) = stopped_state.start_question().unwrap();
            let answer = if confirm_start {
                confirm.confirm().id.clone()
            } else {
                ActionId::new("cancel").unwrap()
            };
            let (after, answer_cmd) = step(stopped_state, Event::StartAnswered(id, answer));
            prop_assert!(after.start_question().is_none());
            if confirm_start {
                prop_assert!(matches!(answer_cmd, Command::WatchGrove(_, _)));
            } else {
                prop_assert_eq!(answer_cmd, Command::None);
            }
        } else {
            prop_assert!(matches!(stopped_cmd, Command::WatchGrove(_, _)));
            prop_assert!(stopped_state.start_question().is_none());
        }

        // Open grove tab accent follows colour-by-grove exactly.
        let running = FakeGroves::new("/Groves", &[grove_row("work", "running", true)]);
        let info = running.default_grove().unwrap().unwrap();
        let (open_state, _) = step(state, Event::DefaultRead(Ok(Some(info))));
        let WindowView::Tabs(tabs) = view(&open_state).unwrap() else {
            panic!("expected tabs");
        };
        let expected_accent = colour_by_grove.then_some(Dye::Ochre);
        prop_assert_eq!(tabs[0].accent, expected_accent);
        prop_assert_eq!(tabs[0].panes[0].accent, expected_accent);
    }
}
