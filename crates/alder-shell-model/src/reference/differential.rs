//! The old path and the kernel's, fed the same events, show the same after every one of them.

use std::collections::BTreeSet;

use proptest::prelude::*;

use super::ReferenceList;
use crate::{
    AppId, Desktop, DesktopEvent, DesktopId, Desktops, Epoch, Window, WindowEvent, WindowId,
    WindowList, WindowState, pager,
};

/// Two connections, so that equal numbers on different epochs stay different handles.
fn arb_window_id() -> impl Strategy<Value = WindowId> + Clone {
    (1u32..3, 0u32..5).prop_map(|(e, n)| WindowId::new(Epoch::new(e), n))
}
fn desktop(n: u32) -> DesktopId {
    DesktopId::new(Epoch::FIRST, n)
}
fn arb_app() -> impl Strategy<Value = AppId> {
    prop::sample::select(vec!["a", "b", "c", "d", "a.desktop", ""]).prop_map(AppId::new)
}
fn arb_icon() -> impl Strategy<Value = Option<String>> {
    prop::option::of("[a-c]")
}
fn arb_state() -> impl Strategy<Value = WindowState> {
    (
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        prop::bool::weighted(0.2),
    )
        .prop_map(
            |(active, minimized, demands_attention, skip_taskbar)| WindowState {
                active,
                minimized,
                demands_attention,
                skip_taskbar,
            },
        )
}

fn arb_event() -> impl Strategy<Value = WindowEvent> {
    let id = arb_window_id();
    let d = (0u32..3).prop_map(desktop);
    prop_oneof![
        3 => (
            id.clone(),
            arb_app(),
            "[a-z]{0,2}",
            arb_icon(),
            arb_state(),
            prop::collection::btree_set(d.clone(), 0..3)
        )
            .prop_map(|(id, app, title, icon, state, desktops)| {
                WindowEvent::Opened(Window { id, app, title, icon, state, desktops })
            }),
        1 => id.clone().prop_map(WindowEvent::Closed),
        1 => (id.clone(), "[a-z]{0,2}").prop_map(|(i, t)| WindowEvent::TitleChanged(i, t)),
        1 => (id.clone(), arb_app()).prop_map(|(i, a)| WindowEvent::AppChanged(i, a)),
        1 => (id.clone(), arb_icon()).prop_map(|(i, c)| WindowEvent::IconChanged(i, c)),
        3 => (id.clone(), arb_state()).prop_map(|(i, s)| WindowEvent::StateChanged(i, s)),
        1 => (id.clone(), d.clone()).prop_map(|(i, d)| WindowEvent::EnteredDesktop(i, d)),
        1 => (id, d).prop_map(|(i, d)| WindowEvent::LeftDesktop(i, d)),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn the_kernel_path_equals_the_old_path(
        events in prop::collection::vec(arb_event(), 0..60),
        pins in prop::collection::vec(arb_app(), 0..4),
    ) {
        let mut desktops = Desktops::new();
        for n in 0..3 {
            desktops.apply(DesktopEvent::Added(Desktop {
                id: desktop(n),
                name: String::new(),
                position: n,
            }));
        }
        let mut old = ReferenceList::default();
        let mut new = WindowList::new();
        let mut ids = BTreeSet::new();
        for event in events {
            if let WindowEvent::Opened(w) = &event {
                ids.insert(w.id);
            }
            old.apply(event.clone());
            new.apply(event);
            prop_assert_eq!(old.len(), new.len());
            prop_assert_eq!(old.is_empty(), new.is_empty());
            prop_assert_eq!(old.snapshot(), new.snapshot());
            for id in &ids {
                prop_assert_eq!(old.get(*id).cloned(), new.get(*id));
            }
            let bar = new.taskbar(&pins);
            prop_assert_eq!(&old.taskbar(&pins), &bar);
            for item in &bar {
                prop_assert_eq!(super::click(item), item.click());
                prop_assert_eq!(item.windows.len().min(3), item.running_marks());
            }
            for entry in pager(&desktops, &new) {
                prop_assert_eq!(old.occupied(entry.id), entry.occupied);
            }
        }
    }
}
