//! Reconciling Groves' definitions with what Podman reports (claim E3).
//!
//! Pure and non-destructive by type: the result is a list of observations,
//! never a request. Existing Distrobox boxes (`manager=distrobox`) that no
//! definition owns are *adopted*: they get a definition with
//! `adopted = true`, and nothing about them is changed.

use crate::definition::{Definition, Options, LABEL_ID, LABEL_MANAGER, MANAGER_DISTROBOX};
use crate::wire::ContainerSummary;
use groves_kernel::{Event, GroveId, GroveName, ImageRef, Operation, State};

/// One grove as observed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Observation {
    /// Its definition (stored or adopted).
    pub def: Definition,
    /// The container Podman reports for it, if any.
    pub container: Option<ContainerSummary>,
}

/// The whole picture.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reconciled {
    /// Defined groves in order, then adopted ones by name.
    pub groves: Vec<Observation>,
    /// Names of Distrobox containers that could not be adopted, and why.
    pub skipped: Vec<(String, String)>,
}

fn matches(def: &Definition, c: &ContainerSummary) -> bool {
    match c.label(LABEL_ID) {
        Some(id) => id == def.id.as_str(),
        // A container without our label is claimed by name only when Distrobox made it
        // (an adopted box); never an unrelated container that happens to share the name.
        None => c.label(LABEL_MANAGER) == Some(MANAGER_DISTROBOX) && c.name() == def.name.as_str(),
    }
}

fn adopt(c: &ContainerSummary) -> Result<Definition, String> {
    let name = GroveName::parse(c.name()).map_err(|e| format!("name: {e}"))?;
    let image = ImageRef::parse(&c.image).map_err(|e| format!("image: {e}"))?;
    let id_text = c.label(LABEL_ID).unwrap_or(&c.id);
    let id = GroveId::parse(id_text).map_err(|e| format!("id: {e}"))?;
    Ok(Definition {
        id,
        name,
        image,
        options: Options {
            own_home: false,
            share_projects: false,
            ..Options::default()
        },
        adopted: true,
    })
}

/// Reconcile. Idempotent: reconciling the definitions it returns against the
/// same containers returns the same result.
#[must_use]
pub fn reconcile(defs: &[Definition], containers: &[ContainerSummary]) -> Reconciled {
    let mut out = Reconciled::default();
    let mut used = vec![false; containers.len()];
    for def in defs {
        let found = containers
            .iter()
            .enumerate()
            .find(|(i, c)| !used.get(*i).copied().unwrap_or(true) && matches(def, c));
        if let Some((i, _)) = found {
            if let Some(u) = used.get_mut(i) {
                *u = true;
            }
        }
        out.groves.push(Observation {
            def: def.clone(),
            container: found.map(|(_, c)| c.clone()),
        });
    }
    let mut adopted: Vec<Observation> = Vec::new();
    for (i, c) in containers.iter().enumerate() {
        if used.get(i).copied().unwrap_or(true) {
            continue;
        }
        if c.label(LABEL_MANAGER) != Some(MANAGER_DISTROBOX) {
            continue;
        }
        match adopt(c) {
            Ok(def) => adopted.push(Observation {
                def,
                container: Some(c.clone()),
            }),
            Err(why) => out.skipped.push((c.name().to_owned(), why)),
        }
    }
    adopted.sort_by(|a, b| a.def.name.cmp(&b.def.name));
    out.groves.extend(adopted);
    out
}

/// The lifecycle state of a grove seen for the first time.
#[must_use]
pub fn initial_state(container: Option<&ContainerSummary>) -> State {
    match container {
        None => State::ImageMissing,
        Some(c) if is_up(&c.state) => State::Running,
        Some(_) => State::Stopped,
    }
}

fn is_up(state: &str) -> bool {
    matches!(state, "running" | "paused" | "stopping")
}

/// The event that brings a known state in line with what Podman reports, if any.
#[must_use]
pub fn sync_event(current: &State, container: Option<&ContainerSummary>) -> Option<Event> {
    match (current, container) {
        // A create that failed has no container: that is its failure, not news. Reading it as
        // "the container went missing" would replace Podman's error with "Image missing" (#513).
        (State::Error(Operation::Creating, _), None) => None,
        (State::Stopped | State::Running | State::Error(..), None) => Some(Event::ObservedMissing),
        (State::Stopped, Some(c)) if is_up(&c.state) => Some(Event::ObservedRunning),
        (State::Running, Some(c)) if !is_up(&c.state) => Some(Event::ObservedStopped),
        _ => None,
    }
}

#[cfg(test)]
mod sync_tests {
    use super::*;
    use groves_kernel::Cause;

    #[test]
    fn a_failed_create_keeps_podmans_error_when_no_container_is_found() {
        let failed = State::Error(
            Operation::Creating,
            Cause("podman 500: bad label option label=disable".into()),
        );
        assert!(sync_event(&failed, None).is_none());
    }

    #[test]
    fn other_states_still_notice_a_container_that_went_missing() {
        for state in [State::Stopped, State::Running] {
            assert!(matches!(
                sync_event(&state, None),
                Some(Event::ObservedMissing)
            ));
        }
        let failed_start = State::Error(Operation::Starting, Cause("no".into()));
        assert!(matches!(
            sync_event(&failed_start, None),
            Some(Event::ObservedMissing)
        ));
    }
}
