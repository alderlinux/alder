//! The groves as the service knows them: each one's definition, its lifecycle state, what Podman
//! reports about its container and the readings taken from it. [`apply`] feeds the lifecycle
//! machine; [`merge`] reconciles with a Podman snapshot. Both decide nothing themselves: the
//! kernel's `step` and the core's reconciliation do, and jobs carry out the commands.

use crate::{jobs, Sink};
use alder_proc::series::{Range, Series};
use groves_core::definition::Definition;
use groves_core::history::{Entry, Kind};
use groves_core::reconcile::{initial_state, sync_event, Reconciled};
use groves_core::stats::{cpu_tenths_percent, memory, Memory};
use groves_core::view::{CardInput, Disk, Updates};
use groves_core::wire::{ContainerInspect, ContainerStats, ContainerSummary};
use groves_engine::Engine;
use groves_kernel::{step, Command, Event, GroveId, State};
use groves_podman::HostInfo;
use std::num::NonZeroU32;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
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
    /// readings of the old one.
    pub fn observe_container(&mut self, container: Option<ContainerSummary>) {
        let started_at = container.as_ref().map(|c| c.started_at);
        let replaced = self.container.as_ref().map(|c| &c.id) != container.as_ref().map(|c| &c.id);
        if replaced {
            self.disk_rw = None;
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

/// Remember something that happened to a grove: in memory and, with an engine, in its log.
pub fn record(groves: &mut [Grove], engine: Option<&Engine>, id: &GroveId, kind: Kind) {
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let entry = Entry { at, kind };
    if let Some(engine) = engine {
        if let Err(e) = groves_engine::append_history(&engine.paths, id.as_str(), &entry) {
            tracing::warn!("could not write the history: {e}");
        }
    }
    if let Some(g) = groves.iter_mut().find(|g| &g.def.id == id) {
        g.history.insert(0, entry);
        g.history.truncate(groves_core::history::KEEP);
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
                        if let Ok(t) = step(Some(&g.state), e) {
                            if let Some(s) = t.state {
                                g.state = s;
                            }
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
            g.history = groves_engine::load_history(&engine.paths, g.def.id.as_str());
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
    // Check updates for running groves that were never checked.
    for g in groves.iter().filter(|_| check_updates) {
        if matches!(g.state, State::Running) && g.updates.is_none() {
            jobs::check_updates(
                engine.clone(),
                sink.clone(),
                g.def.id.clone(),
                g.def.name.to_string(),
            );
        }
    }
}
