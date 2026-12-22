//! Pure model of the window list, the virtual desktops and the taskbar and pager built from them.
//!
//! Core tier: no I/O, no Wayland, no GTK. An adapter ([`alder-kwin`]) translates the compositor's
//! protocol into [`WindowEvent`]s and [`DesktopEvent`]s and feeds them to a [`WindowList`] and a
//! [`Desktops`]. The UI renders [`WindowList::taskbar`] and [`pager`] and turns clicks into
//! [`TaskbarItem::click`] actions. All of it is plain data, so it is testable without a display.
//!
//! What the windows mean is decided in `alder-kernel` ([`alder_kernel::windows`]); this crate
//! interns ids, keeps titles and icon names, and hands back its own types.
//!
//! Ordering contract: an icon's place depends only on the pins and on the oldest live window of
//! its app, so a shell restarted mid-session shows what one that watched the whole history shows
//! ([`WindowList::snapshot`] and the property test `rebuilt_equals_watched`).
//!
//! Handles ([`WindowId`], [`DesktopId`]) are issued by the adapter for one compositor connection
//! and carry its [`Epoch`]; they mean nothing after it ends. The shell process exits and is
//! restarted when the connection is lost, so no handle outlives its connection.

use std::collections::{BTreeMap, BTreeSet};

use alder_kernel::windows::{self, AppKey, Click, DesktopKey, Event, WindowKey};

pub mod calc;
pub mod calendar;
pub mod desk;
pub mod jump;
pub mod launcher;
pub mod live;
pub mod notify;
pub mod preview;
pub mod progress;
pub mod quick;
pub mod screenshot;
pub mod tray;

pub use alder_domain::{AppId, DesktopId, Epoch, OutputId, WindowId};
/// The window states the taskbar cares about.
pub use alder_kernel::windows::State as WindowState;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
    pub id: WindowId,
    pub app: AppId,
    pub title: String,
    /// The icon name the compositor reports; a fallback when the app's desktop file has none.
    pub icon: Option<String>,
    pub state: WindowState,
    /// The desktops the window is on. Empty means every desktop.
    pub desktops: BTreeSet<DesktopId>,
}

impl Window {
    /// A window with no title, icon or state yet, on every desktop.
    pub fn new(id: WindowId, app: AppId) -> Self {
        Self {
            id,
            app,
            title: String::new(),
            icon: None,
            state: WindowState::default(),
            desktops: BTreeSet::new(),
        }
    }
}

/// What the compositor tells us about windows. Events for an unknown window are ignored, as the
/// protocol allows them to race with `Closed`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WindowEvent {
    Opened(Window),
    Closed(WindowId),
    TitleChanged(WindowId, String),
    AppChanged(WindowId, AppId),
    IconChanged(WindowId, Option<String>),
    StateChanged(WindowId, WindowState),
    EnteredDesktop(WindowId, DesktopId),
    LeftDesktop(WindowId, DesktopId),
}

/// The live set of windows. It decides nothing: it interns what the kernel's
/// [`windows`](alder_kernel::windows) functions decide over, and keeps the text they never read.
#[derive(Clone, Debug, Default)]
pub struct WindowList {
    model: windows::Model,
    /// The title and icon name of each window in the model.
    text: BTreeMap<WindowId, Text>,
    /// The app of each key a window of the model holds.
    apps: BTreeMap<AppKey, AppId>,
}

#[derive(Clone, Debug, Default)]
struct Text {
    title: String,
    icon: Option<String>,
}

fn window_key(id: WindowId) -> WindowKey {
    WindowKey {
        epoch: id.epoch().get(),
        raw: id.raw(),
    }
}

fn window_id(key: WindowKey) -> WindowId {
    WindowId::new(Epoch::new(key.epoch), key.raw)
}

fn desktop_key(id: DesktopId) -> DesktopKey {
    DesktopKey {
        epoch: id.epoch().get(),
        raw: id.raw(),
    }
}

fn desktop_id(key: DesktopKey) -> DesktopId {
    DesktopId::new(Epoch::new(key.epoch), key.raw)
}

/// The key `app` has in `apps` or in `more`; a new one is entered into `more`.
fn key_for(
    app: &AppId,
    apps: &BTreeMap<AppKey, AppId>,
    more: &mut BTreeMap<AppKey, AppId>,
) -> AppKey {
    if let Some((key, _)) = apps.iter().chain(more.iter()).find(|(_, a)| *a == app) {
        return *key;
    }
    // The smallest free key. There are never 2^32 apps, so the fallback is not reached.
    let key = (0..=u32::MAX)
        .map(AppKey)
        .find(|k| !apps.contains_key(k) && !more.contains_key(k))
        .unwrap_or(AppKey(u32::MAX));
    more.insert(key, app.clone());
    key
}

impl WindowList {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.model.len()
    }
    pub fn is_empty(&self) -> bool {
        self.model.is_empty()
    }
    pub fn get(&self, id: WindowId) -> Option<Window> {
        self.model.get(window_key(id)).map(|w| self.window(w))
    }

    /// The live windows in the order they opened: replaying them as `Opened` events into an empty
    /// list rebuilds a list that shows the same taskbar (what a restarted shell does).
    pub fn snapshot(&self) -> Vec<Window> {
        windows::snapshot(&self.model)
            .iter()
            .map(|w| self.window(w))
            .collect()
    }

    fn window(&self, w: &windows::Window) -> Window {
        let id = window_id(w.id);
        let text = self.text.get(&id).cloned().unwrap_or_default();
        Window {
            id,
            app: self
                .apps
                .get(&w.app)
                .cloned()
                .unwrap_or_else(AppId::unknown),
            title: text.title,
            icon: text.icon,
            state: w.state,
            desktops: w.desktops.iter().copied().map(desktop_id).collect(),
        }
    }

    fn intern(&mut self, app: &AppId) -> AppKey {
        let mut more = BTreeMap::new();
        let key = key_for(app, &self.apps, &mut more);
        self.apps.append(&mut more);
        key
    }

    pub fn apply(&mut self, ev: WindowEvent) {
        let event = match ev {
            WindowEvent::Opened(w) => {
                let app = self.intern(&w.app);
                let has_icon = w.icon.is_some();
                self.text.insert(
                    w.id,
                    Text {
                        title: w.title,
                        icon: w.icon,
                    },
                );
                Event::Opened(windows::Window {
                    id: window_key(w.id),
                    app,
                    has_icon,
                    state: w.state,
                    desktops: w.desktops.into_iter().map(desktop_key).collect(),
                })
            }
            WindowEvent::Closed(id) => {
                self.text.remove(&id);
                Event::Closed(window_key(id))
            }
            WindowEvent::TitleChanged(id, title) => {
                if let Some(text) = self.text.get_mut(&id) {
                    text.title = title;
                }
                return;
            }
            WindowEvent::AppChanged(id, app) => {
                Event::AppChanged(window_key(id), self.intern(&app))
            }
            WindowEvent::IconChanged(id, icon) => {
                let has_icon = icon.is_some();
                if let Some(text) = self.text.get_mut(&id) {
                    text.icon = icon;
                }
                Event::IconChanged(window_key(id), has_icon)
            }
            WindowEvent::StateChanged(id, state) => Event::StateChanged(window_key(id), state),
            WindowEvent::EnteredDesktop(id, d) => {
                Event::EnteredDesktop(window_key(id), desktop_key(d))
            }
            WindowEvent::LeftDesktop(id, d) => Event::LeftDesktop(window_key(id), desktop_key(d)),
        };
        windows::apply(&mut self.model, event);
        // Forget the apps no window holds, so the table is no larger than the window list.
        let model = &self.model;
        self.apps.retain(|key, _| model.uses(*key));
    }

    /// The taskbar, as [`windows::view`] decides it: pins first, then the running apps.
    pub fn taskbar(&self, pins: &[AppId]) -> Vec<TaskbarItem> {
        // Keys for pinned apps with no window, for this view only.
        let mut idle = BTreeMap::new();
        let keys: Vec<AppKey> = pins
            .iter()
            .map(|pin| key_for(pin, &self.apps, &mut idle))
            .collect();
        windows::view(&self.model, &keys)
            .into_iter()
            .map(|item| TaskbarItem {
                app: self
                    .apps
                    .get(&item.app)
                    .or_else(|| idle.get(&item.app))
                    .cloned()
                    .unwrap_or_else(AppId::unknown),
                pinned: item.pinned,
                icon: item
                    .icon_from
                    .and_then(|w| self.text.get(&window_id(w)))
                    .and_then(|t| t.icon.clone()),
                windows: item.windows.into_iter().map(window_id).collect(),
                focused: item.focused.map(window_id),
                last_active: item.last_active.map(window_id),
                attention: item.attention,
                all_minimized: item.all_minimized,
            })
            .collect()
    }
}

/// One icon on the bar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskbarItem {
    pub app: AppId,
    /// Listed because the user pinned it, whether or not it is running.
    pub pinned: bool,
    pub icon: Option<String>,
    /// All windows of the app, oldest first. Empty for a pinned app that is not running.
    pub windows: Vec<WindowId>,
    /// The window of this app that has focus, if one does.
    pub focused: Option<WindowId>,
    /// The app's most recently active window. `None` exactly when `windows` is empty.
    pub last_active: Option<WindowId>,
    pub attention: bool,
    pub all_minimized: bool,
}

/// What a click on an icon asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClickAction {
    /// The app has no window: start it.
    Launch(AppId),
    /// Raise, un-minimise and focus.
    Activate(WindowId),
    /// The only window of the app already has focus: get it out of the way.
    Minimize(WindowId),
}

impl TaskbarItem {
    /// One mark per window, three at most.
    pub fn running_marks(&self) -> usize {
        windows::marks(self.windows.len())
    }

    /// What a click asks for, as [`windows::click`] decides it.
    pub fn click(&self) -> ClickAction {
        let keys: Vec<WindowKey> = self.windows.iter().copied().map(window_key).collect();
        match windows::click(
            &keys,
            self.focused.map(window_key),
            self.last_active.map(window_key),
        ) {
            Click::Launch => ClickAction::Launch(self.app.clone()),
            Click::Activate(w) => ClickAction::Activate(window_id(w)),
            Click::Minimize(w) => ClickAction::Minimize(window_id(w)),
        }
    }
}

/// A virtual desktop (workspace).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Desktop {
    pub id: DesktopId,
    pub name: String,
    /// Where the compositor places it; the pager shows desktops in this order.
    pub position: u32,
}

/// What the compositor tells us about desktops.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DesktopEvent {
    Added(Desktop),
    Removed(DesktopId),
    Renamed(DesktopId, String),
    Moved(DesktopId, u32),
    /// The desktop that is now showing.
    Current(DesktopId),
}

/// The live set of desktops and which one is showing.
#[derive(Clone, Debug, Default)]
pub struct Desktops {
    all: BTreeMap<DesktopId, Desktop>,
    current: Option<DesktopId>,
}

impl Desktops {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn apply(&mut self, ev: DesktopEvent) {
        match ev {
            DesktopEvent::Added(d) => {
                self.all.insert(d.id, d);
            }
            DesktopEvent::Removed(id) => {
                self.all.remove(&id);
                if self.current == Some(id) {
                    self.current = None;
                }
            }
            DesktopEvent::Renamed(id, name) => {
                if let Some(d) = self.all.get_mut(&id) {
                    d.name = name;
                }
            }
            DesktopEvent::Moved(id, position) => {
                if let Some(d) = self.all.get_mut(&id) {
                    d.position = position;
                }
            }
            // Naming a desktop we do not know means the one we knew is no longer showing.
            DesktopEvent::Current(id) => {
                self.current = self.all.contains_key(&id).then_some(id);
            }
        }
    }

    pub fn current(&self) -> Option<DesktopId> {
        self.current
    }

    /// In the compositor's order.
    pub fn ordered(&self) -> Vec<&Desktop> {
        let mut v: Vec<&Desktop> = self.all.values().collect();
        v.sort_by_key(|d| (d.position, d.id));
        v
    }
}

/// One desktop in the pager: the current one is named, the others are dots.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PagerEntry {
    pub id: DesktopId,
    pub name: String,
    pub current: bool,
    /// Some listed window is on this desktop (a filled dot); otherwise a ring. A window on every
    /// desktop does not count.
    pub occupied: bool,
}

/// What the pager shows. Windows that ask not to be listed do not make a desktop occupied.
pub fn pager(desktops: &Desktops, list: &WindowList) -> Vec<PagerEntry> {
    desktops
        .ordered()
        .into_iter()
        .map(|d| PagerEntry {
            id: d.id,
            name: d.name.clone(),
            current: desktops.current == Some(d.id),
            occupied: windows::occupied(&list.model, desktop_key(d.id)),
        })
        .collect()
}

#[cfg(test)]
mod reference;
#[cfg(test)]
mod tests;
