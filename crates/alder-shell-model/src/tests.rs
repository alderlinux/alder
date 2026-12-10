use super::*;
use proptest::prelude::*;

fn app(n: &str) -> AppId {
    AppId::new(n)
}

fn win(handle: u64, a: &str, ws: u32, focused: bool) -> Window {
    Window {
        handle: WindowHandle(handle),
        app: app(a),
        title: format!("{a} #{handle}"),
        workspace: WorkspaceId(ws),
        focused,
    }
}

fn h(n: u64) -> WindowHandle {
    WindowHandle(n)
}

fn model() -> TaskbarModel {
    TaskbarModel::new(vec![app("files"), app("web"), app("terminal")])
}

fn names(m: &TaskbarModel) -> Vec<(String, ItemState)> {
    m.view().into_iter().map(|i| (i.app.0, i.state)).collect()
}

#[test]
fn pins_show_idle_in_pin_order() {
    let m = model();
    assert_eq!(
        names(&m),
        vec![
            ("files".into(), ItemState::Idle),
            ("web".into(), ItemState::Idle),
            ("terminal".into(), ItemState::Idle)
        ]
    );
    assert!(m.view().iter().all(|i| i.pinned && i.windows.is_empty()));
}

#[test]
fn running_unpinned_apps_follow_pins_in_first_seen_order() {
    let mut m = model();
    m.apply(CompositorEvent::WindowOpened(win(1, "zed", 0, false)));
    m.apply(CompositorEvent::WindowOpened(win(2, "web", 0, false)));
    m.apply(CompositorEvent::WindowOpened(win(3, "audacity", 0, false)));
    let order: Vec<_> = m.view().into_iter().map(|i| i.app.0).collect();
    assert_eq!(order, ["files", "web", "terminal", "zed", "audacity"]);
    let view = m.view();
    assert_eq!(view[1].state, ItemState::Running);
    assert!(!view[3].pinned);
}

#[test]
fn focus_comes_only_from_the_compositor() {
    let mut m = model();
    m.apply(CompositorEvent::WindowOpened(win(1, "web", 0, false)));
    // Opening a window does not imply focus; the compositor must say so.
    assert_eq!(m.view()[1].state, ItemState::Running);
    m.apply(CompositorEvent::FocusChanged(Some(h(1))));
    assert_eq!(m.view()[1].state, ItemState::Focused);
    m.apply(CompositorEvent::FocusChanged(None));
    assert_eq!(m.view()[1].state, ItemState::Running);
}

#[test]
fn only_one_app_is_focused_when_focus_moves() {
    let mut m = model();
    m.apply(CompositorEvent::Snapshot(vec![
        win(1, "web", 0, true),
        win(2, "files", 0, false),
    ]));
    m.apply(CompositorEvent::FocusChanged(Some(h(2))));
    let focused: Vec<_> = m
        .view()
        .into_iter()
        .filter(|i| i.state == ItemState::Focused)
        .map(|i| i.app.0)
        .collect();
    assert_eq!(focused, ["files"]);
}

#[test]
fn closing_the_focused_window_clears_focus() {
    let mut m = model();
    m.apply(CompositorEvent::Snapshot(vec![win(1, "web", 0, true)]));
    m.apply(CompositorEvent::WindowClosed(h(1)));
    assert_eq!(m.focused_window(), None);
    assert_eq!(m.view()[1].state, ItemState::Idle);
}

#[test]
fn unpinned_item_disappears_when_its_last_window_closes() {
    let mut m = model();
    m.apply(CompositorEvent::WindowOpened(win(1, "zed", 0, false)));
    m.apply(CompositorEvent::WindowOpened(win(2, "zed", 0, false)));
    m.apply(CompositorEvent::WindowClosed(h(1)));
    assert_eq!(m.view().last().unwrap().windows, vec![h(2)]);
    m.apply(CompositorEvent::WindowClosed(h(2)));
    assert_eq!(m.view().len(), 3);
}

#[test]
fn window_changed_updates_fields_and_ignores_unknown_handles() {
    let mut m = model();
    m.apply(CompositorEvent::WindowOpened(win(1, "web", 0, false)));
    m.apply(CompositorEvent::WindowChanged {
        handle: h(1),
        title: Some("Docs".into()),
        workspace: None,
    });
    m.apply(CompositorEvent::WindowChanged {
        handle: h(1),
        title: None,
        workspace: Some(WorkspaceId(2)),
    });
    m.apply(CompositorEvent::WindowChanged {
        handle: h(99),
        title: Some("x".into()),
        workspace: None,
    });
    assert_eq!(m.windows().len(), 1);
    assert_eq!(m.windows()[0].title, "Docs");
    assert_eq!(m.windows()[0].workspace, WorkspaceId(2));
}

#[test]
fn reopening_a_known_handle_updates_in_place() {
    let mut m = model();
    m.apply(CompositorEvent::Snapshot(vec![
        win(1, "zed", 0, false),
        win(2, "web", 0, false),
    ]));
    m.apply(CompositorEvent::WindowOpened(win(1, "zed", 3, true)));
    assert_eq!(m.windows().len(), 2);
    assert_eq!(m.windows()[0].workspace, WorkspaceId(3));
    assert_eq!(m.focused_window(), Some(h(1)));
}

#[test]
fn focus_naming_an_unknown_handle_clears_stale_focus() {
    let mut m = model();
    m.apply(CompositorEvent::Snapshot(vec![win(1, "web", 0, true)]));
    m.apply(CompositorEvent::FocusChanged(Some(h(42))));
    assert_eq!(m.focused_window(), None);
    assert_eq!(m.view()[1].state, ItemState::Running);
    // The matching Opened arriving late restores the truth.
    m.apply(CompositorEvent::WindowOpened(win(42, "files", 0, true)));
    assert_eq!(m.view()[0].state, ItemState::Focused);
}

#[test]
fn reset_invalidates_all_handles() {
    let mut m = model();
    m.apply(CompositorEvent::Snapshot(vec![
        win(1, "web", 0, true),
        win(2, "zed", 0, false),
    ]));
    let before = m.epoch();
    m.apply(CompositorEvent::Reset);
    assert_eq!(m.epoch(), before + 1);
    assert!(m.windows().is_empty());
    assert!(
        m.view()
            .iter()
            .all(|i| i.state == ItemState::Idle && i.windows.is_empty())
    );
    assert_eq!(m.view().len(), 3, "unpinned apps vanish, pins stay");
    // Stale events from the dead connection must not resurrect anything.
    m.apply(CompositorEvent::FocusChanged(Some(h(1))));
    m.apply(CompositorEvent::WindowClosed(h(2)));
    m.apply(CompositorEvent::WindowChanged {
        handle: h(1),
        title: Some("x".into()),
        workspace: None,
    });
    assert!(m.windows().is_empty());
    assert_eq!(m.focused_window(), None);
    assert!(!m.is_live(h(1)));
    // After reconnecting the compositor may reuse handle numbers for different windows.
    m.apply(CompositorEvent::Snapshot(vec![win(1, "files", 0, true)]));
    assert_eq!(m.view()[0].state, ItemState::Focused);
    assert_eq!(m.view()[1].state, ItemState::Idle);
}

#[test]
fn activate_picks_the_right_action() {
    let mut m = model();
    assert_eq!(m.activate(&app("web")), Action::Launch(app("web")));
    m.apply(CompositorEvent::Snapshot(vec![
        win(1, "web", 0, false),
        win(2, "files", 0, false),
        win(3, "files", 1, false),
    ]));
    assert_eq!(m.activate(&app("web")), Action::Focus(h(1)));
    m.apply(CompositorEvent::FocusChanged(Some(h(1))));
    assert_eq!(m.activate(&app("web")), Action::Minimize(h(1)));
    assert_eq!(
        m.activate(&app("files")),
        Action::ShowWindowList(vec![h(2), h(3)])
    );
    // Several windows, one focused: still a list, never "minimize".
    m.apply(CompositorEvent::FocusChanged(Some(h(3))));
    assert_eq!(
        m.activate(&app("files")),
        Action::ShowWindowList(vec![h(2), h(3)])
    );
    assert_eq!(
        m.activate(&app("terminal")),
        Action::Launch(app("terminal"))
    );
}

#[test]
fn pin_and_unpin() {
    let mut m = model();
    m.apply(CompositorEvent::WindowOpened(win(1, "zed", 0, false)));
    m.pin(app("zed"));
    m.pin(app("zed"));
    assert_eq!(m.view().iter().filter(|i| i.app == app("zed")).count(), 1);
    assert!(m.view()[3].pinned);
    m.unpin(&app("zed"));
    assert!(!m.view()[3].pinned);
}

#[test]
fn duplicate_pins_are_shown_once() {
    let m = TaskbarModel::new(vec![app("a"), app("a")]);
    assert_eq!(m.view().len(), 1);
}

// ---- property: observing history == rebuilding from live state ----

/// An abstract compositor action. Indices are reduced modulo the live window count,
/// so every generated sequence is valid by construction.
#[derive(Debug, Clone)]
enum Op {
    Open { app: usize, ws: u32, focus: bool },
    Close(usize),
    Retitle(usize, u8),
    Move(usize, u32),
    Focus(Option<usize>),
    Workspace(u32),
    Resync,
    Reset,
}

fn op_strategy() -> impl Strategy<Value = Op> {
    prop_oneof![
        4 => (0..6usize, 0..3u32, any::<bool>()).prop_map(|(app, ws, focus)| Op::Open { app, ws, focus }),
        3 => any::<usize>().prop_map(Op::Close),
        1 => (any::<usize>(), any::<u8>()).prop_map(|(i, t)| Op::Retitle(i, t)),
        1 => (any::<usize>(), 0..3u32).prop_map(|(i, w)| Op::Move(i, w)),
        3 => proptest::option::of(any::<usize>()).prop_map(Op::Focus),
        1 => (0..3u32).prop_map(Op::Workspace),
        1 => Just(Op::Resync),
        1 => Just(Op::Reset),
    ]
}

/// Plays the role of the compositor: owns the ground truth and emits the events a
/// real one would. The shell model under test only ever sees the events.
#[derive(Default)]
struct FakeCompositor {
    windows: Vec<Window>,
    next: u64,
}

impl FakeCompositor {
    fn step(&mut self, op: &Op) -> CompositorEvent {
        let pick = |len: usize, i: usize| (len > 0).then(|| i % len);
        match *op {
            Op::Open { app, ws, focus } => {
                let handle = self.next;
                self.next += 1;
                let w = win(handle, &format!("app{app}"), ws, focus);
                if focus {
                    self.windows.iter_mut().for_each(|w| w.focused = false);
                }
                self.windows.push(w.clone());
                CompositorEvent::WindowOpened(w)
            }
            Op::Close(i) => match pick(self.windows.len(), i) {
                Some(i) => CompositorEvent::WindowClosed(self.windows.remove(i).handle),
                None => CompositorEvent::WindowClosed(h(u64::MAX)),
            },
            Op::Retitle(i, t) => match pick(self.windows.len(), i) {
                Some(i) => {
                    let w = &mut self.windows[i];
                    w.title = format!("title {t}");
                    CompositorEvent::WindowChanged {
                        handle: w.handle,
                        title: Some(w.title.clone()),
                        workspace: None,
                    }
                }
                None => CompositorEvent::WorkspaceChanged(WorkspaceId(0)),
            },
            Op::Move(i, ws) => match pick(self.windows.len(), i) {
                Some(i) => {
                    let w = &mut self.windows[i];
                    w.workspace = WorkspaceId(ws);
                    CompositorEvent::WindowChanged {
                        handle: w.handle,
                        title: None,
                        workspace: Some(w.workspace),
                    }
                }
                None => CompositorEvent::WorkspaceChanged(WorkspaceId(0)),
            },
            Op::Focus(target) => {
                let target = target.and_then(|i| pick(self.windows.len(), i));
                for (n, w) in self.windows.iter_mut().enumerate() {
                    w.focused = Some(n) == target;
                }
                CompositorEvent::FocusChanged(target.map(|i| self.windows[i].handle))
            }
            Op::Workspace(ws) => CompositorEvent::WorkspaceChanged(WorkspaceId(ws)),
            Op::Resync => CompositorEvent::Snapshot(self.windows.clone()),
            Op::Reset => {
                self.windows.clear();
                CompositorEvent::Reset
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn replayed_history_equals_rebuild_from_snapshot(ops in proptest::collection::vec(op_strategy(), 0..80)) {
        let pins = vec![app("app1"), app("app4"), app("pinned-never-run")];
        let mut observed = TaskbarModel::new(pins.clone());
        let mut compositor = FakeCompositor::default();
        for op in &ops {
            observed.apply(compositor.step(op));
        }

        // "Restart the shell": a fresh model that only learns the live state.
        let mut restarted = TaskbarModel::new(pins);
        restarted.apply(CompositorEvent::Snapshot(compositor.windows.clone()));

        prop_assert_eq!(observed.view(), restarted.view());
        prop_assert_eq!(observed.windows(), restarted.windows());
        prop_assert_eq!(observed.focused_window(), restarted.focused_window());
    }

    #[test]
    fn view_invariants_hold(ops in proptest::collection::vec(op_strategy(), 0..80)) {
        let pins = vec![app("app2"), app("app0")];
        let mut m = TaskbarModel::new(pins.clone());
        let mut compositor = FakeCompositor::default();
        for op in &ops {
            m.apply(compositor.step(op));
        }
        let view = m.view();
        // Pins lead, in pin order.
        prop_assert_eq!(view.iter().take(2).map(|i| i.app.clone()).collect::<Vec<_>>(), pins);
        prop_assert!(view.iter().take(2).all(|i| i.pinned));
        prop_assert!(view.iter().skip(2).all(|i| !i.pinned && !i.windows.is_empty()));
        // At most one focused item, and only if the compositor says so.
        let focused = view.iter().filter(|i| i.state == ItemState::Focused).count();
        prop_assert_eq!(focused, usize::from(compositor.windows.iter().any(|w| w.focused)));
        // Every live window is shown exactly once.
        let mut shown: Vec<_> = view.iter().flat_map(|i| i.windows.iter().copied()).collect();
        let mut live: Vec<_> = compositor.windows.iter().map(|w| w.handle).collect();
        shown.sort();
        live.sort();
        prop_assert_eq!(shown, live);
    }
}
