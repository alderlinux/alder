//! All processes (`14m`): a flat sortable table of every process in the same
//! snapshot, with `(PID, start_time)` selection, PS1 grove chips, omitted
//! unreadable figures (MN2), and reuse of the `#357` End machine.
#[cfg(test)]
mod tests;

use std::cmp::Ordering;
use std::collections::BTreeSet;

use alder_domain::{
    Percent,
    quantity::{RateText, SizeText},
};
use alder_proc::{
    Bytes, BytesPerSec, CpuLoad, Pid, ProcRecord, ProcessRef, machine::Uid, rates_between,
};
use alder_view::{Chip, Text};

use crate::{
    ProcessGroup, Readings,
    apps::program,
    ending::{RowKey, Target},
    groups::Accounts,
    overview::{rate, size},
    processor::thread_total,
};

/// Which view is open in the Apps & groves header switch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Grouped tree table (`14c`).
    #[default]
    ByApp,
    /// Flat sortable list of every process (`14m`).
    AllProcesses,
}

/// Sortable columns of the All processes table (`14m`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Column {
    /// Program name without arguments.
    Name,
    /// Process identifier.
    Pid,
    /// Process owner (user name or UID).
    Owner,
    /// Processor usage share (default sort).
    #[default]
    Processor,
    /// Resident memory bytes.
    Memory,
    /// Combined disk read and write transfer rate.
    Disk,
}

impl Column {
    /// All columns in table order.
    pub const ALL: [Self; 6] = [
        Self::Name,
        Self::Pid,
        Self::Owner,
        Self::Processor,
        Self::Memory,
        Self::Disk,
    ];

    /// Heading label.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Pid => "PID",
            Self::Owner => "Owner",
            Self::Processor => "Processor",
            Self::Memory => "Memory",
            Self::Disk => "Disk",
        }
    }

    /// Whether a newly chosen column defaults to descending order.
    #[must_use]
    pub const fn default_descending(self) -> bool {
        matches!(self, Self::Processor | Self::Memory | Self::Disk)
    }
}

/// User choices for the flat All processes list: survives refreshes by
/// `(PID, start_time)` (`ProcessRef`), never by row index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choices {
    /// Currently sorted column (default: Processor).
    pub sort: Column,
    /// Descending when true (default: true for Processor).
    pub descending: bool,
    /// One copper selection, keyed by `(PID, start_time)`.
    pub selected: Option<ProcessRef>,
}

impl Default for Choices {
    fn default() -> Self {
        Self {
            sort: Column::Processor,
            descending: true,
            selected: None,
        }
    }
}

impl Choices {
    /// Sort by `column`, flipping direction if already active.
    pub fn sort_by(&mut self, column: Column) {
        if self.sort == column {
            self.descending = !self.descending;
        } else {
            self.sort = column;
            self.descending = column.default_descending();
        }
    }

    /// Select one process by `(PID, start_time)`.
    pub fn select(&mut self, process: Option<ProcessRef>) {
        self.selected = process;
    }

    /// Keep selection only if the exact `(PID, start_time)` is still present;
    /// drop on exit or PID reuse (same PID with a different start time).
    pub fn reconcile(&mut self, table: &AllProcesses) {
        if let Some(selected) = self.selected
            && !table.rows.iter().any(|r| r.process == selected)
        {
            self.selected = None;
        }
    }
}

/// Complete flat process snapshot from one coherent reading.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AllProcesses {
    /// Unsorted rows built from the same snapshot and PS1 partition.
    pub rows: Vec<ProcessEntry>,
    /// Total process count in this snapshot.
    pub process_count: usize,
    /// Total thread count from the exact same snapshot, absent if any process
    /// lacked detail (MN2).
    pub thread_count: Option<u64>,
    /// Formatted footer text ("214 processes · 2,816 threads").
    pub summary: String,
    /// Host CPU capacity denominator for percentages.
    capacity: u64,
}

/// One process row in `AllProcesses`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessEntry {
    /// Unique process identity `(PID, start_time)`.
    pub process: ProcessRef,
    /// Program name without arguments.
    pub name: String,
    /// Raw owner UID when detail was readable (MN2).
    pub owner_uid: Option<Uid>,
    /// Display owner name (resolved name or UID string), absent if unreadable.
    pub owner: Option<Text>,
    /// Grove chip carried **exactly** for processes attributed to a running grove (PS1).
    pub grove: Option<Chip>,
    /// Raw CPU load (hundredths of a percent of one core), absent without prior tick.
    pub cpu_load: Option<CpuLoad>,
    /// Formatted CPU percentage of the whole machine.
    pub cpu: Option<Percent>,
    /// High-load emphasis flag (>= 5% of machine).
    pub cpu_high: bool,
    /// Resident memory bytes.
    pub memory_bytes: Bytes,
    /// Formatted memory size.
    pub memory: SizeText,
    /// Combined read + write disk rate, absent if `/proc/<pid>/io` unreadable or no prior tick (MN2).
    pub disk_rate: Option<BytesPerSec>,
    /// Formatted disk transfer rate.
    pub disk: Option<RateText>,
    /// `#357` End target for this process; `None` for PID 1, grove init,
    /// unnamed container processes, or unknown owner/viewer.
    pub end: Option<Target>,
}

/// Sorted view ready for presentation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    /// Sorted rows.
    pub rows: Vec<ProcessEntry>,
    /// Active sort column.
    pub sort: Column,
    /// Sort direction.
    pub descending: bool,
    /// Validated copper selection (`None` if exited or PID reused).
    pub selected: Option<ProcessRef>,
    /// Footer text from the same sample.
    pub summary: String,
}

/// Format an integer with ASCII comma thousands separators ("2,816").
#[must_use]
pub fn format_count(n: u64) -> String {
    let digits = n.to_string();
    let len = digits.len();
    let mut out = String::with_capacity(len + len / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (len - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn container_init(members: &[ProcRecord]) -> Option<ProcessRef> {
    let inside: BTreeSet<Pid> = members.iter().map(|p| p.process.pid).collect();
    members
        .iter()
        .filter(|p| p.parent.is_none_or(|parent| !inside.contains(&parent)))
        .min_by_key(|p| (p.process.start, p.process.pid))
        .map(|p| p.process)
}

impl AllProcesses {
    /// Build the flat process table from one reading and its PS1 partition.
    pub(crate) fn new(r: &Readings, accounts: &Accounts) -> Option<Self> {
        let partition = accounts.partition.as_ref().ok()?;
        let capacity = r.capacity();
        let mut rows = Vec::with_capacity(r.processes.records().len());
        let elapsed = r
            .previous_processes
            .as_ref()
            .map(|prev| r.processes.at().saturating_sub(prev.at()));

        for group in &partition.groups {
            let grove_chip = match &group.key {
                ProcessGroup::Grove(key) => r.groves.running.get(key).map(|g| Chip::Grove {
                    monogram: g.monogram,
                    dye: g.dye,
                    name: Text::new(key.as_str()),
                }),
                ProcessGroup::App(_) | ProcessGroup::Other | ProcessGroup::System => None,
            };
            let init_pid = match &group.key {
                ProcessGroup::Grove(_) => container_init(&group.members),
                ProcessGroup::App(_) | ProcessGroup::Other | ProcessGroup::System => None,
            };

            for p in &group.members {
                let name = program(p.command.as_str());
                let owner_uid = r.details.get(&p.process).map(|d| d.owner);
                let owner = owner_uid.map(|uid| {
                    r.owner_names
                        .get(&uid)
                        .cloned()
                        .unwrap_or_else(|| Text::new(uid.get().to_string()))
                });

                let (cpu_load, disk_rate) = match (&r.previous_processes, elapsed) {
                    (Some(prev), Some(dt)) => match prev.lookup(p.process) {
                        Some(old) => match rates_between(&old.usage, &p.usage, dt) {
                            Ok(rates) => {
                                let cpu = (p.usage.cpu >= old.usage.cpu).then_some(rates.cpu);
                                let disk = if p.usage.read >= old.usage.read
                                    && p.usage.written >= old.usage.written
                                {
                                    rates
                                        .read
                                        .zip(rates.written)
                                        .and_then(|(rd, wr)| rd.checked_add(wr))
                                } else {
                                    None
                                };
                                (cpu, disk)
                            }
                            Err(_) => (None, None),
                        },
                        None => (None, None),
                    },
                    _ => (None, None),
                };

                let cpu = cpu_load.map(|v| Percent::of(v.get(), capacity));
                let cpu_high = cpu.is_some_and(|p| p.tenths() >= 50);
                let memory_bytes = p.usage.memory;
                let memory = size(memory_bytes);
                let disk = disk_rate.map(rate);

                let can_end = p.process.pid != Pid::new(1)
                    && Some(p.process) != init_pid
                    && group.key != ProcessGroup::Other
                    && r.viewer.is_some()
                    && owner_uid.is_some();

                let end = can_end.then(|| Target {
                    row: RowKey {
                        group: group.key.clone(),
                        command: Some(p.command.as_str().to_owned()),
                        process: Some(p.process),
                    },
                    title: name.clone(),
                    processes: vec![(p.process, owner_uid)],
                    viewer: r.viewer,
                });

                rows.push(ProcessEntry {
                    process: p.process,
                    name,
                    owner_uid,
                    owner,
                    grove: grove_chip.clone(),
                    cpu_load,
                    cpu,
                    cpu_high,
                    memory_bytes,
                    memory,
                    disk_rate,
                    disk,
                    end,
                });
            }
        }

        let process_count = r.processes.records().len();
        let thread_count = thread_total(&r.processes, &r.details);
        let proc_word = if process_count == 1 {
            "process"
        } else {
            "processes"
        };
        let summary = match thread_count {
            Some(threads) => {
                let thread_word = if threads == 1 { "thread" } else { "threads" };
                format!(
                    "{} {proc_word} · {} {thread_word}",
                    format_count(u64::try_from(process_count).unwrap_or(u64::MAX)),
                    format_count(threads)
                )
            }
            None => format!(
                "{} {proc_word}",
                format_count(u64::try_from(process_count).unwrap_or(u64::MAX))
            ),
        };

        Some(Self {
            rows,
            process_count,
            thread_count,
            summary,
            capacity,
        })
    }

    /// Produce a sorted view with validated selection. Missing/unreadable
    /// figures always sort last regardless of direction.
    #[must_use]
    pub fn view(&self, choices: &Choices) -> View {
        let mut rows = self.rows.clone();
        let dir = |ord: Ordering| {
            if choices.descending {
                ord.reverse()
            } else {
                ord
            }
        };
        rows.sort_by(|a, b| {
            let primary = match choices.sort {
                Column::Name => dir(a.name.to_lowercase().cmp(&b.name.to_lowercase())),
                Column::Pid => dir(a.process.pid.cmp(&b.process.pid)),
                Column::Owner => match (&a.owner, &b.owner) {
                    (Some(x), Some(y)) => {
                        dir(x.as_str().to_lowercase().cmp(&y.as_str().to_lowercase()))
                    }
                    (Some(_), None) => Ordering::Less,
                    (None, Some(_)) => Ordering::Greater,
                    (None, None) => Ordering::Equal,
                },
                Column::Processor => match (a.cpu_load, b.cpu_load) {
                    (Some(x), Some(y)) => dir(x.cmp(&y)),
                    (Some(_), None) => Ordering::Less,
                    (None, Some(_)) => Ordering::Greater,
                    (None, None) => Ordering::Equal,
                },
                Column::Memory => dir(a.memory_bytes.cmp(&b.memory_bytes)),
                Column::Disk => match (a.disk_rate, b.disk_rate) {
                    (Some(x), Some(y)) => dir(x.cmp(&y)),
                    (Some(_), None) => Ordering::Less,
                    (None, Some(_)) => Ordering::Greater,
                    (None, None) => Ordering::Equal,
                },
            };
            primary
                .then_with(|| a.name.cmp(&b.name))
                .then_with(|| a.process.pid.cmp(&b.process.pid))
                .then_with(|| a.process.start.cmp(&b.process.start))
        });
        let selected = choices
            .selected
            .filter(|sel| rows.iter().any(|r| r.process == *sel));
        let _ = self.capacity;
        View {
            rows,
            sort: choices.sort,
            descending: choices.descending,
            selected,
            summary: self.summary.clone(),
        }
    }
}
