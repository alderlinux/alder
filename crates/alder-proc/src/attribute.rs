//! Attribution: every process belongs to exactly one app, one grove or the system.

use std::collections::BTreeMap;

use crate::{AppKey, CgroupPath, GroveKey, ProcError, ProcRecord, ProcSnapshot, Usage};

/// Who a process belongs to.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum GroupKey {
    App(AppKey),
    Grove(GroveKey),
    System,
}

/// An app's cgroup: the systemd scope or service the launcher started it in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppScope {
    pub app: AppKey,
    pub cgroup: CgroupPath,
}

/// A grove's cgroup: the container's, which the caller read from Groves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroveCgroup {
    pub grove: GroveKey,
    pub cgroup: CgroupPath,
}

/// One group: its key, every process in it (a grove lists what runs inside it, never one opaque
/// number), and their summed usage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub key: GroupKey,
    pub members: Vec<ProcRecord>,
    pub usage: Usage,
}

/// The result of [`attribute`]: one group per app and grove passed in (possibly empty) and the
/// system group, in key order (apps, groves, system).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Groups {
    pub groups: Vec<Group>,
}

impl Groups {
    pub fn get(&self, key: &GroupKey) -> Option<&Group> {
        self.groups.iter().find(|g| &g.key == key)
    }

    /// The sum of every group's usage; `None` on overflow.
    pub fn total(&self) -> Option<Usage> {
        self.groups
            .iter()
            .try_fold(Usage::ZERO, |acc, g| acc.checked_add(&g.usage))
    }

    /// The group a process is in.
    pub fn group_of(&self, process: crate::ProcessRef) -> Option<&Group> {
        self.groups
            .iter()
            .find(|g| g.members.iter().any(|m| m.process == process))
    }
}

/// Attributes every process of `snapshot`.
///
/// A process belongs to the group whose cgroup is the deepest one that is a prefix of the
/// process's own cgroup (so an app launched inside a grove counts under the grove); where an app
/// scope and a grove cgroup are the same path, the grove wins. A process under none is the
/// system's. Each process is placed exactly once, so the groups' usage sums to the snapshot's
/// (PS1); [`ProcError::Overflow`] if a sum does not fit.
pub fn attribute(
    snapshot: &ProcSnapshot,
    apps: &[AppScope],
    groves: &[GroveCgroup],
) -> Result<Groups, ProcError> {
    let mut candidates: Vec<(&CgroupPath, GroupKey)> = Vec::new();
    for g in groves {
        candidates.push((&g.cgroup, GroupKey::Grove(g.grove.clone())));
    }
    for a in apps {
        candidates.push((&a.cgroup, GroupKey::App(a.app.clone())));
    }

    let mut groups: BTreeMap<GroupKey, Group> = BTreeMap::new();
    let empty = |key: &GroupKey| Group {
        key: key.clone(),
        members: Vec::new(),
        usage: Usage::ZERO,
    };
    groups.insert(GroupKey::System, empty(&GroupKey::System));
    for (_, key) in &candidates {
        groups.entry(key.clone()).or_insert_with(|| empty(key));
    }

    for record in snapshot.records() {
        let mut best: Option<(&CgroupPath, &GroupKey)> = None;
        for (path, key) in &candidates {
            if record.cgroup.starts_with(path) && best.is_none_or(|(b, _)| path.depth() > b.depth())
            {
                best = Some((path, key));
            }
        }
        let key = best.map_or(GroupKey::System, |(_, k)| k.clone());
        let group = groups.entry(key.clone()).or_insert_with(|| empty(&key));
        group.usage = group
            .usage
            .checked_add(&record.usage)
            .ok_or(ProcError::Overflow)?;
        group.members.push(record.clone());
    }

    Ok(Groups {
        groups: groups.into_values().collect(),
    })
}

/// The app a systemd app unit belongs to, from the unit's name (the last segment of its cgroup):
/// `app-gnome-org.gnome.Nautilus-4821.scope`, `app-flatpak-org.mozilla.firefox-9.scope`,
/// `app-org.kde.okular@a1b2.service`, `app-firefox.service`. `\x2d` escapes are decoded. `None`
/// if the name is not an app unit. The adapter uses this to build [`AppScope`]s.
pub fn app_from_unit(unit: &str) -> Option<AppKey> {
    let rest = unit.strip_prefix("app-")?;
    let (stem, is_scope) = if let Some(s) = rest.strip_suffix(".scope") {
        (s, true)
    } else {
        (rest.strip_suffix(".service")?, false)
    };
    let mut stem = if is_scope {
        let (head, tail) = stem.rsplit_once('-')?;
        if tail.is_empty() || !tail.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        head
    } else {
        stem.split_once('@').map_or(stem, |(head, _)| head)
    };
    for launcher in ["gnome", "flatpak", "snap", "KDE", "kde", "alder"] {
        if let Some(after) = stem
            .strip_prefix(launcher)
            .and_then(|s| s.strip_prefix('-'))
        {
            stem = after;
            break;
        }
    }
    let id = unescape(stem);
    if id.is_empty() {
        return None;
    }
    Some(AppKey::new(&id))
}

/// Decodes systemd's `\xNN` escapes.
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find("\\x") {
        let (head, tail) = rest.split_at(i);
        out.push_str(head);
        let hex = tail.get(2..4).and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(byte) if byte.is_ascii() => {
                out.push(char::from(byte));
                rest = tail.get(4..).unwrap_or("");
            }
            _ => {
                out.push_str("\\x");
                rest = tail.get(2..).unwrap_or("");
            }
        }
    }
    out.push_str(rest);
    out
}
