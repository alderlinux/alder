//! The Storage page (14h): transfers over the last minute, mounted drives and
//! the processes writing the most. A source that gave nothing shows nothing,
//! never zero.
#[cfg(test)]
mod tests;

use alder_proc::{BytesPerSec, Command, GroupKey, Millis, rates_between};
use alder_view::{
    Chart, Chip, IconName, Label, Line, Permille, Segment, SegmentedMeter, Series, SeriesSlot,
    Text, Tint, ViewError,
};

use crate::{Readings, groups::Accounts, overview::rate, size};

/// Writers listed.
const WRITERS: usize = 5;

/// The whole machine's transfers: now, and over the window's last minute.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Transfers {
    /// Current write rate.
    pub written: Option<BytesPerSec>,
    /// Current read rate.
    pub read: Option<BytesPerSec>,
    /// Write rates in bytes a second, oldest first.
    pub written_history: Vec<u64>,
    /// Read rates, on the same ticks.
    pub read_history: Vec<u64>,
}

/// One mounted drive, as its volume reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drive {
    /// Display name.
    pub name: String,
    /// Where it is mounted.
    pub mount: String,
    /// Plugged in, and ejected from Files.
    pub removable: bool,
    /// Bytes in use.
    pub used: alder_proc::Bytes,
    /// Size of the volume.
    pub total: alder_proc::Bytes,
}

/// What the page draws.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoragePage {
    /// The sentence under the title.
    pub headline: Text,
    /// Absent where the machine gave no transfer counters.
    pub chart: Option<TransferChart>,
    /// Mounted drives, the one with the user's files first.
    pub drives: Vec<DriveRow>,
    /// Most written first.
    pub writers: Vec<Writer>,
}

/// Writing solid, reading dashed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransferChart {
    /// The two lines on one axis.
    pub chart: Chart,
    /// The legend's write figure.
    pub writing: Option<Text>,
    /// The legend's read figure.
    pub reading: Option<Text>,
    /// The top of the axis.
    pub top: Text,
    /// Its middle.
    pub middle: Text,
    /// "60 s ago".
    pub since: Text,
}

/// One drive's row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DriveRow {
    /// Its icon.
    pub icon: IconName,
    /// Its name.
    pub title: Text,
    /// Size, and where a removable one is mounted.
    pub detail: Text,
    /// "212 GB free".
    pub free: Text,
    /// "300 GB used", or where to eject it.
    pub note: Text,
    /// Used against free.
    pub meter: SegmentedMeter,
}

/// One program writing now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Writer {
    /// "rustc in rust", or the program alone.
    pub name: Text,
    /// A grove's chip.
    pub chip: Option<Chip>,
    /// Its rate.
    pub rate: Text,
    /// Both, for assistive technology.
    pub label: Label,
}

/// Programs by the group they run in, most written first. A process with no
/// counter, a counter that went back or no earlier self is left out.
fn writers(r: &Readings, accounts: &Accounts) -> Result<Vec<Writer>, ViewError> {
    let (Some(before), Ok(groups)) = (&r.previous_processes, &accounts.groups) else {
        return Ok(Vec::new());
    };
    let elapsed = Millis::new(r.processes.at().get().saturating_sub(before.at().get()));
    let mut found: std::collections::BTreeMap<(&GroupKey, &Command), u64> = Default::default();
    for group in &groups.groups {
        for p in &group.members {
            let Some(old) = before.lookup(p.process) else {
                continue;
            };
            let written = old
                .usage
                .written
                .zip(p.usage.written)
                .filter(|(a, b)| b >= a)
                .and_then(|_| rates_between(&old.usage, &p.usage, elapsed).ok())
                .and_then(|rates| rates.written);
            if let Some(written) = written {
                let sum = found.entry((&group.key, &p.command)).or_default();
                *sum = sum.saturating_add(written.get());
            }
        }
    }
    let mut found: Vec<_> = found.into_iter().filter(|(_, n)| *n > 0).collect();
    found.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    found.truncate(WRITERS);
    found
        .into_iter()
        .map(|((group, command), written)| {
            let program = crate::apps::program(command.as_str());
            let (name, chip) = match group {
                GroupKey::Grove(grove) => (
                    format!("{program} in {}", grove.as_str()),
                    Some(Chip::Tag {
                        icon: Some(IconName::new("boxes")?),
                        text: Text::new("Grove"),
                    }),
                ),
                GroupKey::App(_) | GroupKey::System => (program, None),
            };
            let written = rate(BytesPerSec::new(written)).to_string();
            Ok(Writer {
                label: Label::new(format!("{name}, writing {written}"))?,
                name: Text::new(name),
                chip,
                rate: Text::new(written),
            })
        })
        .collect()
}

/// The first of 1, 2, 5, 10, 20, ... MB/s that holds the peak, so an idle
/// minute still has a scale and the ticks are round.
pub(crate) fn axis(peak: u64) -> u64 {
    std::iter::successors(Some(1_000_000u64), |d| d.checked_mul(10))
        .flat_map(|d| [1, 2, 5].map(|step| d.saturating_mul(step)))
        .find(|&top| top >= peak)
        .unwrap_or(peak)
}

fn chart(transfers: &Transfers) -> Result<Option<TransferChart>, ViewError> {
    let all = transfers
        .written_history
        .iter()
        .chain(&transfers.read_history);
    let Some(&peak) = all.max() else {
        return Ok(None);
    };
    let axis = axis(peak);
    let line = |name: &str, history: &[u64], now: Option<BytesPerSec>, dashed| {
        let said = now.map_or_else(|| "not measured".to_owned(), |n| rate(n).to_string());
        Ok::<_, ViewError>(Line {
            series: Series {
                slot: SeriesSlot::Storage,
                name: Text::new(name),
                label: Label::new(format!("{name}: {said}"))?,
                points: history
                    .iter()
                    .filter_map(|&n| Permille::of(n, axis))
                    .collect(),
            },
            dashed,
        })
    };
    let written = line(
        "Writing",
        &transfers.written_history,
        transfers.written,
        false,
    )?;
    let read = line("Reading", &transfers.read_history, transfers.read, true)?;
    Ok(Some(TransferChart {
        since: Text::new(format!("{} s ago", written.series.points.len())),
        chart: Chart {
            label: Label::new("Disk writing and reading, last minute")?,
            lines: vec![written, read],
            guides: vec![Permille::new(500)?],
        },
        writing: transfers.written.map(|n| Text::new(rate(n).to_string())),
        reading: transfers.read.map(|n| Text::new(rate(n).to_string())),
        top: Text::new(rate(BytesPerSec::new(axis)).to_string()),
        middle: Text::new(rate(BytesPerSec::new(axis.div_euclid(2))).to_string()),
    }))
}

fn drive(d: &Drive) -> Result<DriveRow, ViewError> {
    let free = d.total.saturating_sub(d.used);
    let used = Permille::of(d.used.get().min(d.total.get()), d.total.get().max(1))
        .ok_or(ViewError::OutOfRange)?;
    let total = size(d.total).to_string();
    let free = size(free).to_string();
    Ok(DriveRow {
        icon: IconName::new(if d.removable { "usb" } else { "hard-drive" })?,
        title: Text::new(&d.name),
        detail: Text::new(if d.removable {
            format!("Mounted at {} · {total}", d.mount)
        } else {
            total
        }),
        note: Text::new(if d.removable {
            "Eject in Files".to_owned()
        } else {
            format!("{} used", size(d.used))
        }),
        meter: SegmentedMeter::new(
            vec![Segment {
                share: used,
                tint: Tint::Series(SeriesSlot::Storage),
            }],
            Label::new(format!("{}: {} used, {free} free", d.name, size(d.used)))?,
        )?,
        free: Text::new(format!("{free} free")),
    })
}

impl Readings {
    pub(crate) fn storage_page(&self, accounts: &Accounts) -> Result<StoragePage, ViewError> {
        let writers = writers(self, accounts)?;
        let mut parts = Vec::new();
        if let Some(top) = writers.first() {
            parts.push(format!(
                "{} is writing {}.",
                top.name.as_str(),
                top.rate.as_str()
            ));
        }
        if let Some(d) = self.drives.first() {
            parts.push(format!(
                "{} of {} is free.",
                size(d.total.saturating_sub(d.used)),
                size(d.total)
            ));
        }
        Ok(StoragePage {
            headline: Text::new(parts.join(" ")),
            chart: chart(&self.disk)?,
            drives: self.drives.iter().map(drive).collect::<Result<_, _>>()?,
            writers,
        })
    }
}
