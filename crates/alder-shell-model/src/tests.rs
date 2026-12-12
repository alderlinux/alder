use super::{DesktopId, Epoch, WindowId};

fn wid(n: u32) -> WindowId {
    WindowId::new(Epoch::FIRST, n)
}
fn did(n: u32) -> DesktopId {
    DesktopId::new(Epoch::FIRST, n)
}

mod unit {
    use super::super::*;
    use super::wid;

    fn win(id: u32, app: &str) -> Window {
        Window {
            title: format!("t{id}"),
            ..Window::new(wid(id), AppId::new(app))
        }
    }
    fn active() -> WindowState {
        WindowState {
            active: true,
            ..Default::default()
        }
    }

    #[test]
    fn app_id_normalises() {
        assert_eq!(
            AppId::new(" org.kde.konsole.desktop ").as_str(),
            "org.kde.konsole"
        );
        assert_eq!(AppId::new(""), AppId::unknown());
        assert_eq!(AppId::new(".desktop"), AppId::unknown());
    }

    #[test]
    fn two_windows_one_icon() {
        let mut l = WindowList::new();
        l.apply(WindowEvent::Opened(win(1, "a")));
        l.apply(WindowEvent::Opened(win(2, "b")));
        l.apply(WindowEvent::Opened(win(3, "a")));
        let bar = l.taskbar(&[]);
        assert_eq!(bar.len(), 2);
        assert_eq!(bar[0].app.as_str(), "a");
        assert_eq!(bar[0].windows, vec![wid(1), wid(3)]);
    }

    #[test]
    fn click_unfocused_activates_last_active() {
        let mut l = WindowList::new();
        l.apply(WindowEvent::Opened(win(1, "a")));
        l.apply(WindowEvent::Opened(win(2, "a")));
        l.apply(WindowEvent::StateChanged(wid(1), active()));
        l.apply(WindowEvent::Opened(win(3, "b")));
        l.apply(WindowEvent::StateChanged(wid(3), active()));
        let a = &l.taskbar(&[])[0];
        assert_eq!(a.focused, None);
        assert_eq!(a.click(), ClickAction::Activate(wid(1)));
    }

    #[test]
    fn click_focused_single_minimises() {
        let mut l = WindowList::new();
        l.apply(WindowEvent::Opened(win(1, "a")));
        l.apply(WindowEvent::StateChanged(wid(1), active()));
        assert_eq!(l.taskbar(&[])[0].click(), ClickAction::Minimize(wid(1)));
    }

    #[test]
    fn skip_taskbar_hidden() {
        let mut l = WindowList::new();
        let mut w = win(1, "panel");
        w.state.skip_taskbar = true;
        l.apply(WindowEvent::Opened(w));
        assert!(l.taskbar(&[]).is_empty());
    }

    #[test]
    fn events_for_unknown_windows_are_ignored() {
        let mut l = WindowList::new();
        l.apply(WindowEvent::TitleChanged(wid(9), "x".into()));
        l.apply(WindowEvent::StateChanged(wid(9), active()));
        l.apply(WindowEvent::Closed(wid(9)));
        assert!(l.is_empty());
    }
}

mod props {
    use super::super::*;
    use super::wid;
    use proptest::prelude::*;
    use std::collections::HashSet;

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
    fn arb_app() -> impl Strategy<Value = AppId> {
        prop::sample::select(vec!["a", "b", "c", "org.x.y.desktop", ""]).prop_map(AppId::new)
    }
    fn arb_event() -> impl Strategy<Value = WindowEvent> {
        let id = (0u32..8).prop_map(|n| WindowId::new(Epoch::FIRST, n));
        prop_oneof![
            (id.clone(), arb_app(), arb_state()).prop_map(|(id, app, state)| {
                WindowEvent::Opened(Window {
                    state,
                    ..Window::new(id, app)
                })
            }),
            id.clone().prop_map(WindowEvent::Closed),
            (id.clone(), "[a-z]{0,4}").prop_map(|(i, t)| WindowEvent::TitleChanged(i, t)),
            (id.clone(), arb_app()).prop_map(|(i, a)| WindowEvent::AppChanged(i, a)),
            (id.clone(), arb_state()).prop_map(|(i, s)| WindowEvent::StateChanged(i, s)),
        ]
    }
    fn run(evs: &[WindowEvent]) -> WindowList {
        let mut l = WindowList::new();
        for e in evs {
            l.apply(e.clone());
        }
        l
    }

    proptest! {
        /// Every listed window is in exactly one group; groups have distinct apps.
        #[test]
        fn partition(evs in prop::collection::vec(arb_event(), 0..60)) {
            let l = run(&evs);
            let bar = l.taskbar(&[]);
            let mut seen = HashSet::new();
            let mut apps = HashSet::new();
            for item in &bar {
                prop_assert!(apps.insert(item.app.clone()));
                prop_assert!(!item.windows.is_empty());
                for w in &item.windows {
                    prop_assert!(seen.insert(*w));
                    let win = l.get(*w).unwrap();
                    prop_assert_eq!(&win.app, &item.app);
                    prop_assert!(!win.state.skip_taskbar);
                }
            }
            let listed = l.entries.values().filter(|e| !e.window.state.skip_taskbar).count();
            prop_assert_eq!(seen.len(), listed);
        }

        /// The model never has two active windows, and a group's focus is that active window.
        #[test]
        fn single_focus(evs in prop::collection::vec(arb_event(), 0..60)) {
            let l = run(&evs);
            let active: Vec<_> = l.entries.values().filter(|e| e.window.state.active).collect();
            prop_assert!(active.len() <= 1, "{:?}", active);
            let focused: Vec<_> = l.taskbar(&[]).iter().filter_map(|i| i.focused).collect();
            prop_assert!(focused.len() <= 1);
        }

        /// Closed windows are gone; a title change never reorders the bar.
        #[test]
        fn close_removes_and_titles_do_not_reorder(
            evs in prop::collection::vec(arb_event(), 0..40), victim in 0u32..8, t in "[a-z]{1,3}"
        ) {
            let mut l = run(&evs);
            let before: Vec<_> = l.taskbar(&[]).iter().map(|i| i.app.clone()).collect();
            l.apply(WindowEvent::TitleChanged(wid(victim), t));
            let after: Vec<_> = l.taskbar(&[]).iter().map(|i| i.app.clone()).collect();
            prop_assert_eq!(before, after);
            l.apply(WindowEvent::Closed(wid(victim)));
            prop_assert!(l.get(wid(victim)).is_none());
            prop_assert!(l.taskbar(&[]).iter().all(|i| !i.windows.contains(&wid(victim))));
        }

        /// A click always targets a window of its own group, and repeated clicks on a focused group
        /// (applying the result as the compositor would) visit every window of it.
        #[test]
        fn click_targets_group_and_cycles(evs in prop::collection::vec(arb_event(), 0..60)) {
            let mut l = run(&evs);
            for item in l.taskbar(&[]) {
                match item.click() {
                    ClickAction::Activate(w) | ClickAction::Minimize(w) => {
                        prop_assert!(item.windows.contains(&w));
                    }
                    ClickAction::Launch(_) => prop_assert!(false, "running app asked to launch"),
                }
            }
            if let Some(item) = l.taskbar(&[]).into_iter().find(|i| i.windows.len() > 1) {
                let app = item.app.clone();
                // First click focuses the group, then each click moves to the next window.
                let mut visited = HashSet::new();
                for _ in 0..item.windows.len() + 1 {
                    let cur = l.taskbar(&[]).into_iter().find(|i| i.app == app).unwrap();
                    if let ClickAction::Activate(w) = cur.click() {
                        visited.insert(w);
                        let mut s = l.get(w).unwrap().state;
                        s.active = true;
                        s.minimized = false;
                        l.apply(WindowEvent::StateChanged(w, s));
                    }
                }
                prop_assert_eq!(visited.len(), item.windows.len());
            }
        }

        /// Replaying the same events gives the same bar (the model is deterministic).
        #[test]
        fn deterministic(evs in prop::collection::vec(arb_event(), 0..60)) {
            prop_assert_eq!(run(&evs).taskbar(&[]), run(&evs).taskbar(&[]));
        }
    }
}

mod pins_and_desktops {
    use super::super::*;
    use super::{did, wid};
    use proptest::prelude::*;
    use std::collections::HashSet;

    fn app(n: &str) -> AppId {
        AppId::new(n)
    }
    fn open(l: &mut WindowList, id: u32, a: &str) {
        l.apply(WindowEvent::Opened(Window::new(wid(id), app(a))));
    }
    fn names(l: &WindowList, pins: &[AppId]) -> Vec<String> {
        l.taskbar(pins).iter().map(|i| i.app.to_string()).collect()
    }

    #[test]
    fn pins_show_idle_in_pin_order_then_running_apps() {
        let mut l = WindowList::new();
        open(&mut l, 1, "z");
        open(&mut l, 2, "b");
        let pins = [app("b"), app("a")];
        assert_eq!(names(&l, &pins), ["b", "a", "z"]);
        let bar = l.taskbar(&pins);
        assert!(bar[0].pinned && bar[1].pinned && !bar[2].pinned);
        assert!(bar[1].windows.is_empty() && bar[1].last_active.is_none());
    }

    #[test]
    fn a_duplicate_pin_shows_once() {
        let l = WindowList::new();
        assert_eq!(names(&l, &[app("a"), app("a")]), ["a"]);
    }

    #[test]
    fn clicking_an_idle_pin_launches() {
        let l = WindowList::new();
        assert_eq!(
            l.taskbar(&[app("a")])[0].click(),
            ClickAction::Launch(app("a"))
        );
    }

    #[test]
    fn an_unpinned_item_leaves_with_its_last_window() {
        let mut l = WindowList::new();
        open(&mut l, 1, "a");
        assert_eq!(names(&l, &[]), ["a"]);
        l.apply(WindowEvent::Closed(wid(1)));
        assert!(names(&l, &[]).is_empty());
        assert_eq!(names(&l, &[app("a")]), ["a"]);
    }

    #[test]
    fn a_running_pinned_app_keeps_its_pin_position() {
        let mut l = WindowList::new();
        open(&mut l, 1, "x");
        open(&mut l, 2, "a");
        assert_eq!(names(&l, &[app("a")]), ["a", "x"]);
    }

    fn desk(id: u32, pos: u32, name: &str) -> Desktop {
        Desktop {
            id: did(id),
            name: name.into(),
            position: pos,
        }
    }

    #[test]
    fn pager_orders_by_position_and_marks_the_current_and_occupied() {
        let mut ds = Desktops::new();
        ds.apply(DesktopEvent::Added(desk(7, 1, "Build")));
        ds.apply(DesktopEvent::Added(desk(3, 0, "Desk")));
        ds.apply(DesktopEvent::Current(did(3)));
        let mut l = WindowList::new();
        open(&mut l, 1, "a");
        l.apply(WindowEvent::EnteredDesktop(wid(1), did(7)));
        let p = pager(&ds, &l);
        assert_eq!(
            p.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
            ["Desk", "Build"]
        );
        assert_eq!(
            p.iter().map(|e| e.current).collect::<Vec<_>>(),
            [true, false]
        );
        assert_eq!(
            p.iter().map(|e| e.occupied).collect::<Vec<_>>(),
            [false, true]
        );
        l.apply(WindowEvent::LeftDesktop(wid(1), did(7)));
        assert!(pager(&ds, &l).iter().all(|e| !e.occupied));
    }

    #[test]
    fn a_window_on_every_desktop_does_not_fill_a_dot() {
        let mut ds = Desktops::new();
        ds.apply(DesktopEvent::Added(desk(1, 0, "One")));
        let mut l = WindowList::new();
        open(&mut l, 1, "a");
        assert!(!pager(&ds, &l)[0].occupied);
    }

    #[test]
    fn removing_or_naming_an_unknown_desktop_leaves_no_current() {
        let mut ds = Desktops::new();
        ds.apply(DesktopEvent::Added(desk(1, 0, "One")));
        ds.apply(DesktopEvent::Current(did(1)));
        assert_eq!(ds.current(), Some(did(1)));
        ds.apply(DesktopEvent::Current(did(9)));
        assert_eq!(ds.current(), None);
        ds.apply(DesktopEvent::Current(did(1)));
        ds.apply(DesktopEvent::Removed(did(1)));
        assert_eq!(ds.current(), None);
        assert!(pager(&ds, &WindowList::new()).is_empty());
    }

    fn arb_event() -> impl Strategy<Value = WindowEvent> {
        let id = (0u32..6).prop_map(|n| WindowId::new(Epoch::FIRST, n));
        let desk = (0u32..3).prop_map(|n| DesktopId::new(Epoch::FIRST, n));
        let apps = prop::sample::select(vec!["a", "b", "c"]);
        prop_oneof![
            (
                id.clone(),
                apps,
                any::<bool>(),
                any::<bool>(),
                any::<bool>()
            )
                .prop_map(|(id, a, active, min, skip)| {
                    WindowEvent::Opened(Window {
                        state: WindowState {
                            active,
                            minimized: min,
                            demands_attention: false,
                            skip_taskbar: skip,
                        },
                        ..Window::new(id, app(a))
                    })
                }),
            id.clone().prop_map(WindowEvent::Closed),
            (id.clone(), desk.clone()).prop_map(|(i, d)| WindowEvent::EnteredDesktop(i, d)),
            (id, desk).prop_map(|(i, d)| WindowEvent::LeftDesktop(i, d)),
        ]
    }

    /// What a restarted shell can know: everything the taskbar shows except which window of an
    /// app was active last (the history knows that, a snapshot cannot).
    fn visible(
        l: &WindowList,
        pins: &[AppId],
    ) -> Vec<(AppId, bool, Vec<WindowId>, Option<WindowId>, bool)> {
        l.taskbar(pins)
            .into_iter()
            .map(|i| (i.app, i.pinned, i.windows, i.focused, i.all_minimized))
            .collect()
    }

    proptest! {
        /// A list rebuilt from `snapshot()` shows the bar a list that watched the history shows.
        #[test]
        fn rebuilt_equals_watched(evs in prop::collection::vec(arb_event(), 0..60)) {
            let pins = [app("c"), app("z")];
            let mut watched = WindowList::new();
            for e in evs { watched.apply(e); }
            let mut rebuilt = WindowList::new();
            for w in watched.snapshot() { rebuilt.apply(WindowEvent::Opened(w)); }
            prop_assert_eq!(visible(&watched, &pins), visible(&rebuilt, &pins));
            prop_assert_eq!(watched.snapshot(), rebuilt.snapshot());
        }

        /// Pins come first in pin order, once each; every item names one app; an item has windows
        /// exactly when it has a last-active window.
        #[test]
        fn s5_pinned_order_stable(evs in prop::collection::vec(arb_event(), 0..60)) {
            let pins = [app("b"), app("z"), app("b")];
            let mut l = WindowList::new();
            for e in evs { l.apply(e); }
            let bar = l.taskbar(&pins);
            let apps: Vec<_> = bar.iter().map(|i| i.app.clone()).collect();
            prop_assert_eq!(apps.iter().collect::<HashSet<_>>().len(), apps.len());
            prop_assert_eq!(&apps[..2], &[app("b"), app("z")][..]);
            for (n, i) in bar.iter().enumerate() {
                prop_assert_eq!(i.pinned, n < 2);
                prop_assert_eq!(i.windows.is_empty(), i.last_active.is_none());
                prop_assert_eq!(i.windows.is_empty(), matches!(i.click(), ClickAction::Launch(_)));
            }
        }
    }
}
