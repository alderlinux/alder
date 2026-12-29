//! The Overview of 14 and 14b. Sentences are messages and their arguments,
//! including quantities in the shared forms, not formatted English prose.
use std::num::NonZeroU32;

use alder_domain::{
    Form, Millis, Percent, Rate,
    quantity::{self, AgeText, DurationText, RateText, SizeOfText, SizeText},
};
use alder_proc::machine::{Megahertz, Millidegrees};
use alder_proc::{Bytes, BytesPerSec, Command, GroupKey, GroveKey, ProcError};
use alder_view::{
    AppIconName, Brand, Chart, IconName, Label, Lead, Line, Permille, Row, RowId, Section, Segment,
    SegmentedMeter, Series, SeriesSlot, Sidebar, Text, Tint, Trailing, ViewError,
};

use crate::{Activity, Consumers, Draw, GroveView, MilliCores, Readings, groups::Accounts};

/// The complete Overview; an unavailable section does not erase its siblings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OverviewView {
    /// Navigation, with the Overview selected. Construction checks row IDs.
    pub sidebar: Result<Sidebar, ViewError>,
    /// Machine line below navigation.
    pub footer: Footer,
    /// Exactly one message, even on partial samples.
    pub headline: Headline,
    /// The selected minute, followed by the inactive hour and day.
    pub ranges: [DurationText; 3],
    /// Whole-machine processor tile.
    pub processor: ProcessorCard,
    /// Processor detail from the same tick and scope partition.
    pub cpu_page: Result<crate::processor::ProcessorPage, ViewError>,
    /// Memory detail from the same tick and scope partition (14f).
    pub memory_page: Result<crate::memory::MemoryPage, ViewError>,
    /// Graphics detail from the same tick and scope partition (14g); `None` when GPU use is absent.
    pub graphics_page: Result<Option<crate::graphics::GraphicsPage>, ViewError>,
    /// The Network page (14i).
    pub network_page: Result<crate::network::NetworkPage, ViewError>,
    /// The Storage page (14h).
    pub storage_page: Result<crate::storage::StoragePage, ViewError>,
    /// The Power page (14j); `None` when neither battery nor power meter exists (RFC Q5).
    pub power_page: Result<Option<crate::power::PowerPage>, ViewError>,
    /// Memory tile with a segmented bar instead of a time series.
    pub memory: MemoryCard,
    /// Omitted when GPU use cannot be read.
    pub graphics: Option<GraphicsCard>,
    /// Transfer rates and connection details.
    pub network: Option<NetworkCard>,
    /// Full Apps & groves account, from the same partition as the six busiest groups.
    pub apps: Option<crate::apps::Apps>,
    /// Flat sortable process table from the exact same snapshot and partition (`14m`).
    pub processes: Option<crate::processes::AllProcesses>,
    /// Ranked groups, or the reason process attribution failed.
    pub consumers: Result<Consumers, ProcError>,
    /// Running groves, then inactive ones without usage, independent of the six-row cut.
    pub groves: Vec<GroveView>,
    /// Distinguishes unavailable service from an empty list.
    pub grove_empty: Option<alder_view::EmptyState>,
    /// Storage, temperature and battery rows.
    pub laptop: Laptop,
}

/// Machine identity at the foot of the sidebar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Footer {
    /// OS release.
    pub release: Option<Text>,
    /// Short processor name.
    pub processor: Option<Text>,
    /// Host core count.
    pub cores: NonZeroU32,
    /// Installed capacity.
    pub memory: SizeText,
    /// Compact elapsed time since boot.
    pub uptime: Option<DurationText>,
}

/// The primary sentence and its supporting facts (MN1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Headline {
    /// The named grove is building, using all of its quota.
    Building {
        /// Grove containing the build.
        grove: GroveKey,
        /// CPU quota reached by the build.
        limit: MilliCores,
        /// Full initiating command.
        command: Command,
        /// Age of the invocation, in prose.
        started: AgeText,
        /// Remaining processor share, when measured.
        processor_free: Option<Percent>,
        /// Available memory.
        memory_free: SizeText,
    },
    /// The grove has reached its limit; no assertion about why.
    AtLimit {
        /// Grove that reached its quota.
        grove: GroveKey,
        /// Quota that was reached.
        limit: MilliCores,
    },
    /// Everything is running smoothly. Optional supporting facts, not guesses.
    Smooth {
        /// Largest known memory user, when it is an app.
        most_memory: Option<MemoryLeader>,
        /// A grove reported idle.
        idle_grove: Option<GroveKey>,
    },
    /// Neither a limit nor evidence of quiet: just the page title.
    Overview,
}

/// App mentioned in a quiet headline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemoryLeader {
    /// Display name.
    pub name: Text,
    /// Current cgroup memory.
    pub used: SizeText,
    /// Tab count if available.
    pub tabs: Option<u32>,
}

/// Processor tile and detail line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessorCard {
    /// Current host use.
    pub busy: Option<Percent>,
    /// Optional package temperature.
    pub temperature: Option<Millidegrees>,
    /// Host core count.
    pub cores: NonZeroU32,
    /// Current frequency.
    pub speed: Option<Megahertz>,
    /// Processor series with its accessible label.
    pub chart: Option<Chart>,
}

/// Machine memory and its reconciled breakdown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemoryCard {
    /// Physical capacity.
    pub total: SizeText,
    /// Total less available, absent on inconsistent readings.
    pub in_use: Option<SizeText>,
    /// Available to applications.
    pub free: SizeText,
    /// Reclaimable cache.
    pub cache: SizeText,
    /// Only when the three parts agree with the machine total in use.
    pub breakdown: Option<Breakdown>,
}

/// Memory legend and the corresponding ordered segments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Breakdown {
    /// App scopes.
    pub apps: SizeText,
    /// Grove cgroups.
    pub groves: SizeText,
    /// Other processes.
    pub system: SizeText,
    /// Apps, groves, system; the unfilled remainder is free.
    pub meter: SegmentedMeter,
}

/// Graphics tile for the session GPU.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphicsCard {
    /// Measured engine use.
    pub busy: Percent,
    /// Optional GPU temperature.
    pub temperature: Option<Millidegrees>,
    /// Device or driver name.
    pub name: Text,
    /// Measured video memory, with capacity only if reported.
    pub memory: Option<VideoMemory>,
    /// Graphics series.
    pub chart: Option<Chart>,
}

/// Intel can report the clients' memory use without a total capacity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoMemory {
    /// Only memory use is known.
    Used(SizeText),
    /// Memory use against the device's capacity.
    UsedOf(SizeOfText),
}

/// Network tile on the active connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetworkCard {
    /// Receive rate, the main figure.
    pub down: Option<RateText>,
    /// Send rate in the caption.
    pub up: Option<RateText>,
    /// Connection type.
    pub connection: Option<Text>,
    /// Network name.
    pub name: Option<Text>,
    /// Available directions; upload is dashed only when it is the second line.
    pub chart: Option<Chart>,
}

/// The “This laptop” rows, each independently optional.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Laptop {
    /// Used and total space.
    pub storage: Option<SizeOfText>,
    /// The same package reading as on the processor tile.
    pub temperature: Option<Millidegrees>,
    /// Battery information on machines that supply it.
    pub battery: Option<BatteryView>,
}

/// Charge and optional supporting figures.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatteryView {
    /// Current charge.
    pub level: Percent,
    /// Measured draw.
    pub draw: Option<Draw>,
    /// Compact time left.
    pub left: Option<DurationText>,
}

pub(crate) fn size(value: Bytes) -> SizeText {
    quantity::size(alder_domain::Bytes(value.get()))
}
pub(crate) fn size_of(used: Bytes, total: Bytes) -> SizeOfText {
    quantity::size_of(
        alder_domain::Bytes(used.get()),
        alder_domain::Bytes(total.get()),
    )
}
pub(crate) fn rate(value: BytesPerSec) -> RateText {
    quantity::rate(Rate::bytes_per_second(value.get()))
}
fn percent(value: Permille) -> Percent {
    Percent::from_tenths(u32::from(value.get()))
}
pub(crate) fn compact(value: Millis) -> DurationText {
    quantity::duration(value, Form::Compact)
}

/// One headline even if attribution overflows. A partial reading only
/// suppresses the figures for which there is no evidence.
pub fn overview(r: &Readings) -> OverviewView {
    with_accounts(r, r.accounts())
}

pub(crate) fn with_accounts(r: &Readings, accounts: Accounts) -> OverviewView {
    let cpu = &r.processor;
    let processor = ProcessorCard {
        busy: cpu.busy.map(percent),
        temperature: cpu.temperature,
        speed: cpu.speed,
        cores: cpu.cores,
        chart: chart(
            SeriesSlot::Processor,
            "Processor",
            cpu.busy.map(percent),
            &cpu.history,
        ),
    };
    let memory = r.memory_card(&accounts);
    let graphics = r.graphics.as_ref().map(|g| GraphicsCard {
        busy: percent(g.busy),
        temperature: g.temperature,
        name: g.name.clone(),
        memory: g.memory_used.map(|used| match g.memory_total {
            Some(total) => VideoMemory::UsedOf(size_of(used, total)),
            None => VideoMemory::Used(size(used)),
        }),
        chart: chart(
            SeriesSlot::Graphics,
            "Graphics",
            Some(percent(g.busy)),
            &g.history,
        ),
    });
    let network = r.network.as_ref().map(|n| {
        let down = n.down.map(rate);
        let up = n.up.map(rate);
        let mut traffic = chart(SeriesSlot::Network, "Down", down, &n.down_history);
        if let Some(upload) = line(SeriesSlot::Network, "Up", up, &n.up_history) {
            if let Some(chart) = &mut traffic {
                chart.lines.push(Line {
                    dashed: true,
                    ..upload
                });
            } else {
                traffic = Some(single_line(upload));
            }
        }
        NetworkCard {
            down,
            up,
            connection: n.connection.clone(),
            name: n.name.clone(),
            chart: traffic,
        }
    });
    let sidebar = r.sidebar(
        processor.busy,
        memory.in_use,
        graphics.as_ref(),
        network.as_ref(),
    );
    OverviewView {
        sidebar,
        footer: Footer {
            release: r.release.clone(),
            processor: cpu.name.clone(),
            cores: cpu.cores,
            memory: memory.total,
            uptime: cpu.uptime.map(|value| {
                let mut brief = compact(value);
                if brief.major.unit == quantity::TimeUnit::Day {
                    brief.minor = None;
                }
                brief
            }),
        },
        headline: r.headline(&accounts),
        ranges: [
            compact(Millis(60_000)),
            quantity::duration(Millis(3_600_000), Form::Prose),
            compact(Millis(86_400_000)),
        ],
        processor,
        cpu_page: r.cpu_page(),
        memory_page: r.memory_page(&accounts),
        graphics_page: r.graphics_page(&accounts),
        network_page: r.network_page(&accounts),
        storage_page: r.storage_page(&accounts),
        power_page: r.power_page(&accounts),
        memory,
        graphics,
        network,
        apps: crate::apps::Apps::new(r, &accounts),
        processes: crate::processes::AllProcesses::new(r, &accounts),
        consumers: r.consumers(&accounts),
        groves: r.grove_views(&accounts),
        grove_empty: r.groves.empty(),
        laptop: Laptop {
            storage: r
                .storage
                .and_then(|s| s.capacity)
                .map(|(used, total)| size_of(used, total)),
            temperature: cpu.temperature,
            battery: r.battery.map(|b| BatteryView {
                level: percent(b.level),
                draw: r.draw,
                left: b.left.map(compact),
            }),
        },
    }
}

impl Readings {
    fn headline(&self, accounts: &Accounts) -> Headline {
        // The busiest saturated grove wins, then the first stable grove key.
        let winner = self
            .groves
            .running
            .iter()
            .filter_map(|(key, grove)| {
                let limit = grove.processor_limit?;
                let cpu = accounts.totals.get(&GroupKey::Grove(key.clone()))?.cpu?;
                (cpu.get() >= limit.load()).then_some((key, grove, limit, cpu))
            })
            .min_by_key(|(key, _, _, cpu)| (std::cmp::Reverse(*cpu), *key));
        if let Some((key, grove, limit, _)) = winner {
            if let Activity::Build {
                process,
                command,
                started,
            } = &grove.activity
                && *started <= self.now
                && accounts
                    .groups
                    .as_ref()
                    .ok()
                    .and_then(|g| g.group_of(*process))
                    .is_some_and(|g| g.key == GroupKey::Grove(key.clone()))
            {
                return Headline::Building {
                    grove: key.clone(),
                    limit,
                    command: command.clone(),
                    started: quantity::age(self.now, *started, Form::Prose),
                    processor_free: self
                        .processor
                        .busy
                        .map(|v| Percent::from_tenths(1000u32.saturating_sub(u32::from(v.get())))),
                    memory_free: size(self.memory.available),
                };
            }
            return Headline::AtLimit {
                grove: key.clone(),
                limit,
            };
        }
        if !self.quiet
            || self.processor.busy.is_none_or(|v| v == Permille::FULL)
            || self
                .groves
                .running
                .values()
                .any(|g| matches!(g.activity, Activity::Build { .. }))
        {
            return Headline::Overview;
        }
        Headline::Smooth {
            most_memory: self.leader(accounts),
            idle_grove: self
                .groves
                .running
                .iter()
                .find(|(_, g)| g.activity == Activity::Idle)
                .map(|(key, _)| key.clone()),
        }
    }

    fn leader(&self, accounts: &Accounts) -> Option<MemoryLeader> {
        // A superlative needs readings for every contender.
        let mut leader = None;
        for (key, totals) in &accounts.totals {
            let memory = totals.memory?;
            if leader.is_none_or(|(_, largest)| memory > largest) {
                leader = Some((key, memory));
            }
        }
        let (GroupKey::App(key), used) = leader? else {
            return None;
        };
        let app = self.apps.get(key)?;
        Some(MemoryLeader {
            name: app.name.clone(),
            used: size(used),
            tabs: app.tabs,
        })
    }

    fn memory_card(&self, accounts: &Accounts) -> MemoryCard {
        let memory = &self.memory;
        let used = memory
            .total
            .get()
            .checked_sub(memory.available.get())
            .map(Bytes::new);
        MemoryCard {
            total: size(memory.total),
            in_use: used.map(size),
            free: size(memory.available),
            cache: size(memory.cache),
            breakdown: used.and_then(|n| self.breakdown(accounts, n)),
        }
    }

    fn breakdown(&self, accounts: &Accounts, used: Bytes) -> Option<Breakdown> {
        if !self.groves.available() {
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
        // Different accounting sources can disagree. Don't invent the difference.
        if apps.checked_add(groves)?.checked_add(system)? != used {
            return None;
        }
        let segments = memory_segments([apps, groves, system], self.memory.total)?;
        let [apps, groves, system] = [apps, groves, system].map(size);
        let label = Label::new(format!("Apps: {apps}, Groves: {groves}, System: {system}")).ok()?;
        Some(Breakdown {
            apps,
            groves,
            system,
            meter: SegmentedMeter::new(segments, label).ok()?,
        })
    }

    fn sidebar(
        &self,
        busy: Option<Percent>,
        memory: Option<SizeText>,
        graphics: Option<&GraphicsCard>,
        network: Option<&NetworkCard>,
    ) -> Result<Sidebar, ViewError> {
        let count = self
            .apps
            .len()
            .checked_add(self.groves.running.len())
            .filter(|_| self.groves.available())
            .and_then(|n| u32::try_from(n).ok());
        let main = vec![
            row("overview", "gauge", "Overview", Trailing::None)?,
            row(
                "apps",
                "layout-grid",
                "Apps & groves",
                count.map_or(Trailing::None, Trailing::Count),
            )?,
        ];
        let mut performance = vec![
            row("cpu", "cpu", "Processor", tail(busy))?,
            row("memory", "memory-stick", "Memory", tail(memory))?,
        ];
        if let Some(g) = graphics {
            performance.push(row("gpu", "monitor", "Graphics", tail(Some(g.busy)))?);
        }
        if let Some(s) = self.storage {
            performance.push(row(
                "disk",
                "hard-drive",
                "Storage",
                tail(s.activity.map(rate)),
            )?);
        }
        if let Some(n) = network {
            performance.push(row("net", "network", "Network", tail(n.down))?);
        }
        if self.draw.is_some() || self.battery.is_some() {
            let draw = self.draw.map_or(Trailing::None, |d| {
                Trailing::Text(Text::new(d.text().to_string()))
            });
            performance.push(row("power", "battery-medium", "Power", draw)?);
        }
        let startup = row(
            "startup",
            "rocket",
            "Startup apps",
            self.startup_apps.map_or(Trailing::None, Trailing::Count),
        )?;
        Sidebar::new(
            Label::new("Monitor")?,
            Some(Brand {
                app: AppIconName::new("dev.alderlinux.Monitor")?,
                title: Text::new("Monitor"),
            }),
            vec![
                Section {
                    heading: None,
                    rows: main,
                },
                Section {
                    heading: Some(Text::new("Performance")),
                    rows: performance,
                },
                Section {
                    heading: None,
                    rows: vec![startup],
                },
            ],
            Some(RowId::new("overview")?),
        )
    }
}

/// Round the boundaries, not the widths. The last boundary then equals
/// the used share even when all three parts have fractional permille.
pub(crate) fn memory_segments(parts: [Bytes; 3], total: Bytes) -> Option<Vec<Segment>> {
    let mut used = Bytes::default();
    let mut start = 0;
    let mut segments = Vec::new();
    for part in parts {
        used = used.checked_add(part)?;
        let end = Permille::of(used.get(), total.get())?.get();
        segments.push(Segment {
            share: Permille::new(end.checked_sub(start)?).ok()?,
            tint: Tint::Series(SeriesSlot::Memory),
        });
        start = end;
    }
    Some(segments)
}

fn tail(value: Option<impl ToString>) -> Trailing {
    value.map_or(Trailing::None, |v| Trailing::Text(Text::new(v.to_string())))
}

fn row(id: &str, icon: &str, title: &str, trailing: Trailing) -> Result<Row, ViewError> {
    let label = match &trailing {
        Trailing::Text(t) => format!("{title}: {}", t.as_str()),
        Trailing::Count(n) => format!("{title}: {n}"),
        Trailing::None | Trailing::Action(_) | Trailing::Busy | Trailing::Dot(_) => {
            title.to_owned()
        }
    };
    Ok(Row {
        id: RowId::new(id)?,
        lead: Lead::Icon(IconName::new(icon)?),
        title: Text::new(title),
        subtitle: None,
        trailing,
        label: Label::new(label)?,
        enabled: true,
    })
}

fn line(
    slot: SeriesSlot,
    name: &str,
    value: Option<impl std::fmt::Display>,
    points: &[Permille],
) -> Option<Line> {
    let label = Label::new(format!("{name}: {}", value?)).ok()?;
    Some(Line {
        series: Series {
            slot,
            name: Text::new(name),
            label,
            points: points.to_vec(),
        },
        dashed: false,
    })
}

fn chart(
    slot: SeriesSlot,
    name: &str,
    value: Option<impl std::fmt::Display>,
    points: &[Permille],
) -> Option<Chart> {
    line(slot, name, value, points).map(single_line)
}

fn single_line(line: Line) -> Chart {
    Chart {
        label: line.series.label.clone(),
        lines: vec![line],
        guides: vec![],
    }
}
