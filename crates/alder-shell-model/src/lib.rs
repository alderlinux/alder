//! Pure model of the window list, the virtual desktops and the taskbar and pager built from them.
//!
//! Core tier: no I/O, no Wayland, no GTK. An adapter ([`alder-kwin`]) translates the compositor's
//! protocol into [`WindowEvent`]s and [`DesktopEvent`]s and feeds them to a [`WindowList`] and a
//! [`Desktops`]. The UI renders [`WindowList::taskbar`] and [`pager`] and turns clicks into
//! [`TaskbarItem::click`] actions. All of it is plain data, so it is testable without a display.
//!
//! Ordering contract: an icon's place depends only on the pins and on the oldest live window of
//! its app, so a shell restarted mid-session shows what one that watched the whole history shows
//! ([`WindowList::snapshot`] and the property test `rebuilt_equals_watched`).
//!
//! Handles ([`WindowId`], [`DesktopId`]) are issued by the adapter for one compositor connection
//! and mean nothing after it ends. The shell process exits and is restarted when the connection
//! is lost, so no handle outlives its connection.

use std::collections::{BTreeMap, BTreeSet};

pub mod calendar;
pub mod launcher;
pub mod notify;
pub mod preview;
pub mod quick;
pub mod tray;
use std::fmt;

/// Identity of one toplevel window, as the adapter names it for the lifetime of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WindowId(pub u32);

impl fmt::Display for WindowId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "w{}", self.0)
    }
}

/// Identity of one virtual desktop (a workspace), as the adapter names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DesktopId(pub u32);

impl fmt::Display for DesktopId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "d{}", self.0)
    }
}

/// Identity of an application: the desktop-file id without its `.desktop` suffix
/// (`org.kde.konsole`). Windows with the same `AppId` share one taskbar icon.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AppId(String);

impl AppId {
    /// Normalise what a client reports: trim, drop a trailing `.desktop`. An empty id becomes
    /// [`AppId::unknown`].
    pub fn new(raw: &str) -> Self {
        let t = raw.trim();
        let t = t.strip_suffix(".desktop").unwrap_or(t);
        if t.is_empty() {
            Self::unknown()
        } else {
            AppId(t.to_owned())
        }
    }
    /// Windows that report no application id.
    pub fn unknown() -> Self {
        AppId(String::from("(unknown)"))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for AppId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The window states the taskbar cares about.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WindowState {
    pub active: bool,
    pub minimized: bool,
    pub demands_attention: bool,
    /// The window asks not to be listed (panels, docks, popups).
    pub skip_taskbar: bool,
}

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

#[derive(Clone, Debug)]
struct Entry {
    window: Window,
    /// Order of first appearance: gives icons a stable order.
    opened_seq: u64,
    /// Last time the window was active (0 = never): picks "the app's last window".
    active_seq: u64,
}

/// The live set of windows.
#[derive(Clone, Debug, Default)]
pub struct WindowList {
    entries: BTreeMap<WindowId, Entry>,
    clock: u64,
}

impl WindowList {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    pub fn get(&self, id: WindowId) -> Option<&Window> {
        self.entries.get(&id).map(|e| &e.window)
    }

    /// The live windows in the order they opened: replaying them as `Opened` events into an empty
    /// list rebuilds a list that shows the same taskbar (what a restarted shell does).
    pub fn snapshot(&self) -> Vec<Window> {
        let mut es: Vec<&Entry> = self.entries.values().collect();
        es.sort_by_key(|e| e.opened_seq);
        es.into_iter().map(|e| e.window.clone()).collect()
    }

    pub fn apply(&mut self, ev: WindowEvent) {
        match ev {
            WindowEvent::Opened(w) => {
                self.clock = self.clock.saturating_add(1); // a u64 clock never wraps in practice
                let active_seq = if w.state.active { self.clock } else { 0 };
                let opened_seq = self.clock;
                let id = w.id;
                if w.state.active {
                    self.demote_others(id);
                }
                match self.entries.get_mut(&id) {
                    // A repeated Opened is treated as a refresh and keeps its place.
                    Some(e) => {
                        e.window = w;
                        if active_seq != 0 {
                            e.active_seq = active_seq;
                        }
                    }
                    None => {
                        self.entries.insert(
                            id,
                            Entry {
                                window: w,
                                opened_seq,
                                active_seq,
                            },
                        );
                    }
                }
            }
            WindowEvent::Closed(id) => {
                self.entries.remove(&id);
            }
            WindowEvent::TitleChanged(id, t) => self.with(id, |w| w.title = t),
            WindowEvent::AppChanged(id, a) => self.with(id, |w| w.app = a),
            WindowEvent::IconChanged(id, i) => self.with(id, |w| w.icon = i),
            WindowEvent::EnteredDesktop(id, d) => self.with(id, |w| {
                w.desktops.insert(d);
            }),
            WindowEvent::LeftDesktop(id, d) => self.with(id, |w| {
                w.desktops.remove(&d);
            }),
            WindowEvent::StateChanged(id, s) => {
                if !self.entries.contains_key(&id) {
                    return;
                }
                if s.active {
                    self.clock = self.clock.saturating_add(1); // a u64 clock never wraps in practice
                    self.demote_others(id);
                    if let Some(e) = self.entries.get_mut(&id) {
                        e.active_seq = self.clock;
                    }
                }
                self.with(id, |w| w.state = s);
            }
        }
    }

    /// The compositor has one active window; keep the model consistent even if an event is late.
    fn demote_others(&mut self, keep: WindowId) {
        for (id, e) in self.entries.iter_mut() {
            if *id != keep {
                e.window.state.active = false;
            }
        }
    }

    fn with(&mut self, id: WindowId, f: impl FnOnce(&mut Window)) {
        if let Some(e) = self.entries.get_mut(&id) {
            f(&mut e.window);
        }
    }

    /// The taskbar: the pinned apps in pin order (a pin listed twice shows once), then the running
    /// apps that are not pinned in order of their first window. Windows that ask not to be listed
    /// are skipped. One item per application.
    pub fn taskbar(&self, pins: &[AppId]) -> Vec<TaskbarItem> {
        let mut groups: BTreeMap<&AppId, Vec<&Entry>> = BTreeMap::new();
        for e in self
            .entries
            .values()
            .filter(|e| !e.window.state.skip_taskbar)
        {
            groups.entry(&e.window.app).or_default().push(e);
        }
        let mut items: Vec<TaskbarItem> = Vec::new();
        let mut shown: BTreeSet<&AppId> = BTreeSet::new();
        for pin in pins {
            if shown.insert(pin) {
                items.push(build_item(
                    pin,
                    true,
                    groups.get(pin).map(Vec::as_slice).unwrap_or(&[]),
                ));
            }
        }
        let mut rest: Vec<(u64, TaskbarItem)> = groups
            .iter()
            .filter(|(app, _)| !shown.contains(**app))
            .filter_map(|(app, es)| {
                let first = es.iter().map(|e| e.opened_seq).min()?;
                Some((first, build_item(app, false, es.as_slice())))
            })
            .collect();
        rest.sort_by_key(|(first, item)| (*first, item.app.clone()));
        items.extend(rest.into_iter().map(|(_, i)| i));
        items
    }
}

fn build_item(app: &AppId, pinned: bool, entries: &[&Entry]) -> TaskbarItem {
    let mut es: Vec<&Entry> = entries.to_vec();
    es.sort_by_key(|e| e.opened_seq);
    // The icon comes from the earliest window that reports one.
    let icon = es.iter().find_map(|e| e.window.icon.clone());
    TaskbarItem {
        app: app.clone(),
        pinned,
        icon,
        windows: es.iter().map(|e| e.window.id).collect(),
        focused: es
            .iter()
            .find(|e| e.window.state.active)
            .map(|e| e.window.id),
        last_active: es.iter().max_by_key(|e| e.active_seq).map(|e| e.window.id),
        attention: es.iter().any(|e| e.window.state.demands_attention),
        all_minimized: !es.is_empty() && es.iter().all(|e| e.window.state.minimized),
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
        self.windows.len().min(3)
    }

    /// Not running: launch. Not focused: bring back the app's last window. Focused with one
    /// window: minimise it. Focused with several: cycle to the next one.
    pub fn click(&self) -> ClickAction {
        match (self.focused, self.last_active) {
            (_, None) => ClickAction::Launch(self.app.clone()),
            (None, Some(last)) => ClickAction::Activate(last),
            (Some(f), _) if self.windows.len() == 1 => ClickAction::Minimize(f),
            (Some(f), _) => {
                // The window after the focused one, wrapping to the first.
                let next = self
                    .windows
                    .iter()
                    .skip_while(|w| **w != f)
                    .nth(1)
                    .or_else(|| self.windows.first());
                ClickAction::Activate(next.copied().unwrap_or(f))
            }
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
pub fn pager(desktops: &Desktops, windows: &WindowList) -> Vec<PagerEntry> {
    desktops
        .ordered()
        .into_iter()
        .map(|d| PagerEntry {
            id: d.id,
            name: d.name.clone(),
            current: desktops.current == Some(d.id),
            occupied: windows
                .entries
                .values()
                .any(|e| !e.window.state.skip_taskbar && e.window.desktops.contains(&d.id)),
        })
        .collect()
}

#[cfg(test)]
mod tests;
