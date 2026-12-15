//! Two distinct accounts: PS1 partitions /proc, whereas the figures on a
//! group's line (and the limits it can hit) belong to its cgroup.
use std::cmp::Reverse;
use std::collections::BTreeMap;

use alder_domain::quantity::{Percent, SizeOfText, SizeText};
use alder_proc::{
    AppScope, Bytes, CgroupPath, Command, CpuLoad, Group, GroupKey, Groups, GroveCgroup, GroveKey,
    ProcError, ProcessRef, Rates, Usage, attribute, process_rates, rates_between,
};
use alder_view::{
    Chip, Figure, IconName, Label, Lead, Level, Meter, Permille, SeriesSlot, Text, Tint, Tone,
};

use crate::{Activity, MilliCores, Readings, size, size_of};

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

#[derive(Clone, Copy)]
pub(crate) struct Totals {
    pub cpu: Option<CpuLoad>,
    pub memory: Option<Bytes>,
}

pub(crate) struct Accounts {
    pub groups: Result<Groups, ProcError>,
    pub totals: BTreeMap<GroupKey, Totals>,
}

impl Readings {
    fn cpu_at(&self, path: &CgroupPath) -> Option<CpuLoad> {
        let prev = self.previous_cgroups.as_ref()?;
        let before = prev.lookup(path)?.usage;
        let after = self.cgroups.lookup(path)?.usage;
        if after.cpu < before.cpu {
            return None;
        }
        let elapsed = self.cgroups.at.saturating_sub(prev.at);
        rates_between(&before, &after, elapsed).ok().map(|r| r.cpu)
    }

    fn totals<'a>(&self, paths: impl Iterator<Item = &'a CgroupPath>) -> Totals {
        let mut totals = None;
        for path in paths {
            let cpu = self.cpu_at(path);
            let memory = self.cgroups.lookup(path).map(|r| r.usage.memory);
            totals = Some(match totals {
                None => Totals { cpu, memory },
                Some(Totals {
                    cpu: old_cpu,
                    memory: old_memory,
                }) => Totals {
                    cpu: old_cpu.zip(cpu).and_then(|(a, b)| a.checked_add(b)),
                    memory: old_memory.zip(memory).and_then(|(a, b)| a.checked_add(b)),
                },
            });
        }
        totals.unwrap_or(Totals {
            cpu: None,
            memory: None,
        })
    }

    pub(crate) fn accounts(&self) -> Accounts {
        let mut totals = BTreeMap::new();
        let mut apps = Vec::new();
        let mut groves = Vec::new();
        for (key, app) in &self.apps {
            totals.insert(GroupKey::App(key.clone()), self.totals(app.scopes.iter()));
            apps.extend(app.scopes.iter().map(|path| AppScope {
                app: key.clone(),
                cgroup: path.clone(),
            }));
        }
        for (key, grove) in &self.groves {
            totals.insert(
                GroupKey::Grove(key.clone()),
                self.totals(std::iter::once(&grove.cgroup)),
            );
            groves.push(GroveCgroup {
                grove: key.clone(),
                cgroup: grove.cgroup.clone(),
            });
        }
        Accounts {
            groups: attribute(&self.processes, &apps, &groves),
            totals,
        }
    }

    fn capacity(&self) -> u64 {
        u64::from(self.processor.cores.get()).saturating_mul(10_000)
    }

    pub(crate) fn grove_views(&self, accounts: &Accounts) -> Vec<GroveView> {
        self.groves
            .iter()
            .map(|(key, grove)| {
                let totals = accounts.totals.get(&GroupKey::Grove(key.clone()));
                let processor = totals.and_then(|t| t.cpu).map(|used| {
                    let scale = grove
                        .processor_limit
                        .map_or_else(|| self.capacity(), MilliCores::load);
                    ProcessorUse {
                        used,
                        limit: grove.processor_limit,
                        meter: meter(SeriesSlot::Processor, used.get(), scale),
                    }
                });
                let memory = totals
                    .and_then(|t| t.memory)
                    .map(|used| match grove.memory_limit {
                        Some(limit) if limit.get() != 0 => MemoryUse::Limited {
                            figure: size_of(used, limit),
                            meter: meter(SeriesSlot::Memory, used.get(), limit.get()),
                        },
                        _ => MemoryUse::Unlimited {
                            figure: size(used),
                            meter: meter(SeriesSlot::Memory, used.get(), self.memory.total.get()),
                        },
                    });
                GroveView {
                    key: key.clone(),
                    chip: Chip::Grove {
                        monogram: grove.monogram,
                        dye: grove.dye,
                        name: Text::new(key.as_str()),
                    },
                    status: Chip::Pill {
                        tone: Tone::Ok,
                        text: Text::new("Running"),
                    },
                    processor,
                    memory,
                }
            })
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
        let (title, lead, chip, detail) = match &group.key {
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
                    None,
                    detail,
                )
            }
            GroupKey::Grove(key) => {
                let grove = self.groves.get(key)?;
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
                meter(SeriesSlot::Processor, cpu.get(), axis),
            )
        });
        let memory = totals.memory.map(|bytes| {
            figure(
                size(bytes),
                meter(SeriesSlot::Memory, bytes.get(), self.row_scale.memory.get()),
            )
        });
        Some(Consumer {
            key: group.key.clone(),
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

impl MilliCores {
    pub(crate) fn load(self) -> u64 {
        u64::from(self.0.get()).saturating_mul(10)
    }
}

fn meter(slot: SeriesSlot, part: u64, whole: u64) -> Option<Meter> {
    let value = Permille::of(part, whole)?;
    let label = Label::new(format!("{}: {}", slot.token(), Percent::of(part, whole))).ok()?;
    Some(Meter {
        value,
        tint: Tint::Series(slot),
        label,
    })
}

fn figure(value: impl ToString, meter: Option<Meter>) -> Figure {
    let low = meter.as_ref().is_some_and(|m| m.value.get() < 30);
    Figure {
        text: Text::new(value.to_string()),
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
