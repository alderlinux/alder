//! The notification model: what is on screen, what is waiting, what is in history.
//!
//! Core tier, sans-IO: time is a parameter ([`Millis`], a logical clock the caller reads), and
//! every change returns what the caller must tell the bus ([`Closed`]). The rules are the ones in
//! the notification RFC (docs/rfcs/2026-12-10-notification-model.md):
//!
//! 1. Nothing is lost: a notification is a visible toast, waiting for a free slot, or in history,
//!    until it is dismissed or its app closes it (N1).
//! 2. At most [`MAX_VISIBLE`] toasts are visible, newest on top; the rest wait their turn.
//! 3. Do not disturb collects: nothing non-critical appears, everything lands in history (N2).
//! 4. A toast leaves no earlier than its timeout, and exactly once; one with no timeout never
//!    leaves on its own (N3). A replacement keeps its id and its place (N4). Ids are never 0 and
//!    never one in use (N7).
//!
//! These are tested as properties here; the RFC plans to prove them in the kernel. Not proved.

use std::collections::BTreeMap;

/// How many toasts may be on screen at once.
pub const MAX_VISIBLE: usize = 3;
/// Default time a toast stays, from tokens `motion.toast-life`.
pub const DEFAULT_TIMEOUT: Millis = Millis(6000);
/// History is bounded; the oldest entries go first, never a toast.
pub const MAX_HISTORY: usize = 200;
/// Notifications waiting for a slot are bounded as well; the oldest waiting one is dropped to
/// history-less oblivion only when an app floods the service.
pub const MAX_WAITING: usize = 100;

/// A logical time in milliseconds, read by the caller from a monotonic clock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Millis(pub u64);

impl Millis {
    pub fn plus(self, ms: u64) -> Millis {
        Millis(self.0.saturating_add(ms))
    }
}

/// The bus's notification id. Never 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NotificationId(u32);

impl NotificationId {
    pub fn new(raw: u32) -> Option<Self> {
        (raw != 0).then_some(Self(raw))
    }
    pub fn get(self) -> u32 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Urgency {
    Low,
    Normal,
    Critical,
}

impl Urgency {
    /// The `urgency` hint byte; anything unknown is normal.
    pub fn from_hint(b: u8) -> Self {
        match b {
            0 => Urgency::Low,
            2 => Urgency::Critical,
            _ => Urgency::Normal,
        }
    }
}

/// Why a notification closed: the values of the specification's `NotificationClosed` signal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseReason {
    Expired = 1,
    Dismissed = 2,
    ClosedByApp = 3,
}

/// What the bus must be told: `NotificationClosed(id, reason)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Closed {
    pub id: NotificationId,
    pub reason: CloseReason,
}

/// What the app asked for, as `Notify` delivers it, already parsed by the edge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Incoming {
    pub app_name: String,
    /// The `desktop-entry` hint: the app's real identity. `app_name` is display text only.
    pub desktop_entry: Option<String>,
    pub replaces: Option<NotificationId>,
    pub icon: String,
    pub summary: String,
    pub body: String,
    /// `(key, label)` pairs.
    pub actions: Vec<(String, String)>,
    pub urgency: Urgency,
    /// `None`: the server default. `Some(0)`: never expires.
    pub timeout_ms: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notification {
    pub id: NotificationId,
    pub app_name: String,
    pub desktop_entry: Option<String>,
    pub icon: String,
    pub summary: String,
    pub body: String,
    pub actions: Vec<(String, String)>,
    pub urgency: Urgency,
    timeout: Option<Millis>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Place {
    /// On screen. `deadline`: when it leaves (None: it stays). `paused`: time left while the
    /// pointer rests on it.
    Visible {
        deadline: Option<Millis>,
        paused: Option<u64>,
    },
    Waiting,
    History {
        unread: bool,
    },
}

#[derive(Clone, Debug)]
struct Entry {
    n: Notification,
    place: Place,
    /// Arrival order; never changes, so a replacement keeps its position.
    seq: u64,
}

/// Where a notification is, for tests and the presenter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    Visible,
    Waiting,
    History,
}

#[derive(Clone, Debug, Default)]
pub struct Notifications {
    entries: BTreeMap<NotificationId, Entry>,
    seq: u64,
    last_id: u32,
    dnd: bool,
}

impl Notifications {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn do_not_disturb(&self) -> bool {
        self.dnd
    }

    /// Turn do not disturb on or off. Turning it on does not hide what is already visible.
    pub fn set_do_not_disturb(&mut self, on: bool) {
        self.dnd = on;
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn place(&self, id: NotificationId) -> Option<Where> {
        self.entries.get(&id).map(|e| match e.place {
            Place::Visible { .. } => Where::Visible,
            Place::Waiting => Where::Waiting,
            Place::History { .. } => Where::History,
        })
    }

    pub fn get(&self, id: NotificationId) -> Option<&Notification> {
        self.entries.get(&id).map(|e| &e.n)
    }

    fn fresh_id(&mut self) -> NotificationId {
        loop {
            self.last_id = self.last_id.wrapping_add(1);
            if let Some(id) = NotificationId::new(self.last_id) {
                if !self.entries.contains_key(&id) {
                    return id;
                }
            }
        }
    }

    fn visible_count(&self) -> usize {
        self.entries
            .values()
            .filter(|e| matches!(e.place, Place::Visible { .. }))
            .count()
    }

    fn show(timeout: Option<Millis>, urgency: Urgency, now: Millis) -> Place {
        let life = match (timeout, urgency) {
            (Some(Millis(0)), _) => None,
            (Some(t), _) => Some(t),
            // An urgent notification stays until it is dismissed.
            (None, Urgency::Critical) => None,
            (None, _) => Some(DEFAULT_TIMEOUT),
        };
        Place::Visible {
            deadline: life.map(|l| now.plus(l.0)),
            paused: None,
        }
    }

    /// A notification arrives. Returns its id (the replaced one's, when it replaces a live one).
    pub fn receive(&mut self, inc: Incoming, now: Millis) -> NotificationId {
        let timeout = inc.timeout_ms.map(|ms| Millis(u64::from(ms)));
        if let Some(id) = inc.replaces.filter(|id| self.entries.contains_key(id)) {
            if let Some(e) = self.entries.get_mut(&id) {
                e.n = Notification {
                    id,
                    app_name: inc.app_name,
                    desktop_entry: inc.desktop_entry,
                    icon: inc.icon,
                    summary: inc.summary,
                    body: inc.body,
                    actions: inc.actions,
                    urgency: inc.urgency,
                    timeout,
                };
                // Updating restarts a visible toast's timer; its place does not change.
                if let Place::Visible { .. } = e.place {
                    e.place = Self::show(timeout, inc.urgency, now);
                }
            }
            return id;
        }
        let id = self.fresh_id();
        self.seq = self.seq.saturating_add(1);
        let urgency = inc.urgency;
        let n = Notification {
            id,
            app_name: inc.app_name,
            desktop_entry: inc.desktop_entry,
            icon: inc.icon,
            summary: inc.summary,
            body: inc.body,
            actions: inc.actions,
            urgency,
            timeout,
        };
        let quiet = self.dnd && urgency != Urgency::Critical;
        let place = if quiet {
            Place::History { unread: true }
        } else if self.visible_count() < MAX_VISIBLE {
            Self::show(timeout, urgency, now)
        } else {
            Place::Waiting
        };
        self.entries.insert(
            id,
            Entry {
                n,
                place,
                seq: self.seq,
            },
        );
        self.trim();
        id
    }

    /// Bound history and the waiting queue, oldest first. Visible toasts are never dropped.
    fn trim(&mut self) {
        let over = |this: &Self, pred: fn(&Place) -> bool, max: usize| -> Option<NotificationId> {
            let mut same: Vec<(&u64, &NotificationId)> = Vec::new();
            for (id, e) in &this.entries {
                if pred(&e.place) {
                    same.push((&e.seq, id));
                }
            }
            if same.len() > max {
                same.into_iter().min().map(|(_, id)| *id)
            } else {
                None
            }
        };
        while let Some(id) = over(self, |p| matches!(p, Place::History { .. }), MAX_HISTORY) {
            self.entries.remove(&id);
        }
        while let Some(id) = over(self, |p| matches!(p, Place::Waiting), MAX_WAITING) {
            self.entries.remove(&id);
        }
    }

    /// Fill free slots from the waiting queue, oldest first.
    fn promote(&mut self, now: Millis) {
        while self.visible_count() < MAX_VISIBLE {
            let next = self
                .entries
                .iter()
                .filter(|(_, e)| e.place == Place::Waiting)
                .min_by_key(|(_, e)| e.seq)
                .map(|(id, _)| *id);
            let Some(id) = next else { break };
            if let Some(e) = self.entries.get_mut(&id) {
                e.place = Self::show(e.n.timeout, e.n.urgency, now);
            }
        }
    }

    /// Time passes: toasts whose deadline has come leave for history. Returns what the bus must
    /// be told, in order.
    pub fn tick(&mut self, now: Millis) -> Vec<Closed> {
        let due: Vec<NotificationId> = self
            .entries
            .iter()
            .filter(|(_, e)| {
                matches!(e.place, Place::Visible { deadline: Some(d), paused: None } if d <= now)
            })
            .map(|(id, _)| *id)
            .collect();
        let mut out = Vec::new();
        for id in due {
            if let Some(e) = self.entries.get_mut(&id) {
                e.place = Place::History { unread: true };
                out.push(Closed {
                    id,
                    reason: CloseReason::Expired,
                });
            }
        }
        self.promote(now);
        self.trim();
        out
    }

    /// The earliest moment [`tick`](Self::tick) has something to do, for the caller's timer.
    pub fn next_deadline(&self) -> Option<Millis> {
        self.entries
            .values()
            .filter_map(|e| match e.place {
                Place::Visible {
                    deadline: Some(d),
                    paused: None,
                } => Some(d),
                Place::Visible { .. } | Place::Waiting | Place::History { .. } => None,
            })
            .min()
    }

    /// The pointer rests on a toast: its timer stops.
    pub fn pause(&mut self, id: NotificationId, now: Millis) {
        if let Some(e) = self.entries.get_mut(&id) {
            if let Place::Visible {
                deadline: Some(d),
                paused: None,
            } = e.place
            {
                let left = d.0.saturating_sub(now.0);
                e.place = Place::Visible {
                    deadline: Some(d),
                    paused: Some(left),
                };
            }
        }
    }

    /// The pointer leaves: the timer resumes with the time that was left.
    pub fn resume(&mut self, id: NotificationId, now: Millis) {
        if let Some(e) = self.entries.get_mut(&id) {
            if let Place::Visible {
                paused: Some(left), ..
            } = e.place
            {
                e.place = Place::Visible {
                    deadline: Some(now.plus(left)),
                    paused: None,
                };
            }
        }
    }

    /// The user dismisses a notification, or its app closes it. It is gone for good.
    pub fn close(
        &mut self,
        id: NotificationId,
        reason: CloseReason,
        now: Millis,
    ) -> Option<Closed> {
        self.entries.remove(&id)?;
        self.promote(now);
        Some(Closed { id, reason })
    }

    /// Remove everything (history included).
    pub fn clear_all(&mut self, now: Millis) -> Vec<Closed> {
        let ids: Vec<NotificationId> = self.entries.keys().copied().collect();
        ids.into_iter()
            .filter_map(|id| self.close(id, CloseReason::Dismissed, now))
            .collect()
    }

    /// Visible toasts, newest on top.
    pub fn visible(&self) -> Vec<&Notification> {
        let mut v: Vec<&Entry> = self
            .entries
            .values()
            .filter(|e| matches!(e.place, Place::Visible { .. }))
            .collect();
        v.sort_by_key(|e| std::cmp::Reverse(e.seq));
        v.into_iter().map(|e| &e.n).collect()
    }

    /// How many are waiting for a slot (the "+N more" the presenter may show).
    pub fn waiting(&self) -> usize {
        self.entries
            .values()
            .filter(|e| e.place == Place::Waiting)
            .count()
    }

    /// History, newest first.
    pub fn history(&self) -> Vec<&Notification> {
        let mut v: Vec<&Entry> = self
            .entries
            .values()
            .filter(|e| matches!(e.place, Place::History { .. }))
            .collect();
        v.sort_by_key(|e| std::cmp::Reverse(e.seq));
        v.into_iter().map(|e| &e.n).collect()
    }

    /// Notifications that left the screen unopened: the count beside the clock.
    pub fn unread(&self) -> usize {
        self.entries
            .values()
            .filter(|e| matches!(e.place, Place::History { unread: true }))
            .count()
    }

    /// Put notifications saved by an earlier run back into history, oldest first. They keep their
    /// ids (an id already in use is skipped) and are unread only if they were.
    pub fn restore_history(&mut self, saved: Vec<(NotificationId, Incoming, bool)>) {
        for (id, inc, unread) in saved {
            if self.entries.contains_key(&id) {
                continue;
            }
            self.seq = self.seq.saturating_add(1);
            self.last_id = self.last_id.max(id.get());
            let timeout = inc.timeout_ms.map(|ms| Millis(u64::from(ms)));
            let n = Notification {
                id,
                app_name: inc.app_name,
                desktop_entry: inc.desktop_entry,
                icon: inc.icon,
                summary: inc.summary,
                body: inc.body,
                actions: inc.actions,
                urgency: inc.urgency,
                timeout,
            };
            self.entries.insert(
                id,
                Entry {
                    n,
                    place: Place::History { unread },
                    seq: self.seq,
                },
            );
        }
        self.trim();
    }

    /// Whether a history entry is unread (for saving).
    pub fn is_unread(&self, id: NotificationId) -> bool {
        matches!(
            self.entries.get(&id).map(|e| &e.place),
            Some(Place::History { unread: true })
        )
    }

    /// The user opened the centre: everything in history is read.
    pub fn mark_all_read(&mut self) {
        for e in self.entries.values_mut() {
            if let Place::History { unread } = &mut e.place {
                *unread = false;
            }
        }
    }
}

/// History for the centre: one group per app, groups ordered by their newest notification,
/// notifications newest first inside a group. The key is the app's identity (`desktop-entry`),
/// else its display name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group<'a> {
    pub key: String,
    pub app_name: &'a str,
    pub items: Vec<&'a Notification>,
}

impl Notification {
    /// The app's identity: the `desktop-entry` hint, else the display name.
    pub fn app_key(&self) -> &str {
        self.desktop_entry.as_deref().unwrap_or(&self.app_name)
    }
}

/// Group a newest-first list of notifications by app.
pub fn group_by_app<'a>(newest_first: &[&'a Notification]) -> Vec<Group<'a>> {
    let mut groups: Vec<Group<'a>> = Vec::new();
    for n in newest_first {
        match groups.iter_mut().find(|g| g.key == n.app_key()) {
            Some(g) => g.items.push(n),
            None => groups.push(Group {
                key: n.app_key().to_owned(),
                app_name: &n.app_name,
                items: vec![n],
            }),
        }
    }
    groups
}

/// How long ago, as the centre says it: "now", "7 min", "3 h", "Yesterday", "5 days".
pub fn age_label(seconds: u64) -> String {
    let div = |by: u64| seconds.checked_div(by).unwrap_or(0);
    match seconds {
        0..=59 => "now".to_owned(),
        60..=3599 => format!("{} min", div(60)),
        3600..=86_399 => format!("{} h", div(3600)),
        86_400..=172_799 => "Yesterday".to_owned(),
        _ => format!("{} days", div(86_400)),
    }
}

/// A notification older than this goes under "Earlier" in the centre.
pub const EARLIER_AFTER_SECS: u64 = 86_400;

/// A notification body as Pango markup: `<b>`, `<i>` and `<u>` survive when balanced, the five
/// XML entities survive, and everything else is text. Always well-formed.
pub fn body_markup(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut open: Vec<char> = Vec::new();
    let mut rest = raw;
    while let Some(c) = rest.chars().next() {
        let tag = [
            ("<b>", 'b', true),
            ("<i>", 'i', true),
            ("<u>", 'u', true),
            ("</b>", 'b', false),
            ("</i>", 'i', false),
            ("</u>", 'u', false),
        ]
        .into_iter()
        .find(|(t, _, _)| rest.starts_with(t));
        match (c, tag) {
            ('<', Some((t, name, true))) => {
                open.push(name);
                out.push_str(t);
                rest = rest.get(t.len()..).unwrap_or("");
                continue;
            }
            ('<', Some((t, name, false))) if open.last() == Some(&name) => {
                open.pop();
                out.push_str(t);
                rest = rest.get(t.len()..).unwrap_or("");
                continue;
            }
            _ => {}
        }
        let entity = ["&amp;", "&lt;", "&gt;", "&quot;", "&apos;"]
            .into_iter()
            .find(|e| rest.starts_with(e));
        match (c, entity) {
            ('&', Some(e)) => {
                out.push_str(e);
                rest = rest.get(e.len()..).unwrap_or("");
                continue;
            }
            ('&', None) => out.push_str("&amp;"),
            ('<', _) => out.push_str("&lt;"),
            ('>', _) => out.push_str("&gt;"),
            ('"', _) => out.push_str("&quot;"),
            _ => out.push(c),
        }
        rest = rest.get(c.len_utf8()..).unwrap_or("");
    }
    while let Some(name) = open.pop() {
        out.push_str("</");
        out.push(name);
        out.push('>');
    }
    out
}

#[cfg(test)]
mod tests;
