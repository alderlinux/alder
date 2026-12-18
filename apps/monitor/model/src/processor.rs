//! The processor minute. The machine owns the top of the stack; cgroup
//! counters divide it up, never the sum of a changing set of processes.
#[cfg(test)]
mod tests;

use crate::{Grove, MilliCores, Readings, groups::Accounts};
use alder_domain::{Percent, quantity::DurationText};
use alder_proc::machine::{
    CgroupCpusets, CoreSet, Megahertz, ProcessDetails, ProcessorReading, core_uses,
};
use alder_proc::series::{Range, Series, StackedSeries};
use alder_proc::{AppKey, CgroupPath, GroupKey, GroveKey, ProcSnapshot};
use alder_view::{Chip, Core, CoreGrid, Label, Permille, SeriesSlot, Text, ViewError};

/// Window-local history plus the optional sources that accompany the latest tick.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProcessorMinute {
    pub(crate) stack: Option<StackedSeries>,
    pub(crate) cores: Vec<Series>,
    pub(crate) cpusets: CgroupCpusets,
    pub(crate) threads: Option<u64>,
    pub(crate) max_speed: Option<Megahertz>,
    pub(crate) annotation: Option<Text>,
}

/// Processor page details, alongside the Overview's shared machine readings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessorPage {
    /// Bottom first. With no trustworthy split, use the machine trace alone.
    pub bands: Vec<Band>,
    /// Measured per-core histories.
    pub grid: CoreGrid,
    /// A grove restriction, not inferred from the load.
    pub affinity: Option<Affinity>,
    /// Full compact duration; the sidebar keeps just the days on multi-day runs.
    pub uptime: Option<DurationText>,
    /// Processes in the current snapshot.
    pub processes: usize,
    /// Only when every process supplied its detail.
    pub threads: Option<u64>,
    /// Hardware maximum, not a maximum observed in the chart.
    pub max_speed: Option<Megahertz>,
    /// A known event in the displayed history.
    pub annotation: Option<Text>,
}

/// One series of non-cumulative layer heights and its legend key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Band {
    /// Group role, independent of the displayed text.
    pub key: GroupKey,
    /// Measured share of the machine.
    pub series: alder_view::Series,
    /// A named grove, never an app or the system.
    pub chip: Option<Chip>,
    /// Most recent point, formatted for the legend.
    pub load: Percent,
}

/// A cpuset restricts *where* a grove can run. A quota restricts only how much.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Affinity {
    /// The allowed core numbers, one-based like the cards.
    Restricted {
        /// The grove identified by Groves.
        chip: Chip,
        /// One-based CPU numbers for the caption.
        numbers: Text,
    },
    /// CPU time limit, independent of whether the permitted CPUs are known.
    Quota {
        /// The grove identified by Groves.
        grove: GroveKey,
        /// CPU time allowed by Groves.
        limit: MilliCores,
        /// Both effective sets were measured and match.
        all_cores_confirmed: bool,
    },
}

pub(crate) fn thread_total(snapshot: &ProcSnapshot, details: &ProcessDetails) -> Option<u64> {
    if snapshot.records().is_empty() {
        return None;
    }
    snapshot.records().iter().try_fold(0u64, |sum, record| {
        let threads = details.get(&record.process)?.threads;
        if threads == 0 {
            return None;
        }
        sum.checked_add(u64::from(threads))
    })
}

// The kit wants each band's own height. Quantise boundaries once so
// rounding a collection of tiny groups cannot change the total.
fn shares(r: &Readings, accounts: &Accounts) -> Option<Vec<(GroupKey, u64)>> {
    let busy = u64::from(r.processor.busy?.get());
    if accounts.totals.is_empty() || accounts.groups.is_err() {
        return None;
    }
    let mut apps = 0u64;
    let mut groups = Vec::new();
    for (key, totals) in &accounts.totals {
        let load = totals.cpu?.get();
        match key {
            GroupKey::App(_) => apps = apps.checked_add(load)?,
            GroupKey::Grove(_) => groups.push((key.clone(), load)),
            GroupKey::System => return None,
        }
    }
    if !r.apps.is_empty() {
        groups.push((GroupKey::App(AppKey::new("Apps")), apps));
    }
    let mut sum = 0u64;
    let mut start = 0;
    for (_, height) in &mut groups {
        sum = sum.checked_add(*height)?;
        if sum > r.capacity() {
            return None;
        }
        let end = u64::from(Permille::of(sum, r.capacity())?.get());
        *height = end.checked_sub(start)?;
        start = end;
    }
    groups.push((GroupKey::System, busy.checked_sub(start)?));
    Some(groups)
}

impl ProcessorMinute {
    pub(crate) fn record_groups(&mut self, r: &Readings, accounts: &Accounts) {
        let Some(tick) = shares(r, accounts) else {
            self.stack = None;
            return;
        };
        // Do not backfill an unknown group with zeros across a change of identity.
        if self.stack.as_ref().is_some_and(|s| {
            s.groups().count() != tick.len() || tick.iter().any(|(k, _)| s.get(k).is_none())
        }) {
            self.stack = None;
        }
        self.stack
            .get_or_insert_with(|| StackedSeries::new(Range::Minute))
            .tick(&tick);
    }

    pub(crate) fn record_cores(
        &mut self,
        before: Option<&ProcessorReading>,
        now: &ProcessorReading,
        cpusets: CgroupCpusets,
    ) {
        let root = CgroupPath::root();
        let same = self.cpusets.get(&root) == cpusets.get(&root);
        self.cpusets = cpusets;
        self.max_speed = now.max_speed;
        let Some(prev) = before.filter(|p| same && p.cores.len() == now.cores.len()) else {
            self.cores.clear();
            return;
        };
        self.cores
            .resize_with(now.cores.len(), || Series::new(Range::Minute));
        for (trace, load) in self.cores.iter_mut().zip(core_uses(prev, now)) {
            if let Some(load) = load {
                trace.push(load.get());
            } else {
                *trace = Series::new(Range::Minute);
            }
        }
    }
}

fn chip(key: &GroveKey, grove: &Grove) -> Chip {
    Chip::Grove {
        monogram: grove.monogram,
        dye: grove.dye,
        name: Text::new(key.as_str()),
    }
}

fn series(trace: &Series, name: &str, scale: u64) -> Result<alder_view::Series, ViewError> {
    Ok(alder_view::Series {
        slot: SeriesSlot::Processor,
        name: Text::new(name),
        label: Label::new(name)?,
        points: trace
            .values()
            .into_iter()
            .map(|n| Permille::of(n, scale).ok_or(ViewError::OutOfRange))
            .collect::<Result<_, _>>()?,
    })
}

impl Readings {
    fn bands(&self) -> Result<Vec<Band>, ViewError> {
        let Some(stack) = &self.processor.minute.stack else {
            return Ok(Vec::new());
        };
        let mut result = Vec::new();
        for (key, trace) in stack.groups() {
            let (name, mark) = match key {
                GroupKey::Grove(k) => {
                    let Some(g) = self.groves.running.get(k) else {
                        return Ok(Vec::new());
                    };
                    if trace.peak() == Some(0) {
                        continue;
                    }
                    (k.as_str(), Some(chip(k, g)))
                }
                GroupKey::App(_) => ("Apps", None),
                GroupKey::System if self.groves.available() => ("System", None),
                GroupKey::System => ("Other", None),
            };
            let Some(load) = trace.latest() else {
                continue;
            };
            result.push(Band {
                key: key.clone(),
                series: series(trace, name, 1000)?,
                chip: mark,
                load: Percent::of(load, 1000),
            });
        }
        result.sort_by_key(|b| match b.key {
            GroupKey::Grove(_) => 0,
            GroupKey::App(_) => 1,
            GroupKey::System => 2,
        });
        Ok(result)
    }

    fn affinity(&self, online: Option<&CoreSet>) -> (Option<Affinity>, Option<&CoreSet>) {
        let mut quota = None;
        for (key, g) in &self.groves.running {
            let set = self.processor.minute.cpusets.get(&g.cgroup);
            if let (Some(online), Some(set)) = (online, set)
                && !set.is_empty()
                && set.len() < online.len()
                && set
                    .cores()
                    .iter()
                    .all(|i| online.cores().binary_search(i).is_ok())
            {
                let numbers = core_numbers(set);
                return (
                    Some(Affinity::Restricted {
                        chip: chip(key, g),
                        numbers,
                    }),
                    Some(set),
                );
            }
            if let Some(limit) = g.processor_limit
                && (online.is_none() || set.is_none() || set == online)
                && quota.is_none()
            {
                quota = Some(Affinity::Quota {
                    grove: key.clone(),
                    limit,
                    all_cores_confirmed: online.is_some() && set == online,
                });
            }
        }
        (quota, None)
    }

    pub(crate) fn cpu_page(&self) -> Result<ProcessorPage, ViewError> {
        let minute = &self.processor.minute;
        let n = self.processor.cores.get();
        // /proc/stat is in index order, not necessarily dense. Without the
        // root set, positions can label cards but cannot establish affinity.
        let online = minute.cpusets.get(&CgroupPath::root());
        let card_indices = online
            .cloned()
            .unwrap_or_else(|| CoreSet::new((0..n).take(minute.cores.len()).collect()));
        let mut grid = CoreGrid {
            label: Label::new("Cores")?,
            cores: Vec::new(),
            columns: 6,
        };
        let mut affinity = None;
        if u32::try_from(card_indices.len()) == Ok(n) {
            let (note, set) = self.affinity(online);
            affinity = note;
            for (&index, trace) in card_indices.cores().iter().zip(&minute.cores) {
                let Some(latest) = trace.latest() else {
                    continue;
                };
                let name = format!("Core {}", u64::from(index).saturating_add(1));
                let load = Percent::of(latest, 10000).to_string();
                let mut label = format!("{name}, {load}");
                let mut mark = None;
                if let Some(Affinity::Restricted { chip, .. }) = &affinity
                    && set.is_some_and(|s| s.cores().binary_search(&index).is_ok())
                    && let Chip::Grove {
                        monogram,
                        dye,
                        name,
                    } = chip
                {
                    label.push_str(&format!(", available to the {} grove", name.as_str()));
                    mark = Some(Chip::Grove {
                        monogram: *monogram,
                        dye: *dye,
                        name: Text::new(""),
                    });
                }
                grid.cores.push(Core {
                    name: Text::new(&name),
                    load: Text::new(load),
                    history: series(trace, &name, 10000)?,
                    mark,
                    label: Label::new(label)?,
                });
            }
        }
        Ok(ProcessorPage {
            bands: self.bands()?,
            grid,
            affinity,
            uptime: self.processor.uptime.map(crate::overview::compact),
            processes: self.processes.records().len(),
            threads: minute.threads,
            max_speed: minute.max_speed,
            annotation: minute.annotation.clone(),
        })
    }
}

fn core_numbers(set: &CoreSet) -> Text {
    let one_based = |i: &u32| u64::from(*i).saturating_add(1);
    if let (Some(a), Some(b)) = (set.cores().first(), set.cores().last())
        && a != b
        && b.saturating_sub(*a).saturating_add(1) == u32::try_from(set.len()).unwrap_or(0)
    {
        return Text::new(format!("{}–{}", one_based(a), one_based(b)));
    }
    Text::new(
        set.cores()
            .iter()
            .map(|i| one_based(i).to_string())
            .collect::<Vec<_>>()
            .join(", "),
    )
}
