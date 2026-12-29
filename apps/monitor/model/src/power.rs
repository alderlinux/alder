//! The Power page (14j): measured power draw chart (via
//! `alder_domain::quantity::power`), sourced battery and power-mode figures
//! (never a charge schedule), attributed power estimates (MN10), and the
//! explicit-click power mode state machine (MN6).
//!
//! Invariants:
//! - MN2: absent sources produce no figures and no chart; on a machine with
//!   neither a battery nor a power meter, Power is omitted from the sidebar
//!   (Monitor RFC Q5).
//! - MN6: `PowerCommand::SetPowerProfile` is emitted ONLY by
//!   `PowerEvent::UserSelectedMode` for a mode in `offered`.
//! - MN10: attributed estimates sum to no more than the measured draw, and
//!   exist ONLY when a draw was measured.
#[cfg(test)]
mod tests;

use std::cmp::Reverse;
use std::collections::BTreeMap;

use alder_domain::{
    Percent, Power,
    quantity::{self, DurationText, PowerText},
};
use alder_proc::GroupKey;
use alder_proc::machine::Milliwatts;
use alder_proc::series::{Range, Series};
use alder_view::{
    Chart, Chip, Figure, IconName, Label, Lead, Level, Line, Permille, RowId, SeriesSlot, Text,
    Tone, UsageRow, ViewError,
};

use crate::{BatteryState, ProcessGroup, Readings, groups::Accounts, overview::compact};

/// Maximum rows in "Using the most power".
const MAX_ESTIMATES: usize = 3;

/// Power profile offered by `power-profiles-daemon`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PowerMode {
    /// Lower power draw and cooler operation; demanding work runs slower.
    PowerSaver,
    /// Default balance of responsiveness and battery life.
    Balanced,
    /// Maximum performance; higher power draw and heat.
    Performance,
}

impl PowerMode {
    /// All modes in canonical order.
    pub const ALL: [Self; 3] = [Self::PowerSaver, Self::Balanced, Self::Performance];

    /// D-Bus profile identifier (`power-profiles-daemon`).
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::PowerSaver => "power-saver",
            Self::Balanced => "balanced",
            Self::Performance => "performance",
        }
    }

    /// Parse a `power-profiles-daemon` profile identifier.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "power-saver" => Some(Self::PowerSaver),
            "balanced" => Some(Self::Balanced),
            "performance" => Some(Self::Performance),
            _ => None,
        }
    }

    /// User-facing mode name.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::PowerSaver => "Power saver",
            Self::Balanced => "Balanced",
            Self::Performance => "Performance",
        }
    }

    /// Plain-language trade-off explanation for switching to this mode.
    #[must_use]
    pub const fn trade_off(self) -> &'static str {
        match self {
            Self::PowerSaver => {
                "Power saver reduces power draw and stretches battery life, while demanding work takes longer."
            }
            Self::Balanced => {
                "Balanced restores normal speed while using more power than Power saver."
            }
            Self::Performance => {
                "Performance gives demanding work full speed, with more heat and power draw."
            }
        }
    }
}

/// Snapshot of `power-profiles-daemon` state supplied with a reading.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PowerProfileSnapshot {
    /// Currently active profile, if reported.
    pub active: Option<PowerMode>,
    /// Profiles this machine offers.
    pub offered: Vec<PowerMode>,
}

/// Pure state machine governing power-mode display and changes (MN6).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PowerProfileState {
    /// Last confirmed active profile.
    pub active: Option<PowerMode>,
    /// Profiles offered by `power-profiles-daemon`.
    pub offered: Vec<PowerMode>,
    /// Mode currently awaiting confirmation after a user click.
    pub pending: Option<PowerMode>,
    /// Refusal or error message from the last mode change attempt.
    pub error: Option<Text>,
}

/// Every event that can enter [`PowerProfileState::step`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PowerEvent {
    /// Fresh observation from `power-profiles-daemon`.
    Observed {
        /// Currently active profile.
        active: Option<PowerMode>,
        /// Offered profiles.
        offered: Vec<PowerMode>,
    },
    /// The person explicitly clicked a power mode button (MN6).
    UserSelectedMode(PowerMode),
    /// The service confirmed the requested mode change.
    ProfileApplied(PowerMode),
    /// The service refused or failed to change the mode.
    ProfileRefused {
        /// Mode that was requested.
        mode: PowerMode,
        /// Plain reason for refusal.
        reason: Text,
    },
    /// The person dismissed a refusal notice.
    DismissError,
    /// A periodic hardware reading updated battery, draw, or workload.
    /// Must NEVER emit `SetPowerProfile` (MN6).
    SampleUpdated {
        /// Whether running on battery.
        on_battery: bool,
        /// Measured draw, if any.
        draw: Option<Milliwatts>,
        /// Whether a heavy workload is running.
        heavy_load: bool,
    },
}

/// Effect requested by [`PowerProfileState::step`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerCommand {
    /// Do nothing.
    None,
    /// Request `power-profiles-daemon` to switch to the given mode.
    /// Produced ONLY by [`PowerEvent::UserSelectedMode`] for an offered mode (MN6).
    SetPowerProfile(PowerMode),
}

impl PowerProfileState {
    /// Seed from a reading's profile snapshot.
    #[must_use]
    pub fn from_snapshot(snapshot: Option<&PowerProfileSnapshot>) -> Self {
        let mut state = Self::default();
        if let Some(s) = snapshot {
            let cmd = state.step(PowerEvent::Observed {
                active: s.active,
                offered: s.offered.clone(),
            });
            debug_assert_eq!(cmd, PowerCommand::None);
        }
        state
    }

    /// Advance the power-profile machine. By construction (MN6), ONLY the
    /// `PowerEvent::UserSelectedMode` arm can return `PowerCommand::SetPowerProfile`.
    pub fn step(&mut self, event: PowerEvent) -> PowerCommand {
        match event {
            PowerEvent::Observed { active, offered } => {
                let mut deduped = Vec::new();
                for mode in offered {
                    if !deduped.contains(&mode) {
                        deduped.push(mode);
                    }
                }
                self.offered = deduped;
                self.active = active;
                if self.pending.is_some() && self.pending == active {
                    self.pending = None;
                }
                PowerCommand::None
            }
            PowerEvent::UserSelectedMode(mode) => {
                if !self.offered.contains(&mode) {
                    self.error = Some(Text::new(format!(
                        "{} is not offered on this computer.",
                        mode.label()
                    )));
                    return PowerCommand::None;
                }
                if self.active == Some(mode) {
                    self.pending = None;
                    self.error = None;
                    return PowerCommand::None;
                }
                self.pending = Some(mode);
                self.error = None;
                PowerCommand::SetPowerProfile(mode)
            }
            PowerEvent::ProfileApplied(mode) => {
                self.active = Some(mode);
                if self.pending == Some(mode) {
                    self.pending = None;
                }
                self.error = None;
                PowerCommand::None
            }
            PowerEvent::ProfileRefused { mode, reason } => {
                if self.pending == Some(mode) {
                    self.pending = None;
                }
                self.error = Some(Text::new(format!(
                    "Could not switch to {}: {}",
                    mode.label(),
                    reason.as_str()
                )));
                PowerCommand::None
            }
            PowerEvent::DismissError => {
                self.error = None;
                PowerCommand::None
            }
            PowerEvent::SampleUpdated { .. } => PowerCommand::None,
        }
    }
}

/// Window-local minute trace of measured power draw in milliwatts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PowerMinute(Series);

impl Default for PowerMinute {
    fn default() -> Self {
        Self(Series::new(Range::Minute))
    }
}

impl PowerMinute {
    /// Drop history on poll failure, gap, or missing meter.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Record one sample of measured draw, or reset when absent.
    pub fn record(&mut self, draw: Option<Milliwatts>) {
        match draw {
            Some(mw) => self.0.push(mw.get()),
            None => self.reset(),
        }
    }

    /// History points in milliwatts, oldest first.
    #[must_use]
    pub fn values(&self) -> Vec<Milliwatts> {
        self.0.values().into_iter().map(Milliwatts::new).collect()
    }
}

/// Complete view model for the Power page (14j).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PowerPage {
    /// Headline sentence describing battery and/or measured draw.
    pub headline: Text,
    /// Measured draw chart in watts; absent when no power meter is present (MN2).
    pub chart: Option<PowerChart>,
    /// Summary figures; each absent source is omitted (MN2, no charge schedule).
    pub figures: PowerFigures,
    /// Attributed power estimates, strictly summing to `<= measured_draw`,
    /// empty whenever no draw was measured (MN10).
    pub estimates: Vec<PowerEstimate>,
    /// Explicit estimate label shown above the consumer list when non-empty.
    pub estimates_caption: Option<Text>,
    /// Suggested alternative mode with its trade-off; requires a click (MN6).
    pub suggestion: Option<PowerSuggestion>,
    /// All modes offered on this computer.
    pub offered_modes: Vec<PowerMode>,
    /// Currently active mode, if reported.
    pub active_mode: Option<PowerMode>,
}

/// Measured power draw chart (solid amber area, watts).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PowerChart {
    /// Area chart of draw over the last minute.
    pub chart: Chart,
    /// Current measured draw formatted via `alder_domain::quantity::power`.
    pub drawing: PowerText,
    /// Top axis label in watts.
    pub top: PowerText,
    /// Middle axis label in watts.
    pub middle: PowerText,
    /// Span label (e.g. `"60 s ago"`).
    pub since: Text,
}

/// Summary figures on the Power page; every field is optional (MN2).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PowerFigures {
    /// Battery charge and state (absent on desktops without a battery).
    pub battery: Option<BatteryFigure>,
    /// Estimated time remaining or time to full (absent when unknown).
    pub time_left: Option<TimeLeftFigure>,
    /// Battery capacity against design (absent when UPower does not report it).
    pub health: Option<Percent>,
    /// Charge limit threshold only (never a schedule, RFC Q13).
    pub charge_limit: Option<Percent>,
    /// Active power profile, when `power-profiles-daemon` reports one.
    pub power_mode: Option<PowerMode>,
}

impl PowerFigures {
    /// Whether at least one summary figure is present.
    #[must_use]
    pub fn any(&self) -> bool {
        self.battery.is_some()
            || self.time_left.is_some()
            || self.health.is_some()
            || self.charge_limit.is_some()
            || self.power_mode.is_some()
    }
}

/// Battery charge and state figure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BatteryFigure {
    /// Current charge percentage.
    pub level: Percent,
    /// Discharging, charging, plugged in, or full.
    pub state: BatteryState,
}

impl BatteryFigure {
    /// Secondary caption describing the battery's state.
    #[must_use]
    pub const fn state_label(self) -> Option<&'static str> {
        match self.state {
            BatteryState::OnBattery => Some("on battery"),
            BatteryState::Charging => Some("charging"),
            BatteryState::PluggedIn => Some("plugged in"),
            BatteryState::Full => Some("full"),
            BatteryState::Unknown => None,
        }
    }
}

/// Time remaining or until full figure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimeLeftFigure {
    /// Compact duration (e.g. `"1 h 50 min"`).
    pub duration: DurationText,
    /// Context caption (`"at this rate"` or `"until full"`).
    pub detail: Text,
}

/// One estimated power consumer row (MN10).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PowerEstimate {
    /// Attributed group identity.
    pub group: ProcessGroup,
    /// Kit usage row (one figure: estimated watts).
    pub row: UsageRow,
    /// Desktop theme icon name when supplied by an installed app.
    pub desktop_icon: Option<alder_apps::IconName>,
    /// Raw estimated milliwatts; sum across all rows never exceeds measured draw.
    pub power: Milliwatts,
    /// Formatted power via `alder_domain::quantity::power`.
    pub text: PowerText,
}

/// Suggested mode switch with an explicit trade-off explanation (MN6).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PowerSuggestion {
    /// Offered mode to switch to if the person clicks.
    pub target: PowerMode,
    /// Plain explanation of what switching gains and costs.
    pub explanation: Text,
    /// Button label (the mode's name).
    pub button_label: Text,
}

/// Format milliwatts via the shared [`alder_domain::quantity::power`] formatter.
#[must_use]
pub fn format_power(mw: Milliwatts) -> PowerText {
    quantity::power(Power::from_milliwatts(mw.get()))
}

/// Round watt axis top so idle and heavy draws alike have clean ticks.
pub(crate) fn power_axis(peak_mw: u64) -> u64 {
    const STEPS: &[u64] = &[
        5_000, 10_000, 20_000, 30_000, 60_000, 100_000, 150_000, 200_000, 300_000, 500_000,
    ];
    if let Some(&top) = STEPS.iter().find(|&&step| step >= peak_mw) {
        return top;
    }
    std::iter::successors(Some(1_000_000u64), |d| d.checked_mul(10))
        .flat_map(|d| [1, 2, 5].map(|m| d.saturating_mul(m)))
        .find(|&top| top >= peak_mw)
        .unwrap_or(peak_mw.max(1))
}

/// Pure MN10 power attribution: distributes `measured` milliwatts among
/// candidate groups according to their non-negative activity weights (CPU +
/// GPU), using floor division against `max(capacity_weight, sum(weights))`.
///
/// Guarantees:
/// 1. `measured.is_none()` or `measured == Some(0)` => empty output.
/// 2. `sum(output.milliwatts) <= measured.milliwatts` for EVERY input.
#[must_use]
pub fn attribute_power(
    measured: Option<Milliwatts>,
    weights: &[(ProcessGroup, u64)],
    capacity_weight: u64,
) -> Vec<(ProcessGroup, Milliwatts)> {
    let Some(draw) = measured.filter(|d| d.get() > 0) else {
        return Vec::new();
    };
    let total_weight = weights
        .iter()
        .fold(0u128, |acc, (_, w)| acc.saturating_add(u128::from(*w)));
    if total_weight == 0 {
        return Vec::new();
    }
    let denom = total_weight.max(u128::from(capacity_weight.max(1)));
    let draw_u128 = u128::from(draw.get());
    let mut out: Vec<(ProcessGroup, Milliwatts)> = weights
        .iter()
        .filter_map(|(group, weight)| {
            if *weight == 0 {
                return None;
            }
            let mw = u64::try_from(draw_u128.checked_mul(u128::from(*weight))? / denom).ok()?;
            (mw > 0).then(|| (group.clone(), Milliwatts::new(mw)))
        })
        .collect();
    out.sort_by(|a, b| Reverse(a.1).cmp(&Reverse(b.1)).then_with(|| a.0.cmp(&b.0)));
    out.truncate(MAX_ESTIMATES);
    out
}

/// Choose a sensible mode suggestion from `offered` without ever switching on
/// its own (MN6). Returns `None` if no alternative offered mode exists.
#[must_use]
pub fn suggest_mode(
    active: Option<PowerMode>,
    offered: &[PowerMode],
    on_battery: bool,
    building: bool,
) -> Option<PowerSuggestion> {
    let active = active?;
    let has = |m: PowerMode| offered.contains(&m);
    let target = if on_battery && active != PowerMode::PowerSaver && has(PowerMode::PowerSaver) {
        PowerMode::PowerSaver
    } else if active == PowerMode::PowerSaver && !on_battery && has(PowerMode::Balanced) {
        PowerMode::Balanced
    } else if !on_battery
        && active == PowerMode::Balanced
        && building
        && has(PowerMode::Performance)
    {
        PowerMode::Performance
    } else {
        return None;
    };
    let explanation = match (target, building) {
        (PowerMode::PowerSaver, true) => {
            "Power saver stretches battery life while the build takes longer."
        }
        _ => target.trade_off(),
    };
    Some(PowerSuggestion {
        target,
        explanation: Text::new(explanation),
        button_label: Text::new(target.label()),
    })
}

impl Readings {
    pub(crate) fn power_page(&self, accounts: &Accounts) -> Result<Option<PowerPage>, ViewError> {
        // RFC Q5 / MN2: omit Power when neither battery nor power meter exists.
        if self.battery.is_none() && self.draw.is_none() {
            return Ok(None);
        }
        let chart = power_chart(self.draw, &self.draw_history)?;
        let active_mode = self.power_profile.as_ref().and_then(|p| p.active);
        let offered_modes = self
            .power_profile
            .as_ref()
            .map(|p| {
                let mut deduped = Vec::new();
                for &m in &p.offered {
                    if !deduped.contains(&m) {
                        deduped.push(m);
                    }
                }
                deduped
            })
            .unwrap_or_default();
        let battery_fig = self.battery.map(|b| BatteryFigure {
            level: Percent::from_tenths(u32::from(b.level.get())),
            state: b.state,
        });
        let time_left = self.battery.and_then(|b| {
            let left = b.left.filter(|m| m.0 > 0)?;
            let detail = match b.state {
                BatteryState::Charging => "until full",
                _ => "at this rate",
            };
            Some(TimeLeftFigure {
                duration: compact(left),
                detail: Text::new(detail),
            })
        });
        let health = self
            .battery
            .and_then(|b| b.health)
            .map(|h| Percent::from_tenths(u32::from(h.get())));
        let charge_limit = self
            .battery
            .and_then(|b| b.charge_limit)
            .map(|c| Percent::from_tenths(u32::from(c.get())));
        let figures = PowerFigures {
            battery: battery_fig,
            time_left,
            health,
            charge_limit,
            power_mode: active_mode,
        };
        let estimates = self.power_estimates(accounts)?;
        let estimates_caption =
            (!estimates.is_empty()).then(|| Text::new("Estimated from processor and graphics use"));
        let on_battery = self
            .battery
            .is_some_and(|b| b.state == BatteryState::OnBattery);
        let building = self
            .groves
            .running
            .values()
            .any(|g| matches!(g.activity, crate::Activity::Build { .. }));
        let suggestion = suggest_mode(active_mode, &offered_modes, on_battery, building);
        let headline = power_headline(self.battery, self.draw, &figures);
        Ok(Some(PowerPage {
            headline,
            chart,
            figures,
            estimates,
            estimates_caption,
            suggestion,
            offered_modes,
            active_mode,
        }))
    }

    fn power_estimates(&self, accounts: &Accounts) -> Result<Vec<PowerEstimate>, ViewError> {
        let Some(draw) = self.draw else {
            return Ok(Vec::new());
        };
        let Ok(partition) = &accounts.partition else {
            return Ok(Vec::new());
        };
        let capacity = self.capacity().max(1);
        let gpu_busy = crate::graphics::group_gpu_busy(self, accounts);
        let mut weights: Vec<(ProcessGroup, u64)> = Vec::new();
        for group in &partition.groups {
            if matches!(group.key, ProcessGroup::System) {
                continue;
            }
            let cpu_load = match &group.key {
                ProcessGroup::App(k) => accounts
                    .totals
                    .get(&GroupKey::App(k.clone()))
                    .and_then(|t| t.cpu)
                    .map(|c| c.get())
                    .unwrap_or(0),
                ProcessGroup::Grove(k) => accounts
                    .totals
                    .get(&GroupKey::Grove(k.clone()))
                    .and_then(|t| t.cpu)
                    .map(|c| c.get())
                    .unwrap_or(0),
                ProcessGroup::Other => accounts.other_totals.cpu.map(|c| c.get()).unwrap_or(0),
                ProcessGroup::System => 0,
            };
            // Permille of host CPU capacity + permille of GPU busy (when attributed).
            let cpu_pm =
                u64::try_from(u128::from(cpu_load).saturating_mul(1000) / u128::from(capacity))
                    .unwrap_or(1000)
                    .min(1000);
            let gpu_pm = gpu_busy.get(&group.key).copied().unwrap_or(0).min(1000);
            let combined = cpu_pm.saturating_add(gpu_pm);
            if combined > 0 {
                weights.push((group.key.clone(), combined));
            }
        }
        let allocated = attribute_power(Some(draw.power), &weights, 1000);
        let mut counts: BTreeMap<&ProcessGroup, usize> = BTreeMap::new();
        for group in &partition.groups {
            counts.insert(&group.key, group.members.len());
        }
        let mut out = Vec::with_capacity(allocated.len());
        for (idx, (group, mw)) in allocated.into_iter().enumerate() {
            let count = counts.get(&group).copied().unwrap_or(0);
            let (title, lead, desktop_icon, chip, detail) = match &group {
                ProcessGroup::App(k) => {
                    let Some(app) = self.apps.get(k) else {
                        continue;
                    };
                    let detail = app
                        .tabs
                        .map(|t| Text::new(format!("{t} {}", if t == 1 { "tab" } else { "tabs" })))
                        .or_else(|| {
                            app.windows.map(|w| {
                                Text::new(format!(
                                    "{w} {}",
                                    if w == 1 { "window" } else { "windows" }
                                ))
                            })
                        });
                    (
                        app.name.clone(),
                        app.icon.clone().map_or(Lead::None, Lead::App),
                        app.desktop_icon.clone(),
                        None,
                        detail,
                    )
                }
                ProcessGroup::Grove(k) => {
                    let Some(grove) = self.groves.running.get(k) else {
                        continue;
                    };
                    let detail = match &grove.activity {
                        crate::Activity::Build { command, .. } => {
                            Some(Text::new(format!("Running {}", command.as_str())))
                        }
                        crate::Activity::Idle => Some(Text::new("Idle")),
                        crate::Activity::Unknown => Some(Text::new(format!(
                            "{count} {}",
                            if count == 1 { "process" } else { "processes" }
                        ))),
                    };
                    (
                        Text::new(k.as_str()),
                        Lead::Grove(grove.monogram, grove.dye),
                        None,
                        Some(Chip::Tag {
                            icon: Some(IconName::new("boxes")?),
                            text: Text::new("Grove"),
                        }),
                        detail,
                    )
                }
                ProcessGroup::Other => (
                    Text::new("Other"),
                    Lead::Icon(IconName::new("container")?),
                    None,
                    Some(Chip::Pill {
                        tone: Tone::Warn,
                        text: Text::new("Not named"),
                    }),
                    Some(Text::new(format!(
                        "{count} {} in containers",
                        if count == 1 { "process" } else { "processes" }
                    ))),
                ),
                ProcessGroup::System => continue,
            };
            let power_text = format_power(mw);
            let fig = Figure {
                text: Text::new(power_text.to_string()),
                sub: None,
                meter: None,
                level: Level::Normal,
            };
            let label = Label::new(format!("{}, estimated {power_text}", title.as_str()))?;
            out.push(PowerEstimate {
                group,
                row: UsageRow {
                    id: RowId::new(format!("power-est-{idx}"))?,
                    lead,
                    title,
                    chip,
                    detail,
                    figures: vec![fig],
                    label,
                },
                desktop_icon,
                power: mw,
                text: power_text,
            });
        }
        Ok(out)
    }
}

fn power_chart(
    draw: Option<crate::Draw>,
    history: &[Milliwatts],
) -> Result<Option<PowerChart>, ViewError> {
    let Some(draw) = draw else {
        return Ok(None);
    };
    if history.is_empty() {
        return Ok(None);
    }
    let peak = history
        .iter()
        .map(|m| m.get())
        .max()
        .unwrap_or(0)
        .max(draw.power.get());
    let axis = power_axis(peak);
    let drawing = format_power(draw.power);
    let points: Vec<Permille> = history
        .iter()
        .filter_map(|m| Permille::of(m.get().min(axis), axis))
        .collect();
    if points.is_empty() {
        return Ok(None);
    }
    let samples = points.len();
    Ok(Some(PowerChart {
        chart: Chart {
            label: Label::new(format!("Power draw: {drawing}, last minute"))?,
            lines: vec![Line {
                series: alder_view::Series {
                    slot: SeriesSlot::Storage,
                    name: Text::new("Drawing"),
                    label: Label::new(format!("Drawing: {drawing}"))?,
                    points,
                },
                dashed: false,
            }],
            guides: vec![Permille::new(500)?],
        },
        drawing,
        top: format_power(Milliwatts::new(axis)),
        middle: format_power(Milliwatts::new(axis.div_euclid(2))),
        since: Text::new(format!("{samples} s ago")),
    }))
}

fn power_headline(
    battery: Option<crate::Battery>,
    draw: Option<crate::Draw>,
    figures: &PowerFigures,
) -> Text {
    let draw_text = draw.map(|d| format_power(d.power));
    match (battery, draw_text) {
        (Some(b), Some(w)) => {
            let state = match b.state {
                BatteryState::OnBattery => format!("On battery, drawing {w}."),
                BatteryState::Charging => format!("Charging, drawing {w}."),
                BatteryState::PluggedIn => format!("Plugged in, drawing {w}."),
                BatteryState::Full => format!("Battery full, drawing {w}."),
                BatteryState::Unknown => format!("Drawing {w}."),
            };
            match &figures.time_left {
                Some(t) if b.state == BatteryState::Charging => {
                    Text::new(format!("{state} About {} until full.", t.duration))
                }
                Some(t) => Text::new(format!("{state} About {} left at this rate.", t.duration)),
                None => Text::new(state),
            }
        }
        (Some(b), None) => {
            let level = Percent::from_tenths(u32::from(b.level.get()));
            let state = match b.state {
                BatteryState::OnBattery => format!("On battery at {level}."),
                BatteryState::Charging => format!("Plugged in and charging, at {level}."),
                BatteryState::PluggedIn => format!("Plugged in, battery at {level}."),
                BatteryState::Full => format!("Plugged in, battery full ({level})."),
                BatteryState::Unknown => format!("Battery at {level}."),
            };
            match &figures.time_left {
                Some(t) if b.state == BatteryState::Charging => {
                    Text::new(format!("{state} About {} until full.", t.duration))
                }
                Some(t) => Text::new(format!("{state} About {} left.", t.duration)),
                None => Text::new(state),
            }
        }
        (None, Some(w)) => Text::new(format!("Drawing {w}.")),
        (None, None) => Text::new("Power"),
    }
}
