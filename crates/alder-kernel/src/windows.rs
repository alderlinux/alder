//! The window list and what the taskbar and pager decide from it.
//!
//! The model keeps its windows in the order they opened, which is the order of the icons: a
//! repeated [`Event::Opened`] refreshes a window in place, and closing one keeps the order of the
//! rest. Loops are written as `while` over `get`, the shape the proof translation accepts; that it
//! does accept this module has not been run.

use alloc::vec::Vec;

/// A window handle: the compositor connection that issued it and its number there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct WindowKey {
    /// The compositor connection that issued the handle.
    pub epoch: u32,
    /// The number the compositor used on that connection.
    pub raw: u32,
}

/// A virtual desktop handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DesktopKey {
    /// The compositor connection that issued the handle.
    pub epoch: u32,
    /// The number the compositor used on that connection.
    pub raw: u32,
}

/// An interned application id. The caller keeps the text; equal keys are the same app.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct AppKey(pub u32);

/// The window states the taskbar cares about.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    /// The window has focus.
    pub active: bool,
    /// The window is minimised.
    pub minimized: bool,
    /// The window asks for the user.
    pub demands_attention: bool,
    /// The window asks not to be listed (panels, docks, popups).
    pub skip_taskbar: bool,
}

/// One window, without its title and icon name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
    /// The window's handle.
    pub id: WindowKey,
    /// The app whose icon it sits under.
    pub app: AppKey,
    /// The window reports an icon. The caller keeps its name.
    pub has_icon: bool,
    /// Focus, minimised, attention and listing.
    pub state: State,
    /// The desktops the window is on. Empty means every desktop.
    pub desktops: Vec<DesktopKey>,
}

/// What changes the list. Events for an unknown window are ignored, as the protocol allows them
/// to race with `Closed`. Titles decide nothing and have no event here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// A window appeared, or is told again.
    Opened(Window),
    /// A window went away.
    Closed(WindowKey),
    /// A window reports another app.
    AppChanged(WindowKey, AppKey),
    /// A window started or stopped reporting an icon.
    IconChanged(WindowKey, bool),
    /// A window's state flags changed.
    StateChanged(WindowKey, State),
    /// A window is now on this desktop too.
    EnteredDesktop(WindowKey, DesktopKey),
    /// A window left this desktop.
    LeftDesktop(WindowKey, DesktopKey),
}

#[derive(Clone, Debug)]
struct Entry {
    window: Window,
    /// When the window was last made active (0 = never): picks "the app's last window".
    active_seq: u64,
}

/// The live set of windows, in the order they opened.
#[derive(Clone, Debug, Default)]
pub struct Model {
    entries: Vec<Entry>,
    /// Counts activations. It saturates; 2^64 activations do not happen.
    clock: u64,
}

impl Model {
    /// A model with no windows.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            entries: Vec::new(),
            clock: 0,
        }
    }

    /// How many windows there are, listed or not.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether there is no window at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The window with this handle.
    #[must_use]
    pub fn get(&self, id: WindowKey) -> Option<&Window> {
        match position(&self.entries, id) {
            Some(i) => match self.entries.get(i) {
                Some(entry) => Some(&entry.window),
                None => None,
            },
            None => None,
        }
    }

    /// Whether any window, listed or not, belongs to `app`.
    #[must_use]
    pub fn uses(&self, app: AppKey) -> bool {
        let mut i = 0;
        while i < self.entries.len() {
            if let Some(entry) = self.entries.get(i)
                && entry.window.app == app
            {
                return true;
            }
            i = i.saturating_add(1);
        }
        false
    }
}

fn position(entries: &[Entry], id: WindowKey) -> Option<usize> {
    let mut i = 0;
    while i < entries.len() {
        if let Some(entry) = entries.get(i)
            && entry.window.id == id
        {
            return Some(i);
        }
        i = i.saturating_add(1);
    }
    None
}

/// Apply one event. It returns for every model and event.
pub fn apply(model: &mut Model, event: Event) {
    match event {
        Event::Opened(window) => open(model, window),
        Event::Closed(id) => close(model, id),
        Event::StateChanged(id, state) => set_state(model, id, state),
        Event::AppChanged(id, app) => {
            if let Some(window) = window_mut(model, id) {
                window.app = app;
            }
        }
        Event::IconChanged(id, has_icon) => {
            if let Some(window) = window_mut(model, id) {
                window.has_icon = has_icon;
            }
        }
        Event::EnteredDesktop(id, desktop) => {
            if let Some(window) = window_mut(model, id)
                && !contains(&window.desktops, desktop)
            {
                window.desktops.push(desktop);
            }
        }
        Event::LeftDesktop(id, desktop) => {
            if let Some(window) = window_mut(model, id) {
                window.desktops = without(&window.desktops, desktop);
            }
        }
    }
}

fn window_mut(model: &mut Model, id: WindowKey) -> Option<&mut Window> {
    match position(&model.entries, id) {
        Some(i) => match model.entries.get_mut(i) {
            Some(entry) => Some(&mut entry.window),
            None => None,
        },
        None => None,
    }
}

/// A repeated `Opened` is a refresh and keeps the window's place.
fn open(model: &mut Model, window: Window) {
    let active = window.state.active;
    if active {
        model.clock = model.clock.saturating_add(1);
        demote_others(&mut model.entries, window.id);
    }
    let active_seq = if active { model.clock } else { 0 };
    match position(&model.entries, window.id) {
        Some(i) => {
            if let Some(entry) = model.entries.get_mut(i) {
                entry.window = window;
                if active {
                    entry.active_seq = active_seq;
                }
            }
        }
        None => model.entries.push(Entry { window, active_seq }),
    }
}

fn close(model: &mut Model, id: WindowKey) {
    let mut kept = Vec::new();
    let mut i = 0;
    while i < model.entries.len() {
        if let Some(entry) = model.entries.get(i)
            && entry.window.id != id
        {
            kept.push(entry.clone());
        }
        i = i.saturating_add(1);
    }
    model.entries = kept;
}

fn set_state(model: &mut Model, id: WindowKey, state: State) {
    let Some(i) = position(&model.entries, id) else {
        return;
    };
    if state.active {
        model.clock = model.clock.saturating_add(1);
        demote_others(&mut model.entries, id);
    }
    let clock = model.clock;
    if let Some(entry) = model.entries.get_mut(i) {
        if state.active {
            entry.active_seq = clock;
        }
        entry.window.state = state;
    }
}

/// The compositor has one active window; keep the model consistent even if an event is late.
fn demote_others(entries: &mut [Entry], keep: WindowKey) {
    let mut i = 0;
    while i < entries.len() {
        if let Some(entry) = entries.get_mut(i)
            && entry.window.id != keep
        {
            entry.window.state.active = false;
        }
        i = i.saturating_add(1);
    }
}

fn contains(desktops: &[DesktopKey], desktop: DesktopKey) -> bool {
    let mut i = 0;
    while i < desktops.len() {
        if let Some(d) = desktops.get(i)
            && *d == desktop
        {
            return true;
        }
        i = i.saturating_add(1);
    }
    false
}

fn without(desktops: &[DesktopKey], desktop: DesktopKey) -> Vec<DesktopKey> {
    let mut kept = Vec::new();
    let mut i = 0;
    while i < desktops.len() {
        if let Some(d) = desktops.get(i)
            && *d != desktop
        {
            kept.push(*d);
        }
        i = i.saturating_add(1);
    }
    kept
}

/// The live windows in the order they opened: what a compositor tells a restarted shell.
#[must_use]
pub fn snapshot(model: &Model) -> Vec<Window> {
    let mut windows = Vec::new();
    let mut i = 0;
    while i < model.entries.len() {
        if let Some(entry) = model.entries.get(i) {
            windows.push(entry.window.clone());
        }
        i = i.saturating_add(1);
    }
    windows
}

/// The model of a shell that starts now and is told of `windows`, in this order.
#[must_use]
pub fn rebuild(windows: &[Window]) -> Model {
    let mut model = Model::new();
    let mut i = 0;
    while i < windows.len() {
        if let Some(window) = windows.get(i) {
            open(&mut model, window.clone());
        }
        i = i.saturating_add(1);
    }
    model
}

/// One icon on the bar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// The app this icon stands for.
    pub app: AppKey,
    /// Listed because the user pinned it, whether or not it is running.
    pub pinned: bool,
    /// The earliest listed window that reports an icon.
    pub icon_from: Option<WindowKey>,
    /// The app's listed windows, oldest first. Empty for a pinned app that is not running.
    pub windows: Vec<WindowKey>,
    /// The window of this app that has focus, if one does.
    pub focused: Option<WindowKey>,
    /// The app's most recently active window. `None` exactly when `windows` is empty.
    pub last_active: Option<WindowKey>,
    /// Some listed window of the app asks for the user.
    pub attention: bool,
    /// The app has listed windows and every one is minimised.
    pub all_minimized: bool,
}

/// The taskbar: the pinned apps in pin order (a pin listed twice shows once), then the running
/// apps that are not pinned in order of their first listed window. Windows that ask not to be
/// listed are skipped. One item per application.
#[must_use]
pub fn view(model: &Model, pins: &[AppKey]) -> Vec<Item> {
    let mut items = Vec::new();
    add_pinned(model, pins, &mut items);
    add_running(model, &mut items);
    items
}

fn add_pinned(model: &Model, pins: &[AppKey], items: &mut Vec<Item>) {
    let mut i = 0;
    while i < pins.len() {
        if let Some(pin) = pins.get(i)
            && !shown(items, *pin)
        {
            items.push(item(model, *pin, true));
        }
        i = i.saturating_add(1);
    }
}

fn add_running(model: &Model, items: &mut Vec<Item>) {
    let mut i = 0;
    while i < model.entries.len() {
        if let Some(entry) = model.entries.get(i)
            && !entry.window.state.skip_taskbar
            && !shown(items, entry.window.app)
        {
            items.push(item(model, entry.window.app, false));
        }
        i = i.saturating_add(1);
    }
}

fn shown(items: &[Item], app: AppKey) -> bool {
    let mut i = 0;
    while i < items.len() {
        if let Some(item) = items.get(i)
            && item.app == app
        {
            return true;
        }
        i = i.saturating_add(1);
    }
    false
}

fn item(model: &Model, app: AppKey, pinned: bool) -> Item {
    let mut windows = Vec::new();
    let mut icon_from = None;
    let mut focused = None;
    let mut last_active = None;
    // The latest activation so far; of windows never activated, the latest opened wins.
    let mut last_seq = 0;
    let mut attention = false;
    let mut all_minimized = true;
    let mut i = 0;
    while i < model.entries.len() {
        if let Some(entry) = model.entries.get(i)
            && entry.window.app == app
            && !entry.window.state.skip_taskbar
        {
            let id = entry.window.id;
            let state = entry.window.state;
            windows.push(id);
            if icon_from.is_none() && entry.window.has_icon {
                icon_from = Some(id);
            }
            if focused.is_none() && state.active {
                focused = Some(id);
            }
            if entry.active_seq >= last_seq {
                last_seq = entry.active_seq;
                last_active = Some(id);
            }
            attention = attention || state.demands_attention;
            all_minimized = all_minimized && state.minimized;
        }
        i = i.saturating_add(1);
    }
    let all_minimized = all_minimized && !windows.is_empty();
    Item {
        app,
        pinned,
        icon_from,
        windows,
        focused,
        last_active,
        attention,
        all_minimized,
    }
}

/// What a click on an icon asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    /// The app has no window: start it.
    Launch,
    /// Raise, un-minimise and focus.
    Activate(WindowKey),
    /// The only window of the app already has focus: get it out of the way.
    Minimize(WindowKey),
}

/// Not running: launch. Not focused: bring back the app's last window. Focused with one window:
/// minimise it. Focused with several: cycle to the next one. The arguments are an [`Item`]'s.
#[must_use]
pub fn click(
    windows: &[WindowKey],
    focused: Option<WindowKey>,
    last_active: Option<WindowKey>,
) -> Click {
    match (focused, last_active) {
        (_, None) => Click::Launch,
        (None, Some(last)) => Click::Activate(last),
        (Some(f), Some(_)) => {
            if windows.len() == 1 {
                Click::Minimize(f)
            } else {
                Click::Activate(after(windows, f))
            }
        }
    }
}

/// The window after `current`, wrapping to the first; `current` when there is no other.
fn after(windows: &[WindowKey], current: WindowKey) -> WindowKey {
    let mut i = 0;
    while i < windows.len() {
        if let Some(w) = windows.get(i)
            && *w == current
        {
            return match windows.get(i.saturating_add(1)) {
                Some(next) => *next,
                None => first_or(windows, current),
            };
        }
        i = i.saturating_add(1);
    }
    first_or(windows, current)
}

fn first_or(windows: &[WindowKey], other: WindowKey) -> WindowKey {
    match windows.first() {
        Some(first) => *first,
        None => other,
    }
}

/// How many running marks an icon with `windows` windows carries: one each, three at most.
#[must_use]
pub fn marks(windows: usize) -> usize {
    if windows > 3 { 3 } else { windows }
}

/// Whether a listed window is on `desktop`. A window on every desktop does not count.
#[must_use]
pub fn occupied(model: &Model, desktop: DesktopKey) -> bool {
    let mut i = 0;
    while i < model.entries.len() {
        if let Some(entry) = model.entries.get(i)
            && !entry.window.state.skip_taskbar
            && contains(&entry.window.desktops, desktop)
        {
            return true;
        }
        i = i.saturating_add(1);
    }
    false
}
