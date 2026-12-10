//! Compositor-agnostic model of what the Alder taskbar shows.
//!
//! The shell never talks to a compositor here. A protocol adapter (Wayland
//! foreign-toplevel, the compositor's own IPC, ...) translates whatever it
//! hears into [`CompositorEvent`]s and feeds them to [`TaskbarModel::apply`]; the
//! UI renders [`TaskbarModel::view`] and turns clicks into [`TaskbarModel::activate`]
//! actions. Everything is plain data, so all of it is testable without a display.
//!
//! Ordering contract: windows are kept in the order the compositor created them
//! (the order of a [`CompositorEvent::Snapshot`], or of arrival for
//! [`CompositorEvent::WindowOpened`]). Running-but-unpinned apps appear in the
//! order of their oldest *live* window. That makes the view a pure function of the
//! live window list, so a shell restarted mid-session shows exactly what a shell
//! that watched the whole history shows.

use std::collections::HashSet;

/// Desktop-file id of an application, e.g. `org.alder.Files`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AppId(pub String);

impl AppId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
}

/// Opaque, compositor-issued window identifier. Only valid within one connection:
/// after [`CompositorEvent::Reset`] every old handle is meaningless.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WindowHandle(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WorkspaceId(pub u32);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    pub handle: WindowHandle,
    pub app: AppId,
    pub title: String,
    pub workspace: WorkspaceId,
    /// Compositor's claim inside events. The model keeps focus as a single
    /// `Option<WindowHandle>`, so at most one window is ever focused.
    pub focused: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompositorEvent {
    /// The complete live window list in creation order; replaces everything known.
    Snapshot(Vec<Window>),
    WindowOpened(Window),
    WindowClosed(WindowHandle),
    /// Only the `Some` fields change.
    WindowChanged {
        handle: WindowHandle,
        title: Option<String>,
        workspace: Option<WorkspaceId>,
    },
    /// `None`: no window has focus (desktop, launcher, lock screen).
    FocusChanged(Option<WindowHandle>),
    WorkspaceChanged(WorkspaceId),
    /// The compositor connection was lost. All old handles are invalid and nothing
    /// is known to be running until the next `Snapshot`.
    Reset,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemState {
    Idle,
    Running,
    Focused,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskbarItem {
    pub app: AppId,
    pub pinned: bool,
    pub state: ItemState,
    /// Live windows of this app, oldest first.
    pub windows: Vec<WindowHandle>,
}

/// What a click on a taskbar item should do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Launch(AppId),
    Focus(WindowHandle),
    ShowWindowList(Vec<WindowHandle>),
    Minimize(WindowHandle),
}

#[derive(Debug, Clone, Default)]
pub struct TaskbarModel {
    pub pins: Vec<AppId>,
    windows: Vec<Window>,
    focused: Option<WindowHandle>,
    workspace: Option<WorkspaceId>,
    epoch: u64,
}

impl TaskbarModel {
    pub fn new(pins: Vec<AppId>) -> Self {
        Self {
            pins,
            ..Self::default()
        }
    }

    /// Increments on every `Reset`, so UI code can discard actions computed
    /// against handles of an earlier connection.
    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    pub fn current_workspace(&self) -> Option<WorkspaceId> {
        self.workspace
    }

    pub fn windows(&self) -> &[Window] {
        &self.windows
    }

    pub fn focused_window(&self) -> Option<WindowHandle> {
        self.focused
    }

    pub fn is_live(&self, handle: WindowHandle) -> bool {
        self.windows.iter().any(|w| w.handle == handle)
    }

    pub fn pin(&mut self, app: AppId) {
        if !self.pins.contains(&app) {
            self.pins.push(app);
        }
    }

    pub fn unpin(&mut self, app: &AppId) {
        self.pins.retain(|p| p != app);
    }

    pub fn apply(&mut self, event: CompositorEvent) {
        self.apply_event(event);
        // Keep the per-window flag a pure mirror of `focused`, so `windows()` never lies.
        for w in &mut self.windows {
            w.focused = self.focused == Some(w.handle);
        }
    }

    fn apply_event(&mut self, event: CompositorEvent) {
        match event {
            CompositorEvent::Snapshot(windows) => {
                self.windows.clear();
                self.focused = None;
                for window in windows {
                    self.upsert(window);
                }
            }
            CompositorEvent::WindowOpened(window) => self.upsert(window),
            CompositorEvent::WindowClosed(handle) => {
                self.windows.retain(|w| w.handle != handle);
                if self.focused == Some(handle) {
                    self.focused = None;
                }
            }
            CompositorEvent::WindowChanged {
                handle,
                title,
                workspace,
            } => {
                // A change for a window we never saw (or already dropped) is a race, not an error.
                if let Some(w) = self.windows.iter_mut().find(|w| w.handle == handle) {
                    if let Some(title) = title {
                        w.title = title;
                    }
                    if let Some(workspace) = workspace {
                        w.workspace = workspace;
                    }
                }
            }
            // Naming an unknown window still means "the old holder lost focus", so
            // clear rather than keep a stale highlight.
            CompositorEvent::FocusChanged(handle) => {
                self.focused = handle.filter(|h| self.is_live(*h));
            }
            CompositorEvent::WorkspaceChanged(ws) => self.workspace = Some(ws),
            CompositorEvent::Reset => {
                self.windows.clear();
                self.focused = None;
                self.epoch += 1;
            }
        }
    }

    /// Inserts a window, or updates it in place (keeping its position) if the handle is known.
    fn upsert(&mut self, window: Window) {
        if window.focused {
            self.focused = Some(window.handle);
        } else if self.focused == Some(window.handle) {
            self.focused = None;
        }
        match self.windows.iter_mut().find(|w| w.handle == window.handle) {
            Some(existing) => *existing = window,
            None => self.windows.push(window),
        }
    }

    fn handles_of(&self, app: &AppId) -> Vec<WindowHandle> {
        self.windows
            .iter()
            .filter(|w| &w.app == app)
            .map(|w| w.handle)
            .collect()
    }

    fn item(&self, app: &AppId, pinned: bool) -> TaskbarItem {
        let windows = self.handles_of(app);
        let state = match (windows.is_empty(), self.focused) {
            (true, _) => ItemState::Idle,
            (false, Some(f)) if windows.contains(&f) => ItemState::Focused,
            (false, _) => ItemState::Running,
        };
        TaskbarItem {
            app: app.clone(),
            pinned,
            state,
            windows,
        }
    }

    /// Pinned apps in pin order, then running unpinned apps by oldest live window.
    pub fn view(&self) -> Vec<TaskbarItem> {
        let mut seen: HashSet<&AppId> = HashSet::new();
        let mut items: Vec<TaskbarItem> = self
            .pins
            .iter()
            .filter(|app| seen.insert(app))
            .map(|app| self.item(app, true))
            .collect();
        for window in &self.windows {
            if seen.insert(&window.app) {
                items.push(self.item(&window.app, false));
            }
        }
        items
    }

    pub fn activate(&self, app: &AppId) -> Action {
        let handles = self.handles_of(app);
        match handles.as_slice() {
            [] => Action::Launch(app.clone()),
            [only] if self.focused == Some(*only) => Action::Minimize(*only),
            [only] => Action::Focus(*only),
            _ => Action::ShowWindowList(handles),
        }
    }
}

#[cfg(test)]
mod tests;
