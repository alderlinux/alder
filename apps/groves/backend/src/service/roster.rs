//! The groves as the service knows them: each one's definition, its lifecycle state, what Podman
//! reports about its container and the readings taken from it. [`apply`] feeds the lifecycle
//! machine; [`merge`] reconciles with a Podman snapshot. Both decide nothing themselves: the
//! kernel's `step` and the core's reconciliation do, and jobs carry out the commands.

use crate::engine::Engine;
use crate::podman::HostInfo;
use crate::service::{Sink, jobs};
use alder_proc::series::{Range, Series};
use groves_core::definition::Definition;
use groves_core::wire::{ContainerInspect, ContainerStats, ContainerSummary};
use groves_kernel::{Command, Event, GroveId, State, step};
use groves_model::history::{Entry, Kind};
use groves_model::reconcile::{Reconciled, initial_state, sync_event};
use groves_model::stats::{Memory, cpu_tenths_percent, memory};
use groves_model::view::{CardInput, Disk, Updates};
use std::num::NonZeroU32;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

/// One grove as the service knows it.
pub struct Grove {
    /// What the user defined (or what was adopted).
    pub def: Definition,
    /// Where it is in its lifecycle.
    pub state: State,
    /// What Podman reports about its container, if there is one.
    pub container: Option<ContainerSummary>,
    /// Its writable layer's size.
    pub disk_rw: Option<u64>,
    /// The last stats sample, the base of the next CPU interval.
    pub prev_stats: Option<ContainerStats>,
    /// CPU use in tenths of a percent of its capacity.
    pub cpu_tenths: Option<u32>,
    /// Memory in use and its limit.
    pub memory: Option<Memory>,
    /// How many updates it has, and when that was read.
    pub updates: Option<(u32, Instant)>,
    /// The step of a long job: what and how far.
    pub progress: Option<(String, String)>,
    /// Set to cancel a creation.
    pub cancel: Arc<AtomicBool>,
    /// The package manager's output of the update under way.
    pub log: String,
    /// When its container started, in Unix seconds.
    pub started_at: Option<i64>,
    /// What happened to it, newest first.
    pub history: Vec<Entry>,
    /// Its history was read from the file.
    pub history_loaded: bool,
    /// Its disk use was asked for (the first answer must not wait for the periodic sweep).
    pub disk_asked: bool,
    /// The running container's inspection, for `Resources` (#349): its cgroup and Podman's limits.
    /// Kept with the container's id, so a container made again is read again.
    pub inspected: Option<(String, ContainerInspect)>,
    /// The id of the container whose inspection is being read.
    pub inspect_asked: Option<String>,
    /// A reset is under way (its Created event is a Reset in the history).
    pub resetting: bool,
    /// Recent CPU percent, for the detail view's line.
    pub cpu_series: Series,
    /// Recent memory bytes, for the detail view's line.
    pub mem_series: Series,
}

impl Grove {
    /// A grove as first observed.
    #[must_use]
    pub fn new(def: Definition, container: Option<ContainerSummary>) -> Self {
        let state = initial_state(container.as_ref());
        Self {
            def,
            state,
            started_at: container.as_ref().map(|c| c.started_at),
            container,
            disk_rw: None,
            prev_stats: None,
            cpu_tenths: None,
            memory: None,
            updates: None,
            progress: None,
            cancel: Arc::new(AtomicBool::new(false)),
            log: String::new(),
            history: Vec::new(),
            history_loaded: false,
            disk_asked: false,
            inspected: None,
            inspect_asked: None,
            resetting: false,
            cpu_series: Series::new(Range::Minute),
            mem_series: Series::new(Range::Minute),
        }
    }

    /// Whether this grove's container has this id.
    #[must_use]
    pub fn has_container(&self, id: &str) -> bool {
        !id.is_empty() && self.container.as_ref().is_some_and(|c| c.id == id)
    }

    /// Take a new observation of the container: a different container or start time drops the
    /// readings of the old one. Replacing or removing the container invalidates cached disk and
    /// package-update readings so a replacement never inherits stale counts or timestamps (#1020).
    pub fn observe_container(&mut self, container: Option<ContainerSummary>) {
        let started_at = container.as_ref().map(|c| c.started_at);
        let replaced = self.container.as_ref().map(|c| &c.id) != container.as_ref().map(|c| &c.id);
        if replaced {
            self.disk_rw = None;
            self.disk_asked = false;
            self.updates = None;
        }
        if replaced || self.started_at != started_at {
            self.clear_live_readings();
        }
        self.container = container;
        self.started_at = started_at;
    }

    /// Forget the CPU and memory readings: they belong to a container that is not running.
    pub fn clear_live_readings(&mut self) {
        self.prev_stats = None;
        self.cpu_tenths = None;
        self.memory = None;
        self.cpu_series = Series::new(Range::Minute);
        self.mem_series = Series::new(Range::Minute);
    }

    /// The cores its CPU use is a share of: its limit, else the host's.
    #[must_use]
    pub fn cores(&self, host: Option<&HostInfo>) -> Option<NonZeroU32> {
        self.def
            .options
            .cpu_limit
            .or_else(|| host.map(|h| h.cpus))
            .and_then(NonZeroU32::new)
    }

    /// Take a stats sample; one older than the last is ignored.
    pub fn sample(&mut self, s: ContainerStats, host: Option<&HostInfo>) {
        let previous = self.prev_stats.as_ref();
        if previous.is_some_and(|prev| s.system_nano < prev.system_nano) {
            return;
        }
        self.cpu_tenths =
            previous.and_then(|prev| cpu_tenths_percent(prev, &s, self.cores(host)?.get()));
        if let Some(t) = self.cpu_tenths {
            self.cpu_series.push(u64::from(t));
        }
        self.memory = Some(memory(&s, host.map(|h| h.mem_total)));
        self.mem_series.push(s.mem_usage);
        self.prev_stats = Some(s);
    }

    /// Its disk use and its image's.
    #[must_use]
    pub fn disk(&self, images: &[(String, u64)]) -> Disk {
        let image = self
            .container
            .as_ref()
            .filter(|c| !c.image_id.is_empty())
            .and_then(|c| images.iter().find(|(id, _)| *id == c.image_id))
            .map(|(_, size)| *size);
        Disk {
            grove: self.disk_rw,
            image,
        }
    }

    /// What its card is drawn from.
    #[must_use]
    pub fn card_input(
        &self,
        images: &[(String, u64)],
        host: Option<&HostInfo>,
        is_default: bool,
    ) -> CardInput<'_> {
        CardInput {
            def: &self.def,
            state: &self.state,
            disk: self.disk(images),
            cpu_tenths: self.cpu_tenths,
            cores: self.cores(host),
            memory: self.memory,
            updates: self.updates.map(|(n, at)| Updates {
                available: n,
                checked_ago: at.elapsed().as_secs(),
            }),
            progress: self.progress.clone(),
            is_default,
        }
    }
}

/// Where in the list a grove is.
#[must_use]
pub fn index(groves: &[Grove], id: &GroveId) -> Option<usize> {
    groves.iter().position(|g| &g.def.id == id)
}

/// The names of the groves whose containers are up: what the stats watcher samples.
#[must_use]
pub fn running_names(groves: &[Grove]) -> Vec<String> {
    groves
        .iter()
        .filter(|g| matches!(g.state, State::Running | State::Updating(_)) && g.container.is_some())
        .map(|g| g.def.name.to_string())
        .collect()
}

/// The definitions to save: adopted boxes are Podman's, not Groves', and are never written.
#[must_use]
pub fn defs_to_save(groves: &[Grove]) -> Vec<Definition> {
    groves
        .iter()
        .filter(|g| !g.def.adopted)
        .map(|g| g.def.clone())
        .collect()
}

/// Feed the lifecycle machine one event for one grove; returns the command to carry out. An
/// event the machine refuses changes nothing and returns `None`, as does an unknown grove.
pub fn apply(groves: &mut Vec<Grove>, id: &GroveId, event: Event) -> Option<Command> {
    let i = index(groves, id)?;
    let g = groves.get_mut(i)?;
    match step(Some(&g.state), event) {
        Ok(t) => {
            match t.state {
                Some(s) => {
                    if matches!(s, State::Stopped | State::Creating) {
                        g.clear_live_readings();
                    }
                    g.state = s;
                }
                None => {
                    groves.remove(i);
                }
            }
            Some(t.command)
        }
        Err(_) => None,
    }
}

/// Take the answer of an inspection that was asked for. An answer for a container that is no
/// longer the grove's is not kept.
pub fn note_inspection(
    groves: &mut [Grove],
    id: &GroveId,
    container_id: String,
    inspect: Option<Box<ContainerInspect>>,
) {
    if let Some(g) = groves.iter_mut().find(|g| &g.def.id == id) {
        if g.inspect_asked.as_ref() == Some(&container_id) {
            g.inspect_asked = None;
        }
        if g.container.as_ref().is_some_and(|c| c.id == container_id) {
            g.inspected = inspect.map(|i| (container_id, *i));
        }
    }
}

/// Take a writable layer's size for the grove whose container has this id.
pub fn note_disk(groves: &mut [Grove], container_id: &str, rw: Option<u64>) {
    if let Some(g) = groves.iter_mut().find(|g| g.has_container(container_id)) {
        g.disk_rw = rw;
    }
}

/// Apply a package-update reading only if the grove still owns `container_id` (#1020).
///
/// Late or in-flight replies belonging to a prior container ID are rejected even when the grove's
/// name and definition ID survive replacement. Returns `Some(previous_count)` when accepted and
/// `None` when rejected.
pub fn note_updates(
    groves: &mut [Grove],
    id: &GroveId,
    container_id: &str,
    updates: Option<u32>,
    now: Instant,
) -> Option<Option<u32>> {
    let g = groves
        .iter_mut()
        .find(|g| &g.def.id == id && g.has_container(container_id))?;
    let before = g.updates.map(|(n, _)| n);
    g.updates = updates.map(|n| (n, now));
    Some(before)
}

/// Remember something that happened to a grove: in memory and, with an engine, in its log.
pub fn record(groves: &mut [Grove], engine: Option<&Engine>, id: &GroveId, kind: Kind) {
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let entry = Entry { at, kind };
    if let Some(engine) = engine
        && let Err(e) = crate::engine::append_history(&engine.paths, id.as_str(), &entry)
    {
        tracing::warn!("could not write the history: {e}");
    }
    if let Some(g) = groves.iter_mut().find(|g| &g.def.id == id) {
        g.history.insert(0, entry);
        g.history.truncate(groves_model::history::KEEP);
    }
}

/// Reconcile the list with what Podman reports. A grove being made, updated or deleted keeps
/// its state; the others follow their container. With an engine, a grove new to the list has
/// its history read and its disk and inspection asked for on jobs that report to `sink`.
/// Updates are checked (a command run in each running grove) only with `check_updates`: for
/// someone looking at a window, never as a side effect of a read.
pub fn merge(
    groves: &mut Vec<Grove>,
    reconciled: Reconciled,
    engine: Option<&Arc<Engine>>,
    check_updates: bool,
    sink: &impl Sink,
) {
    let mut next: Vec<Grove> = Vec::new();
    let mut old: Vec<Grove> = std::mem::take(groves);
    for obs in reconciled.groves {
        match old.iter().position(|g| g.def.id == obs.def.id) {
            Some(p) => {
                let mut g = old.remove(p);
                if g.def.options.cpu_limit != obs.def.options.cpu_limit
                    || g.def.options.memory_limit != obs.def.options.memory_limit
                {
                    g.clear_live_readings();
                }
                g.def = obs.def;
                g.observe_container(obs.container);
                let busy = matches!(
                    g.state,
                    State::Creating | State::Updating(_) | State::Deleting
                );
                if !busy {
                    if let Some(e) = sync_event(&g.state, g.container.as_ref()) {
                        if let Ok(t) = step(Some(&g.state), e)
                            && let Some(s) = t.state
                        {
                            g.state = s;
                        }
                    } else if matches!(g.state, State::ImageMissing) && g.container.is_some() {
                        // The container came back by other means: take it as observed.
                        g.state = initial_state(g.container.as_ref());
                    }
                }
                next.push(g);
            }
            None => next.push(Grove::new(obs.def, obs.container)),
        }
    }
    // A grove being created has a definition but no container yet.
    for g in old {
        if matches!(g.state, State::Creating) {
            next.push(g);
        }
    }
    *groves = next;
    let Some(engine) = engine else { return };
    for g in groves.iter_mut() {
        if !g.history_loaded {
            g.history = crate::engine::load_history(&engine.paths, g.def.id.as_str());
            g.history_loaded = true;
        }
        if g.container.is_some() && g.disk_rw.is_none() && !g.disk_asked {
            g.disk_asked = true;
            jobs::measure_disk(engine.clone(), sink.clone(), g.def.name.to_string());
        }
        // Where a running container runs, for Monitor (#349).
        let running_id = g
            .container
            .as_ref()
            .filter(|c| c.is_running())
            .map(|c| c.id.clone());
        match running_id {
            Some(cid)
                if g.inspected.as_ref().map(|(i, _)| i) != Some(&cid)
                    && g.inspect_asked.as_ref() != Some(&cid) =>
            {
                g.inspect_asked = Some(cid.clone());
                jobs::inspect(
                    engine.clone(),
                    sink.clone(),
                    g.def.id.clone(),
                    g.def.name.to_string(),
                    cid,
                );
            }
            Some(_) => {}
            None => {
                g.inspected = None;
                g.inspect_asked = None;
            }
        }
        if !matches!(g.state, State::Running) {
            g.clear_live_readings();
        }
    }
    // Check updates for running groves that were never checked, bound to their current container ID.
    for g in groves.iter().filter(|_| check_updates) {
        if matches!(g.state, State::Running)
            && g.updates.is_none()
            && let Some(cid) = g
                .container
                .as_ref()
                .filter(|c| !c.id.is_empty())
                .map(|c| c.id.clone())
        {
            jobs::check_updates(engine.clone(), sink.clone(), g.def.id.clone(), cid);
        }
    }
}

#[cfg(test)]
mod update_tests {
    use super::*;
    use groves_core::definition::Options;
    use groves_kernel::{GroveName, ImageRef};
    use groves_model::reconcile::Observation;
    use groves_model::view::{Middle, card};
    use std::time::Duration;

    #[derive(Clone)]
    struct NullSink;
    impl Sink for NullSink {
        fn emit(&self, _: crate::service::Outcome) {}
    }

    fn def(name: &str) -> Definition {
        Definition {
            id: GroveId::parse("0123456789abcdef0123456789abcdef").expect("id"),
            name: GroveName::parse(name).expect("name"),
            image: ImageRef::parse("registry.fedoraproject.org/fedora-toolbox:45").expect("image"),
            options: Options::default(),
            adopted: false,
        }
    }

    fn container(id: &str, state: &str, started_at: i64) -> ContainerSummary {
        ContainerSummary {
            id: id.to_owned(),
            names: vec!["work".to_owned()],
            state: state.to_owned(),
            started_at,
            ..ContainerSummary::default()
        }
    }

    fn updates_cell(g: &Grove) -> groves_model::view::Stat {
        let Middle::Stats(stats) = card(&g.card_input(&[], None, false)).middle else {
            panic!("expected stats");
        };
        stats[3].clone()
    }

    #[test]
    fn container_replacement_invalidates_updates_and_rejects_late_replies() {
        let d = def("work");
        let id = d.id.clone();
        let t1 = Instant::now() - Duration::from_secs(60);
        let t2 = Instant::now();
        let mut groves = vec![Grove::new(
            d.clone(),
            Some(container("cid-old", "running", 10)),
        )];

        // Record an actual positive reading on cid-old.
        assert_eq!(
            note_updates(&mut groves, &id, "cid-old", Some(7), t1),
            Some(None)
        );
        assert_eq!(groves[0].updates, Some((7, t1)));
        assert_eq!(updates_cell(&groves[0]).value, "7 available");

        // Record an actual 0 updates reading on cid-old (distinct from None / not checked).
        assert_eq!(
            note_updates(&mut groves, &id, "cid-old", Some(0), t1),
            Some(Some(7))
        );
        assert_eq!(groves[0].updates, Some((0, t1)));
        assert_eq!(updates_cell(&groves[0]).value, "Up to date");

        // Stopping/restarting the SAME container preserves the reading.
        groves[0].observe_container(Some(container("cid-old", "exited", 10)));
        assert_eq!(groves[0].updates, Some((0, t1)));
        groves[0].observe_container(Some(container("cid-old", "running", 20)));
        assert_eq!(groves[0].updates, Some((0, t1)));

        // Replace container under the SAME name and definition ID: both count and timestamp clear.
        merge(
            &mut groves,
            Reconciled {
                groves: vec![Observation {
                    def: d.clone(),
                    container: Some(container("cid-new", "running", 30)),
                }],
                skipped: Vec::new(),
            },
            None,
            false,
            &NullSink,
        );
        assert_eq!(groves[0].updates, None);
        assert_eq!(updates_cell(&groves[0]).value, "Not checked");

        // A delayed/in-flight reply from cid-old is rejected cleanly.
        assert_eq!(
            note_updates(&mut groves, &id, "cid-old", Some(12), t2),
            None
        );
        assert_eq!(groves[0].updates, None);
        assert_eq!(updates_cell(&groves[0]).value, "Not checked");

        // Empty container ID is never accepted.
        assert_eq!(note_updates(&mut groves, &id, "", Some(4), t2), None);
        assert_eq!(groves[0].updates, None);

        // New container receives its own 0 updates reading.
        assert_eq!(
            note_updates(&mut groves, &id, "cid-new", Some(0), t2),
            Some(None)
        );
        assert_eq!(groves[0].updates, Some((0, t2)));
        assert_eq!(updates_cell(&groves[0]).value, "Up to date");

        // A very late reply from cid-old does not overwrite cid-new's 0 reading.
        assert_eq!(note_updates(&mut groves, &id, "cid-old", Some(9), t2), None);
        assert_eq!(groves[0].updates, Some((0, t2)));

        // An explicit None reading (unknown package manager) clears the reading to None.
        assert_eq!(
            note_updates(&mut groves, &id, "cid-new", None, t2),
            Some(Some(0))
        );
        assert_eq!(groves[0].updates, None);
        assert_eq!(updates_cell(&groves[0]).value, "Not checked");

        // Removing the container clears updates and rejects late replies.
        assert_eq!(
            note_updates(&mut groves, &id, "cid-new", Some(3), t2),
            Some(None)
        );
        groves[0].observe_container(None);
        assert_eq!(groves[0].updates, None);
        assert_eq!(note_updates(&mut groves, &id, "cid-new", Some(3), t2), None);
    }
}
