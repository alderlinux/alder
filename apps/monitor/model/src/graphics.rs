//! The Graphics page (14g): GPU use area chart, optional dashed video-memory
//! trace (only when a denominator is present), summary figures (memory, speed,
//! temperature via `alder_domain::quantity::temperature`, driver), DRM client
//! attribution (each client counted once, including shared file descriptors),
//! and the shared-memory note shown only on positive evidence.
//!
//! Invariants:
//! - MN2: when GPU use cannot be read, `Readings.graphics` is `None` and the
//!   Graphics page is omitted from the sidebar rather than showing zero.
//!   Missing video-memory denominator suppresses the dashed trace; missing
//!   speed, temperature, memory, or driver figures are omitted.
//! - PS2: a DRM client whose PID conflicts with another start time in the
//!   current process snapshot is ignored.
#[cfg(test)]
mod tests;

use std::cmp::Reverse;
use std::collections::BTreeMap;

use alder_domain::{
    Percent, Temperature, TemperatureUnit,
    quantity::{self, SizeText, TemperatureText},
};
use alder_proc::machine::{
    GpuUse, GraphicsClient, GraphicsReading, MachineReading, Megahertz, Millidegrees, Nanos,
    Sensor, clients_agree,
};
use alder_proc::series::{Range, Series};
use alder_proc::{AppKey, Bytes, GroveKey, Millis, ProcessRef};
use alder_view::{
    Chart, Chip, Figure, IconName, Label, Lead, Level, Line, Permille, RowId, SeriesSlot, Text,
    Tone, UsageRow, ViewError,
};

use crate::{Graphics, ProcessGroup, Readings, groups::Accounts, overview::size};

/// Maximum consumer rows in "Using the graphics".
const MAX_USERS: usize = 8;

/// Measured per-client GPU contribution after deduplicating shared DRM file
/// descriptors for each [`ProcessRef`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphicsClientRate {
    /// Process identity (PID + start time).
    pub process: ProcessRef,
    /// Engine busy fraction over the last interval; `None` on first tick or counter reset.
    pub busy: Option<Permille>,
    /// Video memory held by this client, when reported.
    pub memory: Option<Bytes>,
}

/// Window-local history and previous counters for the session GPU.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GraphicsMinute {
    identity: Option<(String, Option<String>)>,
    use_trace: TraceSeries,
    mem_trace: TraceSeries,
    prev_engine: Option<(Nanos, Nanos)>,
    prev_at: Option<Millis>,
    prev_clients: BTreeMap<ProcessRef, Nanos>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct TraceSeries(Series);

impl Default for TraceSeries {
    fn default() -> Self {
        Self(Series::new(Range::Minute))
    }
}

impl TraceSeries {
    fn record(&mut self, value: Option<u64>) {
        if let Some(v) = value {
            self.0.push(v);
        } else {
            *self = Self::default();
        }
    }

    fn points(&self) -> Vec<Permille> {
        self.0
            .values()
            .into_iter()
            .filter_map(|n| Permille::of(n, 1000))
            .collect()
    }
}

/// Account for each DRM client once, including shared file descriptors for the
/// same [`ProcessRef`]. Duplicate entries are never summed.
#[must_use]
pub fn deduplicate_clients(clients: &[GraphicsClient]) -> Vec<GraphicsClient> {
    let mut by_proc: BTreeMap<ProcessRef, GraphicsClient> = BTreeMap::new();
    for client in clients {
        by_proc
            .entry(client.process)
            .and_modify(|existing| {
                if existing.memory.is_none() {
                    existing.memory = client.memory;
                }
            })
            .or_insert_with(|| client.clone());
    }
    by_proc.into_values().collect()
}

/// Shorten PCI IDs names such as `"Strix [Radeon 880M / 890M]"` to the
/// bracketed marketing name when present.
#[must_use]
pub fn display_device_name(reading: &GraphicsReading) -> Text {
    let Some(raw) = reading
        .device
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return Text::new(&reading.driver);
    };
    if let Some((_, inside)) = raw.split_once('[')
        && let Some((name, _)) = inside.split_once(']')
        && !name.trim().is_empty()
    {
        return Text::new(name.trim());
    }
    Text::new(raw)
}

impl GraphicsMinute {
    /// Drop all traces and previous counters on poll failure, gap, or device change.
    pub fn reset(&mut self) {
        self.identity = None;
        self.use_trace = TraceSeries::default();
        self.mem_trace = TraceSeries::default();
        self.prev_engine = None;
        self.prev_at = None;
        self.prev_clients.clear();
    }

    /// Apply one machine reading. Returns `None` whenever no readable GPU use
    /// exists on this tick (missing GPU, first tick of an `EngineTime` counter,
    /// counter reset, or gap).
    pub(crate) fn record(&mut self, host: &MachineReading, had_gap: bool) -> Option<Graphics> {
        if had_gap {
            self.use_trace = TraceSeries::default();
            self.mem_trace = TraceSeries::default();
            self.prev_engine = None;
            self.prev_at = None;
            self.prev_clients.clear();
        }
        let Some(reading) = &host.graphics else {
            self.reset();
            return None;
        };
        let identity = (reading.driver.clone(), reading.device.clone());
        if self.identity.as_ref() != Some(&identity) {
            self.reset();
            self.identity = Some(identity);
        }

        // Direct (`Percent`) vs interval (`EngineTime`) usage.
        let busy = match reading.usage {
            GpuUse::Percent(p) => {
                self.prev_engine = None;
                Permille::of(u64::from(p.get()), 100)
            }
            GpuUse::EngineTime { busy, elapsed } => {
                let rate = self.prev_engine.and_then(|(prev_busy, prev_elapsed)| {
                    if busy < prev_busy || elapsed <= prev_elapsed {
                        return None;
                    }
                    let db = busy.get().saturating_sub(prev_busy.get());
                    let de = elapsed.get().saturating_sub(prev_elapsed.get());
                    Permille::of(db.min(de), de)
                });
                self.prev_engine = Some((busy, elapsed));
                rate
            }
        };
        self.use_trace.record(busy.map(|p| u64::from(p.get())));

        // Video memory trace ONLY when a non-zero denominator is present (MN2).
        let memory_total = reading.memory_total.filter(|t| t.get() > 0);
        let mem_pm = reading
            .memory_used
            .zip(memory_total)
            .and_then(|(used, total)| Permille::of(used.get().min(total.get()), total.get()));
        self.mem_trace.record(mem_pm.map(|p| u64::from(p.get())));

        // Deduplicated per-client DRM accounting.
        let deduped = deduplicate_clients(&reading.clients);
        let elapsed_ns = self
            .prev_at
            .and_then(|prev| host.at.get().checked_sub(prev.get()))
            .filter(|&dt| dt > 0)
            .map(|ms| ms.saturating_mul(1_000_000));
        let mut client_rates = Vec::with_capacity(deduped.len());
        let mut next_clients = BTreeMap::new();
        for client in &deduped {
            let client_busy = elapsed_ns.and_then(|dt_ns| {
                let prev_busy = *self.prev_clients.get(&client.process)?;
                if client.busy < prev_busy {
                    return None;
                }
                let delta = client.busy.get().saturating_sub(prev_busy.get());
                Permille::of(delta.min(dt_ns), dt_ns)
            });
            next_clients.insert(client.process, client.busy);
            client_rates.push(GraphicsClientRate {
                process: client.process,
                busy: client_busy,
                memory: client.memory,
            });
        }
        self.prev_at = Some(host.at);
        self.prev_clients = next_clients;

        // MN2: omit Graphics rather than showing zero when GPU use is unreadable.
        let busy = busy?;
        let temperature = host
            .temperatures
            .iter()
            .find(|t| t.sensor == Sensor::Graphics)
            .map(|t| t.value);
        let memory_history = if memory_total.is_some() {
            self.mem_trace.points()
        } else {
            Vec::new()
        };
        Some(Graphics {
            name: display_device_name(reading),
            driver: Some(Text::new(&reading.driver)),
            kernel: None,
            busy,
            temperature,
            speed: reading.speed,
            max_speed: None,
            memory_used: reading.memory_used,
            memory_total,
            memory_shared: reading.memory_shared,
            history: self.use_trace.points(),
            memory_history,
            clients: client_rates,
            client_notes: BTreeMap::new(),
        })
    }
}

/// Complete view model for the Graphics page (14g).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphicsPage {
    /// Device or driver name.
    pub name: Text,
    /// Headline sentence describing current GPU state.
    pub headline: Text,
    /// Area chart of graphics use, plus dashed video-memory line only when a
    /// non-zero memory denominator is present (MN2).
    pub chart: Option<GraphicsChart>,
    /// Five-figure summary strip (missing figures omitted per MN2).
    pub figures: GraphicsFigures,
    /// "Using the graphics": shell & KWin, then apps and groves where attributable.
    pub users: Vec<GraphicsUser>,
    /// Shown only on positive evidence (`memory_shared == true`).
    pub shared_memory_note: Option<SharedMemoryNote>,
}

/// Minute chart on the Graphics page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphicsChart {
    /// Graphics use solid line, plus optional dashed video memory line.
    pub chart: Chart,
    /// Current engine use for the legend.
    pub busy: Percent,
    /// Current video memory for the legend — present ONLY when the dashed trace
    /// is rendered (a denominator was reported).
    pub video_memory: Option<SizeText>,
    /// Elapsed span label (e.g. `"60 s ago"`).
    pub since: Text,
}

/// Five summary figures on Graphics; absent sources are omitted (MN2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphicsFigures {
    /// Engine capacity in use.
    pub in_use: Percent,
    /// Video memory used, with optional capacity and shared flag.
    pub memory: Option<GraphicsMemoryFigure>,
    /// Current GPU clock speed, when reported.
    pub speed: Option<Megahertz>,
    /// Maximum GPU clock speed, when reported.
    pub max_speed: Option<Megahertz>,
    /// Graphics temperature in millidegrees Celsius, formatted via
    /// [`alder_domain::quantity::temperature`].
    pub temperature: Option<Millidegrees>,
    /// Kernel driver name (e.g. `amdgpu`, `i915`, `xe`), when known.
    pub driver: Option<Text>,
    /// Optional kernel version detail when sourced.
    pub kernel: Option<Text>,
}

impl GraphicsFigures {
    /// Format the GPU temperature via the shared [`alder_domain::quantity::temperature`] formatter.
    #[must_use]
    pub fn temperature_text(&self, unit: TemperatureUnit) -> Option<TemperatureText> {
        self.temperature
            .map(|m| quantity::temperature(Temperature::from_millidegrees_celsius(m.get()), unit))
    }
}

/// Video memory figure for the summary strip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GraphicsMemoryFigure {
    /// Video memory in use.
    pub used: SizeText,
    /// Total video memory capacity, if reported.
    pub total: Option<SizeText>,
    /// Positive evidence that memory is shared with system RAM.
    pub shared: bool,
}

/// Identity of a row in "Using the graphics".
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum GraphicsUserKind {
    /// Alder's shell and KWin compositor.
    ShellAndKwin,
    /// A host application.
    App(AppKey),
    /// A running grove.
    Grove(GroveKey),
    /// Unnamed container processes.
    Other,
    /// Another attributed system program.
    System(String),
}

/// One row in "Using the graphics".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphicsUser {
    /// Group identity.
    pub kind: GraphicsUserKind,
    /// Kit usage row with Graphics (%) and Memory columns.
    pub row: UsageRow,
    /// Desktop theme icon name when supplied by an installed app.
    pub desktop_icon: Option<alder_apps::IconName>,
    /// Measured GPU share, if known.
    pub busy: Option<Permille>,
    /// Measured video memory, if known.
    pub memory: Option<Bytes>,
}

/// Shared-memory note shown only on positive evidence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SharedMemoryNote {
    /// GPU name.
    pub device: Text,
    /// Video memory currently borrowed, when measured.
    pub borrowed: Option<SizeText>,
    /// Host physical RAM total.
    pub system_total: SizeText,
    /// Plain-language explanation.
    pub text: Text,
}

/// Whether a process command belongs to Alder's shell or the KWin compositor.
fn is_shell_or_kwin(program: &str) -> bool {
    matches!(
        program,
        "kwin_wayland"
            | "kwin_x11"
            | "alder-shell"
            | "alder-bar"
            | "alder-dock"
            | "alder-panel"
            | "alder-launcher"
            | "alder-osd"
            | "alder-desktop"
    )
}

#[derive(Default)]
struct AggregatedClient {
    busy_pm: u32,
    has_busy: bool,
    memory: u64,
    has_memory: bool,
}

impl AggregatedClient {
    fn add(&mut self, busy: Option<Permille>, memory: Option<Bytes>) {
        if let Some(b) = busy {
            self.busy_pm = self.busy_pm.saturating_add(u32::from(b.get())).min(1000);
            self.has_busy = true;
        }
        if let Some(m) = memory {
            self.memory = self.memory.saturating_add(m.get());
            self.has_memory = true;
        }
    }

    fn busy(&self) -> Option<Permille> {
        self.has_busy
            .then(|| Permille::of(u64::from(self.busy_pm), 1000))
            .flatten()
    }

    fn memory(&self) -> Option<Bytes> {
        self.has_memory.then_some(Bytes::new(self.memory))
    }
}

/// Per-`ProcessGroup` GPU busy permille, shared with Power estimation (MN10).
pub(crate) fn group_gpu_busy(r: &Readings, accounts: &Accounts) -> BTreeMap<ProcessGroup, u64> {
    let Some(g) = &r.graphics else {
        return BTreeMap::new();
    };
    let Ok(partition) = &accounts.partition else {
        return BTreeMap::new();
    };
    let mut by_proc: BTreeMap<ProcessRef, &GraphicsClientRate> = BTreeMap::new();
    for client in &g.clients {
        by_proc.entry(client.process).or_insert(client);
    }
    let mut result: BTreeMap<ProcessGroup, u64> = BTreeMap::new();
    for group in &partition.groups {
        for member in &group.members {
            if let Some(client) = by_proc.get(&member.process)
                && let Some(busy) = client.busy
            {
                let entry = result.entry(group.key.clone()).or_default();
                *entry = entry.saturating_add(u64::from(busy.get())).min(1000);
            }
        }
    }
    result
}

impl Readings {
    pub(crate) fn graphics_page(
        &self,
        accounts: &Accounts,
    ) -> Result<Option<GraphicsPage>, ViewError> {
        let Some(g) = &self.graphics else {
            return Ok(None);
        };
        let busy_pct = Percent::from_tenths(u32::from(g.busy.get()));
        let chart = graphics_chart(g, busy_pct)?;
        let figures = GraphicsFigures {
            in_use: busy_pct,
            memory: g.memory_used.map(|used| GraphicsMemoryFigure {
                used: size(used),
                total: g.memory_total.filter(|t| t.get() > 0).map(size),
                shared: g.memory_shared,
            }),
            speed: g.speed,
            max_speed: g.max_speed,
            temperature: g.temperature,
            driver: g.driver.clone(),
            kernel: g.kernel.clone(),
        };
        let users = self.graphics_users(g, accounts)?;
        let shared_memory_note = g.memory_shared.then(|| {
            let system_total = size(self.memory.total);
            let borrowed = g.memory_used.map(size);
            let text = match borrowed {
                Some(used) => format!(
                    "{} has no memory of its own: it borrows {used} of the {system_total}, which Memory counts as in use.",
                    g.name.as_str()
                ),
                None => format!(
                    "{} shares system memory with the computer, which Memory counts as in use.",
                    g.name.as_str()
                ),
            };
            SharedMemoryNote {
                device: g.name.clone(),
                borrowed,
                system_total,
                text: Text::new(text),
            }
        });
        let headline = graphics_headline(g, busy_pct, &users);
        Ok(Some(GraphicsPage {
            name: g.name.clone(),
            headline,
            chart,
            figures,
            users,
            shared_memory_note,
        }))
    }

    fn graphics_users(
        &self,
        g: &Graphics,
        accounts: &Accounts,
    ) -> Result<Vec<GraphicsUser>, ViewError> {
        let Ok(partition) = &accounts.partition else {
            return Ok(Vec::new());
        };
        // Deduplicate by ProcessRef and verify PS2 agreement with current snapshot.
        let mut by_proc: BTreeMap<ProcessRef, GraphicsClientRate> = BTreeMap::new();
        for client in &g.clients {
            by_proc
                .entry(client.process)
                .and_modify(|existing| {
                    if existing.busy.is_none() {
                        existing.busy = client.busy;
                    }
                    if existing.memory.is_none() {
                        existing.memory = client.memory;
                    }
                })
                .or_insert_with(|| client.clone());
        }
        // Check agreement via `alder_proc::machine::clients_agree` semantics: skip any
        // client whose PID exists in `self.processes` with a different start time.
        let synthetic_check = GraphicsReading {
            driver: g
                .driver
                .as_ref()
                .map_or_else(String::new, |d| d.as_str().to_owned()),
            device: Some(g.name.as_str().to_owned()),
            usage: GpuUse::Percent(
                alder_proc::machine::Percent::new(
                    u8::try_from(u32::from(g.busy.get()) / 10).unwrap_or(100),
                )
                .unwrap_or_else(|| {
                    alder_proc::machine::Percent::new(100).unwrap_or_else(|| unreachable!())
                }),
            ),
            memory_used: g.memory_used,
            memory_total: g.memory_total,
            memory_shared: g.memory_shared,
            speed: g.speed,
            clients: by_proc
                .values()
                .map(|c| GraphicsClient {
                    process: c.process,
                    busy: Nanos::new(0),
                    memory: c.memory,
                })
                .collect(),
        };
        let all_agree = clients_agree(&synthetic_check, &self.processes);

        let mut grouped: BTreeMap<GraphicsUserKind, AggregatedClient> = BTreeMap::new();
        for group in &partition.groups {
            for member in &group.members {
                let Some(client) = by_proc.get(&member.process) else {
                    continue;
                };
                if !all_agree && self.processes.lookup(client.process).is_none() {
                    continue;
                }
                if client.busy.is_none() && client.memory.is_none() {
                    continue;
                }
                let prog = crate::apps::program(member.command.as_str());
                let kind = match &group.key {
                    ProcessGroup::System if is_shell_or_kwin(&prog) => {
                        GraphicsUserKind::ShellAndKwin
                    }
                    ProcessGroup::App(k) => GraphicsUserKind::App(k.clone()),
                    ProcessGroup::Grove(k) => GraphicsUserKind::Grove(k.clone()),
                    ProcessGroup::Other => GraphicsUserKind::Other,
                    ProcessGroup::System => GraphicsUserKind::System(prog),
                };
                grouped
                    .entry(kind)
                    .or_default()
                    .add(client.busy, client.memory);
            }
        }

        let mut entries: Vec<(GraphicsUserKind, Option<Permille>, Option<Bytes>)> = grouped
            .into_iter()
            .filter_map(|(kind, agg)| {
                let busy = agg.busy();
                let mem = agg.memory();
                // Omit completely zero/unmeasured entries.
                let active = busy.is_some_and(|b| b.get() > 0) || mem.is_some_and(|m| m.get() > 0);
                active.then_some((kind, busy, mem))
            })
            .collect();

        // Shell and KWin first (DP-14g), then apps/groves/other by descending GPU busy,
        // then descending memory, then stable key.
        entries.sort_by(|a, b| {
            let a_shell = matches!(a.0, GraphicsUserKind::ShellAndKwin);
            let b_shell = matches!(b.0, GraphicsUserKind::ShellAndKwin);
            b_shell
                .cmp(&a_shell)
                .then_with(|| Reverse(a.1).cmp(&Reverse(b.1)))
                .then_with(|| Reverse(a.2).cmp(&Reverse(b.2)))
                .then_with(|| a.0.cmp(&b.0))
        });
        entries.truncate(MAX_USERS);

        let mut out = Vec::with_capacity(entries.len());
        for (idx, (kind, busy, memory)) in entries.into_iter().enumerate() {
            let (title, lead, desktop_icon, chip, default_detail) = match &kind {
                GraphicsUserKind::ShellAndKwin => (
                    Text::new("Alder’s shell and KWin"),
                    Lead::Icon(IconName::new("cog")?),
                    None,
                    None,
                    Some(Text::new("Shell and compositor")),
                ),
                GraphicsUserKind::App(k) => {
                    let app = self.apps.get(k);
                    let name = app.map_or_else(|| Text::new(k.as_str()), |a| a.name.clone());
                    let lead = app
                        .and_then(|a| a.icon.clone())
                        .map_or(Lead::None, Lead::App);
                    let desktop_icon = app.and_then(|a| a.desktop_icon.clone());
                    let detail = app.and_then(|a| {
                        a.tabs
                            .map(|t| {
                                Text::new(format!("{t} {}", if t == 1 { "tab" } else { "tabs" }))
                            })
                            .or_else(|| {
                                a.windows.map(|w| {
                                    Text::new(format!(
                                        "{w} {}",
                                        if w == 1 { "window" } else { "windows" }
                                    ))
                                })
                            })
                    });
                    (name, lead, desktop_icon, None, detail)
                }
                GraphicsUserKind::Grove(k) => {
                    let lead = self
                        .groves
                        .running
                        .get(k)
                        .map_or(Lead::None, |gr| Lead::Grove(gr.monogram, gr.dye));
                    (
                        Text::new(k.as_str()),
                        lead,
                        None,
                        Some(Chip::Tag {
                            icon: Some(IconName::new("boxes")?),
                            text: Text::new("Grove"),
                        }),
                        None,
                    )
                }
                GraphicsUserKind::Other => (
                    Text::new("Other"),
                    Lead::Icon(IconName::new("container")?),
                    None,
                    Some(Chip::Pill {
                        tone: Tone::Warn,
                        text: Text::new("Not named"),
                    }),
                    None,
                ),
                GraphicsUserKind::System(prog) => (
                    Text::new(prog),
                    Lead::Icon(IconName::new("cog")?),
                    None,
                    None,
                    None,
                ),
            };
            let detail = g.client_notes.get(&kind).cloned().or(default_detail);
            let busy_text = busy.map(|b| Percent::from_tenths(u32::from(b.get())).to_string());
            let mem_text = memory.map(|m| size(m).to_string());
            let busy_fig = Figure {
                text: Text::new(busy_text.as_deref().unwrap_or("—")),
                sub: None,
                meter: None,
                level: if busy.is_some() {
                    Level::Normal
                } else {
                    Level::Low
                },
            };
            let mem_fig = Figure {
                text: Text::new(mem_text.as_deref().unwrap_or("—")),
                sub: None,
                meter: None,
                level: Level::Low,
            };
            let mut label_parts = vec![title.as_str().to_owned()];
            if let Some(b) = &busy_text {
                label_parts.push(format!("graphics {b}"));
            }
            if let Some(m) = &mem_text {
                label_parts.push(format!("memory {m}"));
            }
            out.push(GraphicsUser {
                kind,
                row: UsageRow {
                    id: RowId::new(format!("gpu-user-{idx}"))?,
                    lead,
                    title,
                    chip,
                    detail,
                    figures: vec![busy_fig, mem_fig],
                    label: Label::new(label_parts.join(", "))?,
                },
                desktop_icon,
                busy,
                memory,
            });
        }
        Ok(out)
    }
}

fn graphics_chart(g: &Graphics, busy: Percent) -> Result<Option<GraphicsChart>, ViewError> {
    if g.history.is_empty() {
        return Ok(None);
    }
    let mut lines = vec![Line {
        series: alder_view::Series {
            slot: SeriesSlot::Graphics,
            name: Text::new("Graphics"),
            label: Label::new(format!("Graphics: {busy}"))?,
            points: g.history.clone(),
        },
        dashed: false,
    }];
    // Dashed video-memory trace ONLY when a denominator is present (MN2).
    let has_vram_trace =
        g.memory_total.is_some_and(|t| t.get() > 0) && !g.memory_history.is_empty();
    let video_memory = if has_vram_trace {
        let used_text = g.memory_used.map(size);
        let said = used_text
            .map(|u| u.to_string())
            .unwrap_or_else(|| "not measured".to_owned());
        lines.push(Line {
            series: alder_view::Series {
                slot: SeriesSlot::Graphics,
                name: Text::new("Video memory"),
                label: Label::new(format!("Video memory: {said}"))?,
                points: g.memory_history.clone(),
            },
            dashed: true,
        });
        used_text
    } else {
        None
    };
    let samples = g.history.len();
    Ok(Some(GraphicsChart {
        chart: Chart {
            label: Label::new(format!("Graphics use: {busy}, last minute"))?,
            lines,
            guides: vec![
                Permille::new(250)?,
                Permille::new(500)?,
                Permille::new(750)?,
            ],
        },
        busy,
        video_memory,
        since: Text::new(format!("{samples} s ago")),
    }))
}

fn graphics_headline(g: &Graphics, busy: Percent, users: &[GraphicsUser]) -> Text {
    let name = g.name.as_str();
    let level = if g.busy.get() <= 200 {
        format!("{name} is almost idle, at {busy}.")
    } else if g.busy.get() >= 800 {
        format!("{name} is working hard, at {busy}.")
    } else {
        format!("{name} is at {busy}.")
    };
    let top_app = users
        .iter()
        .find(|u| !matches!(u.kind, GraphicsUserKind::ShellAndKwin))
        .filter(|u| u.busy.is_some_and(|b| b.get() > 0));
    match top_app {
        Some(app) => {
            let app_busy = app
                .busy
                .map(|b| Percent::from_tenths(u32::from(b.get())).to_string())
                .unwrap_or_default();
            Text::new(format!(
                "{level} {} is using {app_busy}.",
                app.row.title.as_str()
            ))
        }
        None => Text::new(level),
    }
}
