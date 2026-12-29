//! A window's minute of readings. Only the immediately preceding counters
//! can establish a rate; an interrupted source starts a new trace.
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::num::NonZeroU32;

use alder_apps::AppEntry;
use alder_domain::{Millis, Timestamp};
use alder_proc::machine::{
    CgroupCpusets, MachineReading, ProcessDetails, ProcessFolders, Sensor, disk_rates, machine_use,
    network_rates,
};
use alder_proc::series::{Range, Series};
use alder_proc::{
    AppKey, Bytes, BytesPerSec, CgroupPath, CgroupSnapshot, Command, ProcRecord, ProcSnapshot,
    app_from_unit,
};
use alder_view::{Permille, Text};

use crate::{
    App, Battery, Draw, Network, OverviewView, Processor, Readings, RowScale, Storage, overview,
    power::PowerProfileSnapshot,
};

/// A single observation. The three counters have independent monotonic stamps.
pub struct Sample {
    /// Global counters, never inferred from individual processes.
    pub machine: MachineReading,
    /// Process identities and their scope membership.
    pub processes: ProcSnapshot,
    /// Owner and thread counts keyed by PID and start time.
    pub details: ProcessDetails,
    pub folders: ProcessFolders,
    /// Effective CPU sets, not quotas.
    pub cpusets: CgroupCpusets,
    /// The cgroup controller can be unavailable independently of /proc.
    pub scopes: Option<CgroupSnapshot>,
    /// Running scopes, limits and inactive entries, or unavailable.
    pub groves: crate::Directory,
    /// Charge and optional time to empty.
    pub battery: Option<Battery>,
    /// Active and offered power modes from `power-profiles-daemon`.
    pub power_profile: Option<PowerProfileSnapshot>,
    /// The connected Wi-Fi network's name.
    pub wifi: Option<String>,
    /// Mounted drives, the one with the user's files first.
    pub drives: Vec<crate::storage::Drive>,
    /// Used and total space on the system volume.
    pub capacity: Option<(Bytes, Bytes)>,
    /// Monitor's own user, where known.
    pub viewer: Option<alder_proc::machine::Uid>,
    /// Resolved UID-to-username table from the edge.
    pub owner_names: BTreeMap<alder_proc::machine::Uid, Text>,
    /// Wall time is for ages, not rates.
    pub now: Timestamp,
}

/// The catalogue is refreshed independently from the one-second counters.
#[derive(Default)]
pub struct Sampler {
    catalogue: BTreeMap<AppKey, AppEntry>,
    startup: Option<u32>,
    previous: Option<(MachineReading, ProcSnapshot, CgroupSnapshot)>,
    minute: crate::processor::ProcessorMinute,
    memory_minute: crate::memory::MemoryMinute,
    graphics_minute: crate::graphics::GraphicsMinute,
    power_minute: crate::power::PowerMinute,
    cpu: Trace,
    down: Trace,
    up: Trace,
    written: Trace,
    read: Trace,
    links: BTreeMap<String, (Trace, Trace)>,
}

struct Trace(Series);

impl Default for Trace {
    fn default() -> Self {
        Self(Series::new(Range::Minute))
    }
}

impl Trace {
    fn record(&mut self, value: Option<u64>) {
        if let Some(v) = value {
            self.0.push(v);
        } else {
            *self = Self::default();
        }
    }

    fn points(&self, scale: u64) -> Vec<Permille> {
        self.0
            .values()
            .into_iter()
            .filter_map(|n| Permille::of(n, scale.max(1)))
            .collect()
    }
}

impl Sampler {
    /// Replace, rather than accumulate, installed names and startup entries.
    pub fn catalogue(&mut self, entries: Vec<AppEntry>, startup: Option<u32>) {
        self.catalogue = entries
            .into_iter()
            .map(|e| (AppKey::new(e.id.as_str()), e))
            .collect();
        self.startup = startup;
    }

    fn apps(&self, processes: &ProcSnapshot, groves: &crate::Directory) -> BTreeMap<AppKey, App> {
        let mut apps = BTreeMap::new();
        for process in processes.records() {
            if groves
                .running
                .values()
                .any(|g| process.cgroup.starts_with(&g.cgroup))
                || crate::container_cgroup(&process.cgroup).is_some()
            {
                continue;
            }
            // A process may be several subgroups below its app unit. Match
            // the scope itself, not a child with only part of the usage.
            let segments = process.cgroup.segments();
            let Some((i, key)) = segments
                .iter()
                .enumerate()
                .rev()
                .find_map(|(i, s)| app_from_unit(s).map(|key| (i, key)))
            else {
                continue;
            };
            let Some(prefix) = segments.get(..=i) else {
                continue;
            };
            let Ok(path) = CgroupPath::parse(&format!("/{}", prefix.join("/"))) else {
                continue;
            };
            let entry = self.catalogue.get(&key);
            let name = entry.map_or(key.as_str(), |e| e.name.as_str());
            let app = apps.entry(key.clone()).or_insert_with(|| App {
                scopes: Default::default(),
                name: Text::new(name),
                icon: None,
                desktop_icon: entry.and_then(|e| e.icon.clone()),
                windows: None,
                tabs: None,
            });
            app.scopes.insert(path);
        }
        apps
    }

    /// Apply a completed observation, or `None` for a failed poll. Neither
    /// the previous window's figures nor a synthetic zero survive a failure.
    pub fn step(&mut self, event: Option<Sample>) -> Option<OverviewView> {
        let Some(sample) = event.filter(|s| !s.machine.processor.cores.is_empty()) else {
            self.previous = None;
            self.minute = Default::default();
            self.memory_minute.reset();
            self.graphics_minute.reset();
            self.power_minute.reset();
            self.cpu = Trace::default();
            self.down = Trace::default();
            self.up = Trace::default();
            return None;
        };
        let host = sample.machine;
        // From here on a process is named by its program alone: its arguments
        // may hold credentials, and no page shows or searches them.
        let at = sample.processes.at();
        let processes = ProcSnapshot::new(
            at,
            sample
                .processes
                .records()
                .iter()
                .map(|r| ProcRecord {
                    command: Command::new(&crate::apps::program(r.command.as_str())),
                    ..r.clone()
                })
                .collect(),
        )
        .ok()?;
        let cores = NonZeroU32::new(u32::try_from(host.processor.cores.len()).ok()?)?;
        // If a whole tick was missed, restart rather than draw a line
        // spanning the unobserved interval.
        let had_previous = self.previous.is_some();
        let prior = self.previous.take().filter(|(m, _, _)| {
            let gap = host.at.saturating_sub(m.at).get();
            gap > 0 && gap < Range::Minute.step().get().saturating_mul(2)
        });
        let had_gap = had_previous && prior.is_none();
        if had_gap {
            self.memory_minute.reset();
            self.power_minute.reset();
        }
        let before = prior.as_ref().map(|p| &p.0);
        let graphics = self.graphics_minute.record(&host, had_gap);
        let draw = host.power.map(|power| Draw { power });
        self.power_minute.record(host.power);
        let draw_history = self.power_minute.values();
        let busy = before
            .and_then(|m| machine_use(&m.processor, &host.processor))
            .and_then(|load| Permille::of(load.get(), 10_000));
        self.cpu.record(busy.map(|p| u64::from(p.get())));
        let network = self.network(before, &host);
        let links = self.links(before, &host, sample.wifi.as_deref());
        self.minute.record_cores(
            before.map(|m| &m.processor),
            &host.processor,
            sample.cpusets,
        );
        self.minute.threads = crate::processor::thread_total(&processes, &sample.details);
        let processor = Processor {
            minute: Default::default(),
            name: None,
            cores,
            busy,
            speed: host.processor.speed,
            temperature: host
                .temperatures
                .iter()
                .find(|t| t.sensor == Sensor::Processor)
                .map(|t| t.value),
            uptime: host.processor.uptime.map(|v| Millis(v.get())),
            history: self.cpu.points(1000),
        };
        let transfers = before.and_then(|m| disk_rates(m, &host).ok().flatten());
        let written = transfers.and_then(|r| r.written);
        let read = transfers.and_then(|r| r.read);
        self.written.record(written.map(BytesPerSec::get));
        self.read.record(read.map(BytesPerSec::get));
        let disk = crate::storage::Transfers {
            written,
            read,
            written_history: self.written.0.values(),
            read_history: self.read.0.values(),
        };
        let activity = transfers.and_then(|r| r.read?.checked_add(r.written?));
        let measured =
            host.storage.is_some() || sample.capacity.is_some() || !sample.drives.is_empty();
        let storage = measured.then_some(Storage {
            activity,
            capacity: sample.capacity,
        });
        let (previous_processes, previous_cgroups) = prior.map(|(_, p, c)| (p, c)).unzip();
        let mut readings = Readings {
            details: sample.details,
            owner_names: sample.owner_names,
            folders: sample.folders,
            viewer: sample.viewer,
            processor,
            memory: host.memory.clone(),
            memory_minute: Default::default(),
            network,
            storage,
            links,
            disk,
            drives: sample.drives,
            battery: sample.battery,
            graphics,
            draw,
            draw_history,
            power_profile: sample.power_profile,
            release: None,
            startup_apps: self.startup,
            tasks: BTreeMap::new(),
            apps: self.apps(&processes, &sample.groves),
            groves: sample.groves,
            processes,
            previous_processes,
            previous_cgroups,
            cgroups: sample.scopes.unwrap_or_else(|| CgroupSnapshot {
                at: host.at,
                cgroups: Vec::new(),
            }),
            quiet: false,
            now: sample.now,
            row_scale: RowScale {
                processor: Permille::FULL,
                memory: host.memory.total,
            },
        };
        let accounts = readings.accounts();
        self.minute.record_groups(&readings, &accounts);
        self.memory_minute.record(&readings, &accounts);
        readings.processor.minute = std::mem::take(&mut self.minute);
        readings.memory_minute = std::mem::take(&mut self.memory_minute);
        let view = overview::with_accounts(&readings, accounts);
        self.minute = readings.processor.minute;
        self.memory_minute = readings.memory_minute;
        self.previous = Some((host, readings.processes, readings.cgroups));
        Some(view)
    }

    /// Each connection on its own: a counter that goes back, or an interface
    /// that goes away, ends that history and no other.
    fn links(
        &mut self,
        before: Option<&MachineReading>,
        host: &MachineReading,
        wifi: Option<&str>,
    ) -> Vec<crate::network::Traffic> {
        let rates = before
            .and_then(|m| network_rates(m, host).ok())
            .unwrap_or_default();
        self.links
            .retain(|name, _| host.network.iter().any(|n| &n.name == name));
        let mut found: Vec<_> = host
            .network
            .iter()
            .filter(|n| !crate::network::plumbing(&n.name))
            .collect();
        // The busiest since boot first: the one shown until another is chosen.
        found.sort_by_key(|n| {
            (
                std::cmp::Reverse(n.received.get().saturating_add(n.sent.get())),
                n.name.clone(),
            )
        });
        found
            .into_iter()
            .map(|n| {
                let rate = rates.iter().find(|r| r.name == n.name);
                let down = rate.and_then(|r| r.received);
                let up = rate.and_then(|r| r.sent);
                let (received, sent) = self.links.entry(n.name.clone()).or_default();
                received.record(down.map(BytesPerSec::get));
                sent.record(up.map(BytesPerSec::get));
                crate::network::Traffic {
                    interface: n.name.clone(),
                    name: wifi.filter(|_| n.name.starts_with("wl")).map(str::to_owned),
                    down,
                    up,
                    down_history: received.0.values(),
                    up_history: sent.0.values(),
                }
            })
            .collect()
    }

    fn network(
        &mut self,
        before: Option<&MachineReading>,
        host: &MachineReading,
    ) -> Option<Network> {
        // The machine port omits loopback. Avoid reporting a partial total
        // during hotplug or when even one counter goes backwards.
        let rates = before
            .filter(|m| m.network.len() == host.network.len() && !host.network.is_empty())
            .and_then(|m| network_rates(m, host).ok())
            .filter(|r| r.len() == host.network.len());
        let down = rates.as_ref().and_then(|rs| {
            rs.iter()
                .try_fold(BytesPerSec::new(0), |a, r| a.checked_add(r.received?))
        });
        let up = rates.as_ref().and_then(|rs| {
            rs.iter()
                .try_fold(BytesPerSec::new(0), |a, r| a.checked_add(r.sent?))
        });
        self.down.record(down.map(BytesPerSec::get));
        self.up.record(up.map(BytesPerSec::get));
        if host.network.is_empty() {
            return None;
        }
        let axis = self.down.0.peak().max(self.up.0.peak()).unwrap_or(1);
        Some(Network {
            name: None,
            connection: None,
            down,
            up,
            down_history: self.down.points(axis),
            up_history: self.up.points(axis),
        })
    }
}
