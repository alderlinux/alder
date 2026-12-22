//! Claims S1, S3 and S4 of docs/verification.md, property-tested. None is proved.

use alder_kernel::windows::{
    AppKey, Click, DesktopKey, Event, Item, Model, State, Window, WindowKey, apply, click, marks,
    occupied, rebuild, snapshot, view,
};
use proptest::prelude::*;

const PINS: [AppKey; 3] = [AppKey(2), AppKey(9), AppKey(2)];

fn key(raw: u32) -> WindowKey {
    WindowKey { epoch: 1, raw }
}
fn desk(raw: u32) -> DesktopKey {
    DesktopKey { epoch: 1, raw }
}

fn arb_state() -> impl Strategy<Value = State> {
    (
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        prop::bool::weighted(0.2),
    )
        .prop_map(
            |(active, minimized, demands_attention, skip_taskbar)| State {
                active,
                minimized,
                demands_attention,
                skip_taskbar,
            },
        )
}

/// Every event, over few enough keys that events often name windows never opened or closed.
fn arb_event() -> impl Strategy<Value = Event> {
    let id = (0u32..8).prop_map(key);
    let app = (0u32..4).prop_map(AppKey);
    let d = (0u32..3).prop_map(desk);
    prop_oneof![
        (
            id.clone(),
            app.clone(),
            any::<bool>(),
            arb_state(),
            prop::collection::vec(d.clone(), 0..3)
        )
            .prop_map(
                |(id, app, has_icon, state, desktops)| Event::Opened(Window {
                    id,
                    app,
                    has_icon,
                    state,
                    desktops
                })
            ),
        id.clone().prop_map(Event::Closed),
        (id.clone(), app).prop_map(|(i, a)| Event::AppChanged(i, a)),
        (id.clone(), any::<bool>()).prop_map(|(i, h)| Event::IconChanged(i, h)),
        (id.clone(), arb_state()).prop_map(|(i, s)| Event::StateChanged(i, s)),
        (id.clone(), d.clone()).prop_map(|(i, d)| Event::EnteredDesktop(i, d)),
        (id, d).prop_map(|(i, d)| Event::LeftDesktop(i, d)),
    ]
}

fn arb_events() -> impl Strategy<Value = Vec<Event>> {
    prop::collection::vec(arb_event(), 0..60)
}

fn run(events: Vec<Event>) -> Model {
    let mut model = Model::new();
    for event in events {
        apply(&mut model, event);
    }
    model
}

/// The view without what a snapshot cannot carry: which window was active last.
fn without_history(mut items: Vec<Item>) -> Vec<Item> {
    for item in &mut items {
        assert_eq!(item.last_active.is_none(), item.windows.is_empty());
        item.last_active = None;
    }
    items
}

proptest! {
    #[test]
    fn s1_rebuild_equals_history_but_for_the_last_active(events in arb_events()) {
        let watched = run(events);
        let rebuilt = rebuild(&snapshot(&watched));
        prop_assert_eq!(snapshot(&watched), snapshot(&rebuilt));
        prop_assert_eq!(
            without_history(view(&watched, &PINS)),
            without_history(view(&rebuilt, &PINS))
        );
        for d in 0..3 {
            prop_assert_eq!(occupied(&watched, desk(d)), occupied(&rebuilt, desk(d)));
        }
    }

    #[test]
    fn s3_apply_view_and_click_return(events in arb_events()) {
        let mut model = Model::new();
        for event in events {
            apply(&mut model, event);
            for item in view(&model, &PINS) {
                let asked = click(&item.windows, item.focused, item.last_active);
                prop_assert!(marks(item.windows.len()) <= 3);
                match asked {
                    Click::Launch => prop_assert!(item.windows.is_empty()),
                    Click::Activate(w) | Click::Minimize(w) => {
                        prop_assert!(item.windows.contains(&w));
                    }
                }
            }
        }
    }

    #[test]
    fn s4_focus_unique(events in arb_events()) {
        let items = view(&run(events), &PINS);
        let focused: Vec<_> = items.iter().filter(|i| i.focused.is_some()).collect();
        prop_assert!(focused.len() <= 1);
        for item in focused {
            prop_assert!(item.focused.is_some_and(|f| item.windows.contains(&f)));
        }
    }
}

/// Why S1 cannot be stated for the whole view: the snapshot forgets which window was active last.
#[test]
fn s1_the_last_active_window_is_not_in_a_snapshot() {
    let window = |raw, active| {
        Event::Opened(Window {
            id: key(raw),
            app: AppKey(0),
            has_icon: false,
            state: State {
                active,
                ..State::default()
            },
            desktops: Vec::new(),
        })
    };
    let watched = run(vec![
        window(1, true),
        window(2, false),
        Event::StateChanged(key(1), State::default()),
    ]);
    let rebuilt = rebuild(&snapshot(&watched));
    assert_eq!(view(&watched, &[])[0].last_active, Some(key(1)));
    assert_eq!(view(&rebuilt, &[])[0].last_active, Some(key(2)));
}
