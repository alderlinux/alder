//! Two distinct accounts: PS1 partitions /proc, whereas the figures on a
//! group's line (and the limits it can hit) belong to its cgroup.
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use alder_domain::quantity::{Percent, SizeOfText, SizeText};
use alder_proc::{
    AppKey, AppScope, Bytes, BytesPerSec, CgroupPath, Command, CpuLoad, Group, GroupKey, Groups,
    GroveCgroup, GroveKey, ProcError, ProcRecord, ProcessRef, Rates, Usage, attribute,
    process_rates, rates_between,
};
use alder_view::{
    Chip, Figure, IconName, Label, Lead, Level, Meter, Permille, SeriesSlot, Text, Tint, Tone,
};

use crate::{Activity, MilliCores, Readings, size, size_of};

fn is_hex_64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// If `path` lies inside an unambiguously identified Podman container cgroup,
/// return the container's own cgroup prefix (stripping children such as `/container`).
///
/// Recognises:
/// - systemd manager: `libpod-<64 hex digits>.scope` (`libpod-conmon-*` does not match)
/// - cgroupfs manager: `<64 hex digits>`
///
/// Never guesses a container or grove from a human name or unknown cgroup shape.
#[must_use]
pub fn container_cgroup(path: &CgroupPath) -> Option<CgroupPath> {
    let segments = path.segments();
    let index = segments.iter().position(|segment| {
        is_hex_64(segment)
            || segment
                .strip_prefix("libpod-")
                .and_then(|rest| rest.strip_suffix(".scope"))
                .is_some_and(is_hex_64)
    })?;
    let prefix = segments.get(..=index)?;
    CgroupPath::parse(&format!("/{}", prefix.join("/"))).ok()
}

/// Identity of one process group in Monitor's view (PS1 + MN4).
/// Keeps unnamed containers (`Other`) distinct from named groves, host apps and System.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ProcessGroup {
    /// A host application by desktop identity.
    App(AppKey),
    /// A running grove identified by Groves.
    Grove(GroveKey),
    /// Unambiguously identified containers whose grove name and limits are unknown.
    Other,
    /// Everything else on the host.
    System,
}

/// One group in [`Partition`], with its exact process members and summed usage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartitionGroup {
    /// Group identity.
    pub key: ProcessGroup,
    /// Processes attributed to this group.
    pub members: Vec<ProcRecord>,
    /// Exact checked sum of `members`' usages.
    pub usage: Usage,
    /// For [`ProcessGroup::Other`], per-container process counts in descending order.
    pub container_counts: Vec<usize>,
}

/// Complete process partition across apps, named groves, unnamed containers (`Other`) and System.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Partition {
    /// All groups present in this partition.
    pub groups: Vec<PartitionGroup>,
}

impl Partition {
    /// Look up one group by identity.
    #[must_use]
    pub fn get(&self, key: &ProcessGroup) -> Option<&PartitionGroup> {
        self.groups.iter().find(|g| &g.key == key)
    }

    /// Checked sum of every group's usage; `None` on overflow.
    #[must_use]
    pub fn total(&self) -> Option<Usage> {
        self.groups
            .iter()
            .try_fold(Usage::ZERO, |acc, g| acc.checked_add(&g.usage))
    }

    /// Total number of process memberships across all groups.
    #[must_use]
    pub fn process_count(&self) -> usize {
        self.groups.iter().map(|g| g.members.len()).sum()
    }

    /// Every group containing `process` (invariant MN4/PS1: always length 1 for any snapshot member).
    #[must_use]
    pub fn owners_of(&self, process: ProcessRef) -> Vec<&ProcessGroup> {
        self.groups
            .iter()
            .flat_map(|g| {
                g.members
                    .iter()
                    .filter(move |p| p.process == process)
                    .map(move |_| &g.key)
            })
            .collect()
    }
}

/// The process partition after ranking the apps and groves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Consumers {
    /// Up to six groups, busiest first.
    pub using_most: Vec<Consumer>,
    /// System and everything below the cut, so the visible rows plus this
    /// remainder still account for every process. None on sum overflow.
    pub other_processes: Option<Usage>,
}

/// One row in “Using the most”.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Consumer {
    /// Stable group identity, independent of the title.
    pub key: GroupKey,
    /// App display name or grove name.
    pub title: Text,
    /// Application icon or distribution tile.
    pub lead: Lead,
    /// Theme name supplied by the installed app, not a kit symbol.
    pub desktop_icon: Option<alder_apps::IconName>,
    /// The Grove tag, absent for apps.
    pub chip: Option<Chip>,
    /// Facts for the secondary line.
    pub detail: Detail,
    /// Current share of host capacity from the cgroup counters.
    pub processor: Option<Figure>,
    /// Memory charged to the cgroup.
    pub memory: Option<Figure>,
    /// Sum of attributed process usage for PS1, not the cgroup figure.
    pub process_total: Usage,
}

/// Secondary line of a consumer row, with counts for pluralisation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Detail {
    /// App windows or tabs, and its process count.
    App {
        /// Reported browser tabs.
        tabs: Option<u32>,
        /// Reported windows.
        windows: Option<u32>,
        /// Multiple processes worth calling out.
        processes: Option<usize>,
    },
    /// The grove job and the work underneath it.
    Grove {
        /// Short initiating command, shown separately from its workers.
        command: Option<Command>,
        /// Distinct worker commands in descending processor order.
        busiest: Vec<ProcessSummary>,
        /// Explicit idle evidence not contradicted by a saturated quota.
        idle: bool,
        /// Additional context when a single command is shown.
        processes: Option<usize>,
    },
}

/// A command and the number of its instances in this grove.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessSummary {
    /// The recorded process command.
    pub command: Command,
    /// Multiplicity, including the first instance.
    pub count: usize,
}

/// A running grove in the limits card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroveView {
    /// Target for opening the grove.
    pub key: GroveKey,
    /// Monogram, dye and name.
    pub chip: Chip,
    /// Running pill.
    pub status: Chip,
    /// Absent until both CPU counters are available.
    pub processor: Option<ProcessorUse>,
    /// Absent when the cgroup could not be read.
    pub memory: Option<MemoryUse>,
}

/// Measured CPU use and optional quota, in their original units.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessorUse {
    /// In hundredths of a percent of one core. Keep even sub-tenth use.
    pub used: CpuLoad,
    /// None means “of the host's cores”, not a quota equal to that size.
    pub limit: Option<MilliCores>,
    /// Relative to the quota, or host capacity when unlimited.
    pub meter: Option<Meter>,
}

/// Memory charged to a grove, with or without a cap.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MemoryUse {
    /// A cap was set in Groves.
    Limited {
        /// Used and limit in the same unit.
        figure: SizeOfText,
        /// Fraction of the cap.
        meter: Option<Meter>,
    },
    /// The no-limit message.
    Unlimited {
        /// Memory in use alone.
        figure: SizeText,
        /// Fraction of host capacity, not a limit.
        meter: Option<Meter>,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Totals {
    pub cpu: Option<CpuLoad>,
    pub memory: Option<Bytes>,
    pub disk: Option<BytesPerSec>,
    pub network: Option<BytesPerSec>,
}

impl Totals {
    pub(crate) fn between(before: Option<(Usage, alder_proc::Millis)>, after: Usage) -> Self {
        let mut result = Self {
            memory: Some(after.memory),
            ..Self::default()
        };
        if let Some((old, elapsed)) = before
            && let Ok(rates) = rates_between(&old, &after, elapsed)
        {
            result.cpu = (after.cpu >= old.cpu).then_some(rates.cpu);
            if after.read >= old.read && after.written >= old.written {
                result.disk = rates
                    .read
                    .zip(rates.written)
                    .and_then(|(r, w)| r.checked_add(w));
            }
            if after.net_rx >= old.net_rx && after.net_tx >= old.net_tx {
                result.network = rates
                    .net_rx
                    .zip(rates.net_tx)
                    .and_then(|(r, w)| r.checked_add(w));
            }
        }
        result
    }

    // Never report a partial total for a command or a multi-scope app.
    pub(crate) fn plus(self, other: Self) -> Self {
        Self {
            cpu: self.cpu.zip(other.cpu).and_then(|(a, b)| a.checked_add(b)),
            memory: self
                .memory
                .zip(other.memory)
                .and_then(|(a, b)| a.checked_add(b)),
            disk: self
                .disk
                .zip(other.disk)
                .and_then(|(a, b)| a.checked_add(b)),
            network: self
                .network
                .zip(other.network)
                .and_then(|(a, b)| a.checked_add(b)),
        }
    }
}

pub(crate) struct Accounts {
    pub groups: Result<Groups, ProcError>,
    pub partition: Result<Partition, ProcError>,
    pub totals: BTreeMap<GroupKey, Totals>,
    pub other_totals: Totals,
}

impl Readings {
    /// Complete process partition through apps, named groves, unnamed containers (`Other`)
    /// and System (PS1 + MN4).
    ///
    /// # Errors
    /// Propagates [`ProcError`] on snapshot usage overflow.
    pub fn partition(&self) -> Result<Partition, ProcError> {
        self.accounts().partition
    }

    fn counters(&self, path: &CgroupPath) -> Totals {
        let Some(after) = self.cgroups.lookup(path) else {
            return Totals::default();
        };
        let before = self.previous_cgroups.as_ref().and_then(|prev| {
            Some((
                prev.lookup(path)?.usage,
                self.cgroups.at.saturating_sub(prev.at),
            ))
        });
        Totals::between(before, after.usage)
    }

    fn totals(&self, owner: &GroupKey, scopes: &BTreeMap<&CgroupPath, GroupKey>) -> Totals {
        let mut totals = None;
        for (&path, key) in scopes {
            if key != owner {
                continue;
            }
            // Cgroup counters include every descendant. A parent's figures
            // cannot be attributed to it alone if another owner is inside;
            // suppress the aggregate rather than show a partial sum.
            if scopes
                .iter()
                .any(|(child, other)| other != owner && child.starts_with(path))
            {
                return Totals::default();
            }
            // Nested scopes of the same app are covered by its outer scope.
            if scopes
                .iter()
                .any(|(&outer, other)| other == owner && outer != path && path.starts_with(outer))
            {
                continue;
            }
            let current = self.counters(path);
            totals = Some(totals.map_or(current, |old| current.plus(old)));
        }
        totals.unwrap_or_default()
    }

    fn other_container_totals(&self, container_scopes: &BTreeSet<CgroupPath>) -> Totals {
        let mut totals = None;
        for path in container_scopes {
            if container_scopes
                .iter()
                .any(|outer| outer != path && path.starts_with(outer))
            {
                continue;
            }
            let current = self.counters(path);
            totals = Some(totals.map_or(current, |old| current.plus(old)));
        }
        totals.unwrap_or_default()
    }

    pub(crate) fn accounts(&self) -> Accounts {
        let mut scopes = BTreeMap::new();
        let mut apps = Vec::new();
        let mut groves = Vec::new();
        // Match attribute's first-owner tie break. An app launched inside
        // a grove or container belongs to that grove/container, including in the partition.
        for (key, grove) in &self.groves.running {
            scopes
                .entry(&grove.cgroup)
                .or_insert_with(|| GroupKey::Grove(key.clone()));
            groves.push(GroveCgroup {
                grove: key.clone(),
                cgroup: grove.cgroup.clone(),
            });
        }
        for (key, app) in &self.apps {
            for path in &app.scopes {
                if self
                    .groves
                    .running
                    .values()
                    .any(|g| path.starts_with(&g.cgroup))
                    || container_cgroup(path).is_some()
                {
                    continue;
                }
                scopes
                    .entry(path)
                    .or_insert_with(|| GroupKey::App(key.clone()));
                apps.push(AppScope {
                    app: key.clone(),
                    cgroup: path.clone(),
                });
            }
        }
        let totals = self
            .apps
            .keys()
            .cloned()
            .map(GroupKey::App)
            .chain(self.groves.running.keys().cloned().map(GroupKey::Grove))
            .map(|owner| {
                let totals = self.totals(&owner, &scopes);
                (owner, totals)
            })
            .collect();
        let groups = attribute(&self.processes, &apps, &groves);
        let mut other_scopes = BTreeSet::new();
        let partition = match &groups {
            Ok(attributed) => build_partition(attributed, &mut other_scopes),
            Err(error) => Err(error.clone()),
        };
        let other_totals = self.other_container_totals(&other_scopes);
        Accounts {
            groups,
            partition,
            totals,
            other_totals,
        }
    }

    pub(crate) fn capacity(&self) -> u64 {
        u64::from(self.processor.cores.get()).saturating_mul(10_000)
    }

    pub(crate) fn grove_views(&self, accounts: &Accounts) -> Vec<GroveView> {
        self.groves
            .running
            .iter()
            .map(|(key, grove)| {
                let totals = accounts.totals.get(&GroupKey::Grove(key.clone()));
                let processor = totals.and_then(|t| t.cpu).map(|used| {
                    let scale = grove
                        .processor_limit
                        .map_or_else(|| self.capacity(), MilliCores::load);
                    let share = Percent::of(used.get(), scale);
                    let reading = if grove.processor_limit.is_some() {
                        format!("{share} of limit")
                    } else {
                        share.to_string()
                    };
                    ProcessorUse {
                        used,
                        limit: grove.processor_limit,
                        meter: meter(SeriesSlot::Processor, used.get(), scale, reading),
                    }
                });
                let memory = totals
                    .and_then(|t| t.memory)
                    .map(|used| match grove.memory_limit {
                        Some(limit) if limit.get() != 0 => {
                            let figure = size_of(used, limit);
                            MemoryUse::Limited {
                                figure,
                                meter: meter(SeriesSlot::Memory, used.get(), limit.get(), figure),
                            }
                        }
                        _ => {
                            let figure = size(used);
                            MemoryUse::Unlimited {
                                figure,
                                meter: meter(
                                    SeriesSlot::Memory,
                                    used.get(),
                                    self.memory.total.get(),
                                    figure,
                                ),
                            }
                        }
                    });
                GroveView {
                    key: key.clone(),
                    chip: Chip::Grove {
                        monogram: grove.monogram,
                        dye: grove.dye,
                        name: Text::new(key.as_str()),
                    },
                    status: if self.groves.updating.contains(key) {
                        Chip::Pill {
                            tone: Tone::Info,
                            text: Text::new("Updating"),
                        }
                    } else {
                        Chip::Pill {
                            tone: Tone::Ok,
                            text: Text::new("Running"),
                        }
                    },
                    processor,
                    memory,
                }
            })
            .chain(self.groves.inactive.iter().cloned())
            .collect()
    }

    pub(crate) fn consumers(&self, accounts: &Accounts) -> Result<Consumers, ProcError> {
        let groups = accounts.groups.as_ref().map_err(Clone::clone)?;
        let rates = self
            .previous_processes
            .as_ref()
            .and_then(|p| process_rates(p, &self.processes).ok());
        let mut ranked: Vec<_> = groups
            .groups
            .iter()
            .filter_map(|group| {
                let totals = accounts.totals.get(&group.key)?;
                Some((group, totals))
            })
            .collect();
        // Unread rates last. At the same rate list groves before apps and
        // use stable identities, never translated titles or insertion order.
        ranked.sort_by_key(|(g, t)| (Reverse(t.cpu), matches!(g.key, GroupKey::App(_)), &g.key));
        let using_most = ranked
            .iter()
            .take(6)
            .filter_map(|(group, t)| self.consumer(group, t, rates.as_ref()))
            .collect();
        let other_processes = groups.get(&GroupKey::System).and_then(|system| {
            ranked
                .iter()
                .skip(6)
                .try_fold(system.usage, |total, (g, _)| total.checked_add(&g.usage))
        });
        Ok(Consumers {
            using_most,
            other_processes,
        })
    }

    fn consumer(
        &self,
        group: &Group,
        totals: &Totals,
        rates: Option<&BTreeMap<ProcessRef, Rates>>,
    ) -> Option<Consumer> {
        let (title, lead, desktop_icon, chip, detail) = match &group.key {
            GroupKey::System => return None,
            GroupKey::App(key) => {
                let app = self.apps.get(key)?;
                let detail = Detail::App {
                    tabs: app.tabs,
                    windows: app.windows,
                    processes: (group.members.len() > 1).then_some(group.members.len()),
                };
                (
                    app.name.clone(),
                    app.icon.clone().map_or(Lead::None, Lead::App),
                    app.desktop_icon.clone(),
                    None,
                    detail,
                )
            }
            GroupKey::Grove(key) => {
                let grove = self.groves.running.get(key)?;
                let chip = Chip::Tag {
                    icon: IconName::new("boxes").ok(),
                    text: Text::new("Grove"),
                };
                let activity = match &grove.activity {
                    Activity::Idle
                        if totals
                            .cpu
                            .zip(grove.processor_limit)
                            .is_some_and(|(cpu, limit)| cpu.get() >= limit.load()) =>
                    {
                        &Activity::Unknown
                    }
                    Activity::Build { started, .. } if *started > self.now => &Activity::Unknown,
                    Activity::Idle | Activity::Build { .. } | Activity::Unknown => &grove.activity,
                };
                (
                    Text::new(key.as_str()),
                    Lead::Grove(grove.monogram, grove.dye),
                    None,
                    Some(chip),
                    grove_detail(group, activity, rates),
                )
            }
        };
        let processor = totals.cpu.map(|cpu| {
            // A permille of a core is ten units of CpuLoad. Scale before
            // rounding the displayed percentage, especially for small rates.
            let axis = u64::from(self.row_scale.processor.get())
                .saturating_mul(u64::from(self.processor.cores.get()))
                .saturating_mul(10);
            figure(
                Percent::of(cpu.get(), self.capacity()),
                SeriesSlot::Processor,
                cpu.get(),
                axis,
            )
        });
        let memory = totals.memory.map(|bytes| {
            figure(
                size(bytes),
                SeriesSlot::Memory,
                bytes.get(),
                self.row_scale.memory.get(),
            )
        });
        Some(Consumer {
            key: group.key.clone(),
            desktop_icon,
            title,
            lead,
            chip,
            detail,
            processor,
            memory,
            process_total: group.usage,
        })
    }
}

fn build_partition(
    attributed: &Groups,
    other_scopes: &mut BTreeSet<CgroupPath>,
) -> Result<Partition, ProcError> {
    let mut groups = Vec::new();
    for group in &attributed.groups {
        match &group.key {
            GroupKey::App(key) => groups.push(PartitionGroup {
                key: ProcessGroup::App(key.clone()),
                members: group.members.clone(),
                usage: group.usage,
                container_counts: Vec::new(),
            }),
            GroupKey::Grove(key) => groups.push(PartitionGroup {
                key: ProcessGroup::Grove(key.clone()),
                members: group.members.clone(),
                usage: group.usage,
                container_counts: Vec::new(),
            }),
            GroupKey::System => {
                let mut other_members = Vec::new();
                let mut other_usage = Usage::ZERO;
                let mut by_scope: BTreeMap<CgroupPath, usize> = BTreeMap::new();
                let mut system_members = Vec::new();
                let mut system_usage = Usage::ZERO;
                for member in &group.members {
                    if let Some(scope) = container_cgroup(&member.cgroup) {
                        other_usage = other_usage
                            .checked_add(&member.usage)
                            .ok_or(ProcError::Overflow)?;
                        let count = by_scope.entry(scope.clone()).or_default();
                        *count = count.saturating_add(1);
                        other_scopes.insert(scope);
                        other_members.push(member.clone());
                    } else {
                        system_usage = system_usage
                            .checked_add(&member.usage)
                            .ok_or(ProcError::Overflow)?;
                        system_members.push(member.clone());
                    }
                }
                if !other_members.is_empty() {
                    let mut container_counts: Vec<usize> = by_scope.into_values().collect();
                    container_counts.sort_by_key(|&n| Reverse(n));
                    groups.push(PartitionGroup {
                        key: ProcessGroup::Other,
                        members: other_members,
                        usage: other_usage,
                        container_counts,
                    });
                }
                groups.push(PartitionGroup {
                    key: ProcessGroup::System,
                    members: system_members,
                    usage: system_usage,
                    container_counts: Vec::new(),
                });
            }
        }
    }
    Ok(Partition { groups })
}

impl MilliCores {
    pub(crate) fn load(self) -> u64 {
        u64::from(self.0.get()).saturating_mul(10)
    }
}

fn meter(
    slot: SeriesSlot,
    part: u64,
    whole: u64,
    reading: impl std::fmt::Display,
) -> Option<Meter> {
    let value = Permille::of(part, whole)?;
    let label = Label::new(format!("{}: {reading}", slot.token())).ok()?;
    Some(Meter {
        value,
        tint: Tint::Series(slot),
        label,
    })
}

fn figure(value: impl ToString, slot: SeriesSlot, part: u64, axis: u64) -> Figure {
    // The bar is comparative. Announce the reading, not the bar's fill.
    let text = Text::new(value.to_string());
    let meter = meter(slot, part, axis, text.as_str());
    let low = meter.as_ref().is_some_and(|m| m.value.get() < 30);
    Figure {
        text,
        sub: None,
        meter,
        level: if low { Level::Low } else { Level::Normal },
    }
}

fn grove_detail(
    group: &Group,
    activity: &Activity,
    rates: Option<&BTreeMap<ProcessRef, Rates>>,
) -> Detail {
    let build = match activity {
        Activity::Build { process, .. } => group.members.iter().find(|m| m.process == *process),
        Activity::Unknown | Activity::Idle => None,
    };
    let mut commands = BTreeMap::new();
    for member in &group.members {
        if Some(member) == build {
            continue;
        }
        let entry = commands.entry(&member.command).or_insert((0usize, 0u64));
        entry.0 = entry.0.saturating_add(1);
        if let Some(rate) = rates.and_then(|r| r.get(&member.process)) {
            entry.1 = entry.1.saturating_add(rate.cpu.get());
        }
    }
    let mut commands: Vec<_> = commands.into_iter().collect();
    commands.sort_by_key(|(_, (_, load))| Reverse(*load));
    let count = group.members.len();
    let busiest = commands
        .into_iter()
        .filter(|(_, (_, load))| *load != 0 || count == 1)
        .take(if build.is_some() { 2 } else { 3 })
        .map(|(cmd, (count, _))| ProcessSummary {
            command: cmd.clone(),
            count,
        })
        .collect::<Vec<_>>();
    let idle = matches!(activity, Activity::Idle);
    let processes = (!idle && build.is_none() && busiest.len() < 2 && count > 1).then_some(count);
    Detail::Grove {
        command: build.map(|m| m.command.clone()),
        busiest,
        idle,
        processes,
    }
}
