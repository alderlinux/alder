//! The Network page (14i): one chart for the chosen connection, what is known
//! about it, and in the sample the apps and groves using it. A rate is only
//! ever the difference of one interface's own counters.
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use alder_proc::{BytesPerSec, Millis, rates_between};
use alder_view::{
    Chart, Chip, Figure, IconName, Label, Lead, Level, Line, Permille, RowId, Series, SeriesSlot,
    Text, Tone, UsageRow, ViewError,
};

use crate::{ProcessGroup, Readings, groups::Accounts, overview::rate};

/// One interface's transfers over the window's last minute.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Traffic {
    /// The kernel's name for it.
    pub interface: String,
    /// The Wi-Fi network's name, where this is the Wi-Fi connection.
    pub name: Option<String>,
    /// Receive rate now.
    pub down: Option<BytesPerSec>,
    /// Send rate now.
    pub up: Option<BytesPerSec>,
    /// Receive rates in bytes a second, oldest first.
    pub down_history: Vec<u64>,
    /// Send rates, on the same ticks.
    pub up_history: Vec<u64>,
}

/// Containers' and virtual machines' own plumbing: not a connection a person
/// chose, and its traffic crosses a real one as well.
pub(crate) fn plumbing(interface: &str) -> bool {
    ["veth", "podman", "docker", "virbr", "br-", "cni"]
        .iter()
        .any(|p| interface.starts_with(p))
}

/// What the name of an interface says about it (systemd's naming).
fn kind(interface: &str) -> &'static str {
    let starts = |all: &[&str]| all.iter().any(|p| interface.starts_with(p));
    if starts(&["wl"]) {
        "Wi-Fi"
    } else if starts(&["en", "eth"]) {
        "Wired"
    } else if starts(&["wg", "tun"]) {
        "VPN"
    } else if starts(&["ww"]) {
        "Mobile"
    } else {
        "Network"
    }
}

/// What the page draws.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetworkPage {
    /// Every connection; the first is shown when none was chosen.
    pub links: Vec<LinkView>,
    /// Apps and groves using the network. Empty where nothing measures it.
    pub users: Vec<UsageRow>,
}

impl NetworkPage {
    /// The chosen connection while it exists, otherwise the first.
    #[must_use]
    pub fn shown(&self, chosen: Option<&str>) -> Option<&LinkView> {
        self.links
            .iter()
            .find(|l| Some(l.interface.as_str()) == chosen)
            .or_else(|| self.links.first())
    }
}

/// One connection, ready to draw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkView {
    /// The key a choice is remembered by.
    pub interface: String,
    /// "Wi-Fi", "Wired".
    pub kind: Text,
    /// The network's name, or the interface.
    pub name: Text,
    /// The sentence under the title.
    pub headline: Text,
    /// Down solid, up dashed. Absent before the first rate.
    pub chart: Option<Chart>,
    /// The legend's receive figure.
    pub down: Option<Text>,
    /// The legend's send figure.
    pub up: Option<Text>,
    /// The top of the axis.
    pub top: Text,
    /// Its middle.
    pub middle: Text,
    /// "60 s ago".
    pub since: Text,
}

fn link(t: &Traffic) -> Result<LinkView, ViewError> {
    let peak = t.down_history.iter().chain(&t.up_history).max().copied();
    let axis = crate::storage::axis(peak.unwrap_or_default());
    let line = |name: &str, history: &[u64], now: Option<BytesPerSec>, dashed| {
        let said = now.map_or_else(|| "not measured".to_owned(), |n| rate(n).to_string());
        Ok::<_, ViewError>(Line {
            series: Series {
                slot: SeriesSlot::Network,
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
    let samples = t.down_history.len().max(t.up_history.len());
    let chart = match peak {
        Some(_) => Some(Chart {
            label: Label::new("Network down and up, last minute")?,
            lines: vec![
                line("Down", &t.down_history, t.down, false)?,
                line("Up", &t.up_history, t.up, true)?,
            ],
            guides: vec![Permille::new(500)?],
        }),
        None => None,
    };
    let kind = kind(&t.interface);
    let name = t.name.as_deref().unwrap_or(&t.interface);
    let mut headline = match &t.name {
        Some(name) => format!("{kind} is connected to {name}."),
        None => format!("{kind} on {}.", t.interface),
    };
    if let Some((down, up)) = t.down.zip(t.up) {
        headline.push_str(&format!(" {} down, {} up.", rate(down), rate(up)));
    }
    Ok(LinkView {
        interface: t.interface.clone(),
        kind: Text::new(kind),
        name: Text::new(name),
        headline: Text::new(headline),
        chart,
        down: t.down.map(|n| Text::new(rate(n).to_string())),
        up: t.up.map(|n| Text::new(rate(n).to_string())),
        top: Text::new(rate(BytesPerSec::new(axis)).to_string()),
        middle: Text::new(rate(BytesPerSec::new(axis.div_euclid(2))).to_string()),
        since: Text::new(format!("{samples} s ago")),
    })
}

/// Apps and groves by what their processes moved, receiving first. Nothing
/// without privilege measures this on a live machine, so only a sample has
/// the counters.
fn users(r: &Readings, accounts: &Accounts) -> Result<Vec<UsageRow>, ViewError> {
    let (Some(before), Ok(partition)) = (&r.previous_processes, &accounts.partition) else {
        return Ok(Vec::new());
    };
    let elapsed = Millis::new(r.processes.at().get().saturating_sub(before.at().get()));
    let mut found: BTreeMap<&ProcessGroup, (u64, u64)> = BTreeMap::new();
    for group in &partition.groups {
        for p in &group.members {
            let Some(old) = before.lookup(p.process) else {
                continue;
            };
            let (a, b) = (&old.usage, &p.usage);
            let forward = a.net_rx.zip(b.net_rx).is_some_and(|(a, b)| b >= a)
                && a.net_tx.zip(b.net_tx).is_some_and(|(a, b)| b >= a);
            let Some(rates) = forward.then(|| rates_between(a, b, elapsed).ok()).flatten() else {
                continue;
            };
            if let Some((down, up)) = rates.net_rx.zip(rates.net_tx) {
                let sum = found.entry(&group.key).or_default();
                sum.0 = sum.0.saturating_add(down.get());
                sum.1 = sum.1.saturating_add(up.get());
            }
        }
    }
    let mut found: Vec<_> = found.into_iter().filter(|(_, n)| *n != (0, 0)).collect();
    found.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    found
        .into_iter()
        .enumerate()
        .map(|(i, (key, (down, up)))| {
            let (title, lead, chip, detail) = match key {
                ProcessGroup::App(key) => {
                    let app = r.apps.get(key);
                    let title =
                        app.map_or_else(|| key.as_str().to_owned(), |a| a.name.as_str().to_owned());
                    let lead = app
                        .and_then(|a| a.icon.clone())
                        .map_or(Lead::None, Lead::App);
                    let tabs = app.and_then(|a| a.tabs).map(|n| format!("{n} tabs"));
                    (title, lead, None, tabs)
                }
                ProcessGroup::Grove(key) => {
                    let lead = r
                        .groves
                        .running
                        .get(key)
                        .map_or(Lead::None, |g| Lead::Grove(g.monogram, g.dye));
                    let chip = Chip::Tag {
                        icon: Some(IconName::new("boxes")?),
                        text: Text::new("Grove"),
                    };
                    (key.as_str().to_owned(), lead, Some(chip), None)
                }
                ProcessGroup::Other => (
                    "Other".to_owned(),
                    Lead::Icon(IconName::new("container")?),
                    Some(Chip::Pill {
                        tone: Tone::Warn,
                        text: Text::new("Not named"),
                    }),
                    None,
                ),
                ProcessGroup::System => (
                    "System".to_owned(),
                    Lead::Icon(IconName::new("settings")?),
                    None,
                    None,
                ),
            };
            let figure = |n| Figure {
                text: Text::new(rate(BytesPerSec::new(n)).to_string()),
                sub: None,
                level: Level::Normal,
                meter: None,
            };
            let label = format!(
                "{title}, {} down, {} up",
                rate(BytesPerSec::new(down)),
                rate(BytesPerSec::new(up))
            );
            Ok(UsageRow {
                id: RowId::new(format!("net-{i}"))?,
                lead,
                title: Text::new(title),
                chip,
                detail: detail.map(Text::new),
                figures: vec![figure(down), figure(up)],
                label: Label::new(label)?,
            })
        })
        .collect()
}

impl Readings {
    pub(crate) fn network_page(&self, accounts: &Accounts) -> Result<NetworkPage, ViewError> {
        Ok(NetworkPage {
            links: self.links.iter().map(link).collect::<Result<_, _>>()?,
            users: users(self, accounts)?,
        })
    }
}
