//! The Memory page (14f): stacked Apps, Groves and System usage over the last
//! minute, machine memory figures, biggest users by charged cgroup bytes, and
//! each running grove against its Groves memory limit.
//!
//! Invariants:
//! - MN2: absent zram, absent pressure file, or missing cgroup counters produce
//!   no figure and never read as zero. An incomplete split is never scaled up.
//! - MN3: a grove's memory figure is `memory.current` from its cgroup (never a
//!   sum of processes), and limits appear only when Groves reported them.
#[cfg(test)]
mod tests;

use std::cmp::Reverse;

use alder_domain::{
    Percent,
    quantity::{SizeOfText, SizeText},
};
use alder_proc::{
    Bytes, GroupKey, GroveKey,
    machine::Pressure,
    series::{Range, Series},
};
use alder_view::{
    Chip, Dye, EmptyState, Figure, IconName, Label, Lead, Level, Line, Meter, Monogram, Permille,
    RowId, SeriesSlot, Text, Tint, Tone, UsageRow, ViewError,
};

use crate::{Readings, groups::Accounts, overview::size, overview::size_of};

/// Maximum rows in "Using the most" on the Memory page.
const TOP_USERS: usize = 6;

/// Window-local history of machine memory and its reconciled 3-way split.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MemoryMinute {
    capacity: Option<Bytes>,
    in_use: Option<Series>,
    split: Option<SplitTraces>,
    pub(crate) annotation: Option<Text>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SplitTraces {
    apps: Series,
    groves: Series,
    system: Series,
    latest: [Bytes; 3],
}

impl SplitTraces {
    fn new(latest: [Bytes; 3]) -> Self {
        Self {
            apps: Series::new(Range::Minute),
            groves: Series::new(Range::Minute),
            system: Series::new(Range::Minute),
            latest,
        }
    }
}

/// Reconciled `[apps, groves, system]` bytes that sum strictly to `used`.
/// Returns `None` if Groves is unavailable, any app or grove lacks a cgroup
/// memory counter, or the parts disagree with `total - available`.
pub(crate) fn reconciled_parts(
    r: &Readings,
    accounts: &Accounts,
    used: Bytes,
) -> Option<[Bytes; 3]> {
    if !r.groves.available() {
        return None;
    }
    let system = accounts
        .groups
        .as_ref()
        .ok()?
        .get(&GroupKey::System)?
        .usage
        .memory;
    let mut apps = Bytes::default();
    let mut groves = Bytes::default();
    for (key, t) in &accounts.totals {
        match key {
            GroupKey::App(_) => apps = apps.checked_add(t.memory?)?,
            GroupKey::Grove(_) => groves = groves.checked_add(t.memory?)?,
            GroupKey::System => return None,
        }
    }
    if apps.checked_add(groves)?.checked_add(system)? != used {
        return None;
    }
    Some([apps, groves, system])
}

/// Quantise `[system, groves, apps]` boundaries against `total` so the three
/// layer heights sum strictly to `Permille::of(used, total)`.
fn quantise_layers(parts: [Bytes; 3], total: Bytes) -> Option<[u64; 3]> {
    let [apps, groves, system] = parts;
    // Bottom-to-top order: System, Groves, Apps.
    let ordered = [system, groves, apps];
    let mut acc = Bytes::default();
    let mut start = 0u16;
    let mut heights = [0u64; 3];
    for (slot, part) in heights.iter_mut().zip(ordered) {
        acc = acc.checked_add(part)?;
        let end = Permille::of(acc.get(), total.get())?.get();
        *slot = u64::from(end.checked_sub(start)?);
        start = end;
    }
    Some(heights)
}

impl MemoryMinute {
    /// Drop all traces on poll failure, gap, or capacity change.
    pub fn reset(&mut self) {
        self.capacity = None;
        self.in_use = None;
        self.split = None;
        self.annotation = None;
    }

    /// Record one sample. An incomplete or unreconciled split resets the
    /// stacked layers rather than scaling up or fabricating a missing layer.
    pub(crate) fn record(&mut self, r: &Readings, accounts: &Accounts) {
        let total = r.memory.total;
        let Some(used) = total
            .get()
            .checked_sub(r.memory.available.get())
            .map(Bytes::new)
            .filter(|_| total.get() > 0)
        else {
            self.reset();
            return;
        };
        if self.capacity != Some(total) {
            self.reset();
            self.capacity = Some(total);
        }
        let Some(used_pm) = Permille::of(used.get(), total.get()) else {
            self.reset();
            return;
        };
        self.in_use
            .get_or_insert_with(|| Series::new(Range::Minute))
            .push(u64::from(used_pm.get()));
        let Some(parts) = reconciled_parts(r, accounts, used) else {
            self.split = None;
            return;
        };
        let Some([sys_h, grove_h, app_h]) = quantise_layers(parts, total) else {
            self.split = None;
            return;
        };
        let split = self.split.get_or_insert_with(|| SplitTraces::new(parts));
        split.system.push(sys_h);
        split.groves.push(grove_h);
        split.apps.push(app_h);
        split.latest = parts;
    }

    /// Seed synthetic historical ticks (used by fixtures) with exact
    /// reconciliation against `total`.
    pub(crate) fn push_reconciled(
        &mut self,
        total: Bytes,
        apps: Bytes,
        groves: Bytes,
        system: Bytes,
    ) -> Option<()> {
        let used = apps.checked_add(groves)?.checked_add(system)?;
        if total.get() == 0 || used > total {
            return None;
        }
        if self.capacity != Some(total) {
            self.reset();
            self.capacity = Some(total);
        }
        let used_pm = Permille::of(used.get(), total.get())?;
        let [sys_h, grove_h, app_h] = quantise_layers([apps, groves, system], total)?;
        self.in_use
            .get_or_insert_with(|| Series::new(Range::Minute))
            .push(u64::from(used_pm.get()));
        let split = self
            .split
            .get_or_insert_with(|| SplitTraces::new([apps, groves, system]));
        split.system.push(sys_h);
        split.groves.push(grove_h);
        split.apps.push(app_h);
        split.latest = [apps, groves, system];
        Some(())
    }
}

/// Complete view model for the Memory page (14f).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemoryPage {
    /// Structured data for the headline sentence.
    pub headline: MemoryHeadline,
    /// Stacked Apps / Groves / System chart, or whole-machine fallback when no
    /// complete split is available. Absent before any valid reading.
    pub chart: Option<MemoryChart>,
    /// Five-figure summary strip (absent sources omitted per MN2).
    pub figures: MemoryFigures,
    /// Apps, groves (or unnamed containers) ranked by charged cgroup bytes.
    pub users: Vec<MemoryUser>,
    /// Running groves against their reported Groves memory limits (MN3).
    pub groves: Vec<GroveMemory>,
    /// Empty or unavailable state for the Groves column.
    pub groves_empty: Option<EmptyState>,
}

/// Structured headline data for Memory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemoryHeadline {
    /// Used of total capacity, absent on inconsistent readings.
    pub in_use: Option<SizeOfText>,
    /// Available memory.
    pub available: SizeText,
    /// Named grove currently holding a build (if any) with its cgroup memory.
    pub building_grove: Option<(GroveKey, SizeText)>,
}

/// Minute chart on the Memory page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemoryChart {
    /// Top axis label from actual capacity (e.g. "32 GB").
    pub top: SizeText,
    /// Halfway axis label from actual capacity (e.g. "16 GB").
    pub middle: SizeText,
    /// Elapsed span label (e.g. "60 s ago").
    pub since: Text,
    /// Optional event annotation along the bottom axis.
    pub annotation: Option<Text>,
    /// Complete reconciled Apps / Groves / System split, when available.
    pub split: Option<MemorySplit>,
    /// Whole-machine in-use trace, used when no complete split exists.
    pub total: alder_view::Chart,
}

/// Three layers of the stacked Memory chart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemorySplit {
    /// Apps band (strongest opacity, top of stack).
    pub apps: MemoryBand,
    /// Groves band (medium opacity, middle of stack).
    pub groves: MemoryBand,
    /// System band (lightest opacity, bottom of stack).
    pub system: MemoryBand,
}

/// One layer of the stacked Memory chart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemoryBand {
    /// Legend name.
    pub name: Text,
    /// Latest measured size in bytes, formatted.
    pub current: SizeText,
    /// Non-cumulative heights as fractions of capacity.
    pub series: alder_view::Series,
}

/// Five summary figures; optional sources are absent rather than zero (MN2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemoryFigures {
    /// Used bytes (`total - available`), absent if inconsistent.
    pub in_use: Option<SizeText>,
    /// Installed physical capacity.
    pub total: SizeText,
    /// Memory available to applications.
    pub available: SizeText,
    /// Reclaimable page cache.
    pub cache: SizeText,
    /// Present only when zram is reported (MN2).
    pub compressed_swap: Option<CompressedSwap>,
    /// Present only when `/proc/pressure/memory` was read (MN2).
    pub pressure: Option<MemoryPressure>,
}

/// Compressed swap (zram) figure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompressedSwap {
    /// Memory actually held in RAM by zram.
    pub compressed: SizeText,
    /// Reported swap total, when available.
    pub swap_total: Option<SizeText>,
    /// Uncompressed data stored in zram.
    pub stored: SizeText,
}

/// Measured kernel memory pressure, distinct from an absent pressure file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryPressure {
    /// File was read and reports no stall.
    None,
    /// File was read and reports a non-zero stall share.
    Some(Percent),
}

/// One consumer row ranked by charged memory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemoryUser {
    /// Kit usage row (one figure: Memory with comparative bar).
    pub row: UsageRow,
    /// Theme icon name supplied by an installed desktop entry.
    pub desktop_icon: Option<alder_apps::IconName>,
    /// Raw charged bytes, for deterministic inspection and testing.
    pub charged: Bytes,
}

/// One running grove in "Groves against their limits".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroveMemory {
    /// Target grove name.
    pub key: GroveKey,
    /// Distribution monogram.
    pub monogram: Monogram,
    /// Distribution dye.
    pub dye: Dye,
    /// Cgroup `memory.current` against its Groves limit, absent if unreadable.
    pub usage: Option<GroveMemoryUse>,
}

/// Memory charged to a grove, with its limit explanation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GroveMemoryUse {
    /// A memory cap was reported by Groves.
    Limited {
        /// Current usage (`memory.current`).
        used: SizeText,
        /// Reported cap.
        limit: SizeText,
        /// Both in one unit ("5.1 of 8 GB").
        figure: SizeOfText,
        /// Usage against the cap.
        meter: Option<Meter>,
        /// Plain explanation of what the limit does.
        explanation: Text,
    },
    /// Groves reported no memory limit.
    Unlimited {
        /// Current usage (`memory.current`).
        used: SizeText,
        /// Usage against machine capacity (not a limit).
        meter: Option<Meter>,
        /// Plain explanation.
        explanation: Text,
    },
}

fn to_series(trace: &Series, name: &str) -> Result<alder_view::Series, ViewError> {
    Ok(alder_view::Series {
        slot: SeriesSlot::Memory,
        name: Text::new(name),
        label: Label::new(name)?,
        points: trace
            .values()
            .into_iter()
            .map(|n| Permille::of(n, 1000).ok_or(ViewError::OutOfRange))
            .collect::<Result<_, _>>()?,
    })
}

fn meter(part: u64, whole: u64, reading: impl std::fmt::Display) -> Option<Meter> {
    let value = Permille::of(part, whole)?;
    let label = Label::new(format!("memory: {reading}")).ok()?;
    Some(Meter {
        value,
        tint: Tint::Series(SeriesSlot::Memory),
        label,
    })
}

impl Readings {
    pub(crate) fn memory_page(&self, accounts: &Accounts) -> Result<MemoryPage, ViewError> {
        let mem = &self.memory;
        let used = mem
            .total
            .get()
            .checked_sub(mem.available.get())
            .map(Bytes::new);
        let building_grove = self
            .groves
            .running
            .iter()
            .find(|(_, g)| matches!(g.activity, crate::Activity::Build { .. }))
            .and_then(|(key, _)| {
                let bytes = accounts.totals.get(&GroupKey::Grove(key.clone()))?.memory?;
                Some((key.clone(), size(bytes)))
            });
        let headline = MemoryHeadline {
            in_use: used.map(|u| size_of(u, mem.total)),
            available: size(mem.available),
            building_grove,
        };
        let chart = self.memory_chart(used)?;
        let compressed_swap = mem.zram.map(|zram| CompressedSwap {
            compressed: size(zram.compressed),
            swap_total: mem
                .swap
                .filter(|s| s.total.get() > 0)
                .map(|s| size(s.total)),
            stored: size(zram.stored),
        });
        let pressure = mem.pressure.map(|p| match p {
            Pressure::None => MemoryPressure::None,
            Pressure::Some(load) => MemoryPressure::Some(Percent::of(load.get(), 10_000)),
        });
        let figures = MemoryFigures {
            in_use: used.map(size),
            total: size(mem.total),
            available: size(mem.available),
            cache: size(mem.cache),
            compressed_swap,
            pressure,
        };
        let users = self.memory_users(accounts)?;
        let groves = self.memory_groves(accounts);
        let groves_empty = if !self.groves.available() {
            Some(EmptyState {
                icon: IconName::new("boxes")?,
                title: Text::new("Groves is unavailable"),
                body: Some(Text::new(
                    "Grove names and memory limits cannot be read while Groves is not running.",
                )),
                actions: Vec::new(),
            })
        } else if groves.is_empty() {
            Some(EmptyState {
                icon: IconName::new("boxes")?,
                title: Text::new("No running groves"),
                body: None,
                actions: Vec::new(),
            })
        } else {
            None
        };
        Ok(MemoryPage {
            headline,
            chart,
            figures,
            users,
            groves,
            groves_empty,
        })
    }

    fn memory_chart(&self, used: Option<Bytes>) -> Result<Option<MemoryChart>, ViewError> {
        let total = self.memory.total;
        if total.get() == 0 {
            return Ok(None);
        }
        let minute = &self.memory_minute;
        let Some(in_use_trace) = &minute.in_use else {
            return Ok(None);
        };
        if in_use_trace.is_empty() {
            return Ok(None);
        }
        let top = size(total);
        let middle = size(Bytes::new(total.get().div_euclid(2)));
        let split = match &minute.split {
            Some(s) if !s.apps.is_empty() => {
                let [apps, groves, system] = s.latest;
                Some(MemorySplit {
                    apps: MemoryBand {
                        name: Text::new("Apps"),
                        current: size(apps),
                        series: to_series(&s.apps, "Apps")?,
                    },
                    groves: MemoryBand {
                        name: Text::new("Groves"),
                        current: size(groves),
                        series: to_series(&s.groves, "Groves")?,
                    },
                    system: MemoryBand {
                        name: Text::new("System"),
                        current: size(system),
                        series: to_series(&s.system, "System")?,
                    },
                })
            }
            _ => None,
        };
        let span = split
            .as_ref()
            .map(|s| s.apps.series.points.len())
            .unwrap_or_else(|| in_use_trace.len());
        let said = used.map_or_else(|| "not measured".to_owned(), |u| size(u).to_string());
        let total_series = to_series(in_use_trace, "In use")?;
        let total_chart = alder_view::Chart {
            label: Label::new(format!("Memory in use: {said}"))?,
            lines: vec![Line {
                series: total_series,
                dashed: false,
            }],
            guides: vec![
                Permille::new(250)?,
                Permille::new(500)?,
                Permille::new(750)?,
            ],
        };
        Ok(Some(MemoryChart {
            top,
            middle,
            since: Text::new(format!("{span} s ago")),
            annotation: minute.annotation.clone(),
            split,
            total: total_chart,
        }))
    }

    fn memory_users(&self, accounts: &Accounts) -> Result<Vec<MemoryUser>, ViewError> {
        let Ok(partition) = &accounts.partition else {
            return Ok(Vec::new());
        };
        let mut entries: Vec<(crate::ProcessGroup, Bytes, usize)> = Vec::new();
        for group in &partition.groups {
            let charged = match &group.key {
                crate::ProcessGroup::App(k) => accounts
                    .totals
                    .get(&GroupKey::App(k.clone()))
                    .and_then(|t| t.memory),
                crate::ProcessGroup::Grove(k) => accounts
                    .totals
                    .get(&GroupKey::Grove(k.clone()))
                    .and_then(|t| t.memory),
                crate::ProcessGroup::Other => accounts.other_totals.memory,
                crate::ProcessGroup::System => None,
            };
            let Some(bytes) = charged else {
                continue;
            };
            entries.push((group.key.clone(), bytes, group.members.len()));
        }
        entries.sort_by(|a, b| Reverse(a.1).cmp(&Reverse(b.1)).then_with(|| a.0.cmp(&b.0)));
        entries.truncate(TOP_USERS);
        let axis = self
            .row_scale
            .memory
            .get()
            .max(entries.first().map_or(1, |e| e.1.get()))
            .max(1);
        let mut out = Vec::with_capacity(entries.len());
        for (index, (key, bytes, count)) in entries.into_iter().enumerate() {
            let (title, lead, desktop_icon, chip, detail) = match &key {
                crate::ProcessGroup::App(k) => {
                    let Some(app) = self.apps.get(k) else {
                        continue;
                    };
                    let mut parts = Vec::new();
                    if let Some(tabs) = app.tabs {
                        parts.push(format!("{tabs} {}", if tabs == 1 { "tab" } else { "tabs" }));
                    }
                    if let Some(windows) = app.windows {
                        parts.push(format!(
                            "{windows} {}",
                            if windows == 1 { "window" } else { "windows" }
                        ));
                    }
                    if count > 1 || parts.is_empty() {
                        parts.push(format!(
                            "{count} {}",
                            if count == 1 { "process" } else { "processes" }
                        ));
                    }
                    (
                        app.name.clone(),
                        app.icon.clone().map_or(Lead::None, Lead::App),
                        app.desktop_icon.clone(),
                        None,
                        Some(Text::new(parts.join(" · "))),
                    )
                }
                crate::ProcessGroup::Grove(k) => {
                    let Some(grove) = self.groves.running.get(k) else {
                        continue;
                    };
                    let detail = match grove.memory_limit {
                        Some(limit) => format!("limit {} in Groves", size(limit)),
                        None => format!(
                            "{count} {} · no limit",
                            if count == 1 { "process" } else { "processes" }
                        ),
                    };
                    (
                        Text::new(k.as_str()),
                        Lead::Grove(grove.monogram, grove.dye),
                        None,
                        Some(Chip::Tag {
                            icon: Some(IconName::new("boxes")?),
                            text: Text::new("Grove"),
                        }),
                        Some(Text::new(detail)),
                    )
                }
                crate::ProcessGroup::Other => (
                    Text::new("Other"),
                    Lead::Icon(IconName::new("container")?),
                    None,
                    Some(Chip::Pill {
                        tone: Tone::Warn,
                        text: Text::new("Not named"),
                    }),
                    Some(Text::new(format!(
                        "{count} {} in containers · limits unknown",
                        if count == 1 { "process" } else { "processes" }
                    ))),
                ),
                crate::ProcessGroup::System => continue,
            };
            let formatted = size(bytes).to_string();
            let fig_meter = meter(bytes.get(), axis, &formatted);
            let low = fig_meter.as_ref().is_some_and(|m| m.value.get() < 30);
            let fig = Figure {
                text: Text::new(&formatted),
                sub: None,
                meter: fig_meter,
                level: if low { Level::Low } else { Level::Normal },
            };
            let label = Label::new(format!("{}: memory {formatted}", title.as_str()))?;
            out.push(MemoryUser {
                row: UsageRow {
                    id: RowId::new(format!("mem-user-{index}"))?,
                    lead,
                    title,
                    chip,
                    detail,
                    figures: vec![fig],
                    label,
                },
                desktop_icon,
                charged: bytes,
            });
        }
        Ok(out)
    }

    fn memory_groves(&self, accounts: &Accounts) -> Vec<GroveMemory> {
        if !self.groves.available() {
            return Vec::new();
        }
        self.groves
            .running
            .iter()
            .map(|(key, grove)| {
                let used = accounts
                    .totals
                    .get(&GroupKey::Grove(key.clone()))
                    .and_then(|t| t.memory);
                let usage = used.map(|bytes| match grove.memory_limit {
                    Some(limit) if limit.get() != 0 => {
                        let figure = size_of(bytes, limit);
                        GroveMemoryUse::Limited {
                            used: size(bytes),
                            limit: size(limit),
                            figure,
                            meter: meter(bytes.get(), limit.get(), figure),
                            explanation: Text::new(
                                "Near this limit, the kernel reclaims its cache first.",
                            ),
                        }
                    }
                    _ => {
                        let used_text = size(bytes);
                        GroveMemoryUse::Unlimited {
                            used: used_text,
                            meter: meter(bytes.get(), self.memory.total.get(), used_text),
                            explanation: Text::new("Can use all the free memory"),
                        }
                    }
                });
                GroveMemory {
                    key: key.clone(),
                    monogram: grove.monogram,
                    dye: grove.dye,
                    usage,
                }
            })
            .collect()
    }
}
