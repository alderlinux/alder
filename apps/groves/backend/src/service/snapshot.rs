//! The rows of `dev.alderlinux.Groves1` and what changed between two publications. Plain data:
//! the bus bridge that sends them is the presentation's or the service host's, not this crate's.

use crate::service::roster::Grove;
use groves_core::definition::Definition;
use groves_kernel::{GroveId, State};

/// The state as a word of the interface.
#[must_use]
pub fn state_word(s: &State) -> &'static str {
    match s {
        State::Creating => "creating",
        State::Stopped => "stopped",
        State::Running => "running",
        State::Updating(_) => "updating",
        State::Error(..) => "error",
        State::ImageMissing => "image-missing",
        State::Deleting => "deleting",
    }
}

/// One grove as the interface shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: GroveId,
    pub name: String,
    pub image: String,
    pub state: &'static str,
    pub updates: i32,
    pub is_default: bool,
    /// `(cgroup, cpu_limit, memory_limit)` as `Resources` says them (#349).
    pub resources: (String, u32, u64),
}

/// Every grove as the interface shows it.
#[must_use]
pub fn entries(groves: &[Grove], default: Option<&GroveId>) -> Vec<Entry> {
    groves
        .iter()
        .map(|g| Entry {
            id: g.def.id.clone(),
            name: g.def.name.to_string(),
            image: g.def.image.to_string(),
            state: state_word(&g.state),
            updates: g
                .updates
                .map_or(-1, |(n, _)| i32::try_from(n).unwrap_or(i32::MAX)),
            is_default: default == Some(&g.def.id),
            resources: groves_model::limits::wire_resources(
                &g.def,
                matches!(g.state, State::Running | State::Updating(_)),
                g.inspected
                    .as_ref()
                    .filter(|(cid, _)| g.container.as_ref().is_some_and(|c| &c.id == cid))
                    .map(|(_, i)| i),
            ),
        })
        .collect()
}

/// Every grove's definition, adopted boxes included: what `Definitions` answers from.
#[must_use]
pub fn definitions(groves: &[Grove]) -> Vec<Definition> {
    groves.iter().map(|g| g.def.clone()).collect()
}

/// A signal to emit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Announcement {
    /// `GroveChanged`: name, state, updates.
    Changed(String, &'static str, i32),
    /// `GroveRemoved`.
    Removed(String),
    /// `ResourcesChanged`: name and the new row (cgroup, processor limit, memory limit).
    Resources(String, (String, u32, u64)),
}

/// What changed between two publications, in the order the signals are sent: changed groves, then
/// changed resources, then removals. A grove whose row of `Resources` is not what it was (its
/// container started, stopped or was made again, or its limits changed) is announced with its new
/// row, and so is a grove that was not there (#349, claim GR5).
#[must_use]
pub fn announcements(before: &[Entry], now: &[Entry]) -> Vec<Announcement> {
    let mut out = Vec::new();
    for e in now {
        let same = before
            .iter()
            .find(|b| b.id == e.id)
            .is_some_and(|b| b.state == e.state && b.updates == e.updates && b.name == e.name);
        if !same {
            out.push(Announcement::Changed(e.name.clone(), e.state, e.updates));
        }
    }
    for e in now {
        let same = before
            .iter()
            .find(|b| b.id == e.id)
            .is_some_and(|b| b.resources == e.resources && b.name == e.name);
        if !same {
            out.push(Announcement::Resources(e.name.clone(), e.resources.clone()));
        }
    }
    for b in before {
        if !now.iter().any(|e| e.id == b.id) {
            out.push(Announcement::Removed(b.name.clone()));
        }
    }
    out
}

/// The paths under Home a backup leaves out, `/` being Home: the files Groves keeps its
/// definitions in.
#[must_use]
pub fn left_out(paths: &crate::engine::Paths) -> Vec<String> {
    [paths.definitions(), paths.default_grove()]
        .iter()
        .filter_map(|p| p.strip_prefix(&paths.home).ok())
        .map(|rel| format!("/{}", rel.display()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, state: &'static str, resources: (&str, u32, u64)) -> Entry {
        let n = u8::try_from(name.len()).unwrap_or(1);
        Entry {
            id: GroveId::parse(&format!("{n:02x}").repeat(16)).expect("id"),
            name: name.to_owned(),
            image: String::new(),
            state,
            updates: -1,
            is_default: false,
            resources: (resources.0.to_owned(), resources.1, resources.2),
        }
    }

    /// GR5: a row that is no longer what `Resources` returned is announced with its new values,
    /// and a row that is the same is not.
    #[test]
    fn gr5_a_changed_row_of_resources_is_announced_with_the_new_values() {
        let stopped = entry("rust", "stopped", ("", 0, 0));
        let running = entry("rust", "running", ("/a/libpod-x.scope", 0, 0));
        let limited = entry("rust", "running", ("/a/libpod-x.scope", 6000, 8 << 30));
        assert_eq!(
            announcements(
                std::slice::from_ref(&stopped),
                std::slice::from_ref(&stopped)
            ),
            vec![]
        );
        let started = announcements(&[stopped], std::slice::from_ref(&running));
        assert!(started.contains(&Announcement::Resources(
            "rust".into(),
            ("/a/libpod-x.scope".into(), 0, 0)
        )));
        // Only the limits changed: no GroveChanged, one ResourcesChanged.
        assert_eq!(
            announcements(&[running], &[limited]),
            vec![Announcement::Resources(
                "rust".into(),
                ("/a/libpod-x.scope".into(), 6000, 8 << 30)
            )]
        );
    }

    #[test]
    fn gr5_a_new_grove_is_announced_and_a_gone_one_only_by_removed() {
        let there = entry("rust", "running", ("/a", 0, 0));
        let new = announcements(&[], std::slice::from_ref(&there));
        assert!(new.contains(&Announcement::Resources("rust".into(), ("/a".into(), 0, 0))));
        assert_eq!(
            announcements(&[there], &[]),
            vec![Announcement::Removed("rust".into())]
        );
    }
}
