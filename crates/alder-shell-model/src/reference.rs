//! The implementation before `alder-kernel` (#77), kept only as the oracle of the differential
//! test below. Production never calls it. It is deleted when S1 is proved (#1367).

use std::collections::{BTreeMap, BTreeSet};

use super::{AppId, ClickAction, DesktopId, TaskbarItem, Window, WindowEvent, WindowId};

#[derive(Clone, Debug)]
struct Entry {
    window: Window,
    /// Order of first appearance: gives icons a stable order.
    opened_seq: u64,
    /// Last time the window was active (0 = never): picks "the app's last window".
    active_seq: u64,
}

/// The window list as it was before its decisions moved to `alder-kernel`.
#[derive(Clone, Debug, Default)]
pub struct ReferenceList {
    entries: BTreeMap<WindowId, Entry>,
    clock: u64,
}

impl ReferenceList {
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

/// Whether a listed window is on `desktop`, as the pager decided it.
impl ReferenceList {
    pub fn occupied(&self, desktop: DesktopId) -> bool {
        self.entries
            .values()
            .any(|e| !e.window.state.skip_taskbar && e.window.desktops.contains(&desktop))
    }
}

/// Not running: launch. Not focused: bring back the app's last window. Focused with one
/// window: minimise it. Focused with several: cycle to the next one.
pub fn click(item: &TaskbarItem) -> ClickAction {
    match (item.focused, item.last_active) {
        (_, None) => ClickAction::Launch(item.app.clone()),
        (None, Some(last)) => ClickAction::Activate(last),
        (Some(f), _) if item.windows.len() == 1 => ClickAction::Minimize(f),
        (Some(f), _) => {
            // The window after the focused one, wrapping to the first.
            let next = item
                .windows
                .iter()
                .skip_while(|w| **w != f)
                .nth(1)
                .or_else(|| item.windows.first());
            ClickAction::Activate(next.copied().unwrap_or(f))
        }
    }
}

mod differential;
