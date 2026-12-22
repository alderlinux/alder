//! The Power page (#418, `21i-settings-power` and `21j-settings-power-desktop-dark`).
//!
//! Two sources, neither copied into the other. The power mode and the battery are the system's,
//! read through [`PowerPort`] from the services quick settings asks. What the computer does when
//! idle, on lid close and on the power button is Alder's (`power.toml`), and the percentage in
//! the taskbar is `desk.toml`'s; a control shows what the file says, never the click.

use std::cell::RefCell;

use alder_config::areas::{desk, power};
use alder_config::{
    Config, ConfigStore, Diagnostic, Key, Severity, SourceInfo, StoreError, Value, Written,
};
use alder_shell_model::quick::{Battery, Profile};
use alder_view::{IconName, Label, Text, ViewError};

/// What the machine says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PowerHeard {
    /// The power mode in use: the one quick settings names.
    pub mode: Option<Profile>,
    /// The modes this computer offers.
    pub offered: Vec<Profile>,
    /// The battery, if there is one.
    pub battery: Option<Battery>,
    /// It has a lid.
    pub lid: bool,
}

/// What the files say.
#[derive(Clone, Debug, PartialEq)]
pub struct PowerConfig {
    /// `power.toml`, effective.
    pub power: Config,
    /// `desk.toml`, effective.
    pub desk: Config,
    /// `power.toml` is kept by another tool, so nothing here writes it.
    pub power_managed: bool,
    /// The same of `desk.toml`.
    pub desk_managed: bool,
    /// The first thing wrong in either file.
    pub problem: Option<String>,
}

/// Which supply a time applies to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Supply {
    /// On the battery.
    Battery,
    /// Plugged in, which a computer without a battery always is.
    PluggedIn,
}

/// What closing the lid does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LidAction {
    /// Sleep.
    Sleep,
    /// Only the screen.
    ScreenOff,
    /// Lock.
    Lock,
    /// Keep running.
    Nothing,
}

impl LidAction {
    /// In the order the list offers them.
    pub const ALL: [Self; 4] = [Self::Sleep, Self::ScreenOff, Self::Lock, Self::Nothing];

    const fn words(self) -> (&'static str, &'static str) {
        match self {
            Self::Sleep => ("sleep", "Sleep"),
            Self::ScreenOff => ("screen_off", "Turn off the screen"),
            Self::Lock => ("lock", "Lock"),
            Self::Nothing => ("nothing", "Do nothing"),
        }
    }
}

/// What the power button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonAction {
    /// The desk asks.
    Ask,
    /// Sleep.
    Sleep,
    /// Shut down.
    ShutDown,
    /// Nothing.
    Nothing,
}

impl ButtonAction {
    /// In the order the list offers them.
    pub const ALL: [Self; 4] = [Self::Ask, Self::Sleep, Self::ShutDown, Self::Nothing];

    const fn words(self) -> (&'static str, &'static str) {
        match self {
            Self::Ask => ("ask", "Ask what to do"),
            Self::Sleep => ("sleep", "Sleep"),
            Self::ShutDown => ("shut_down", "Shut down"),
            Self::Nothing => ("nothing", "Do nothing"),
        }
    }
}

/// One setting of the page, at the value asked for. Times are minutes; 0 is never.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    /// The percentage beside the taskbar's battery.
    Percent(bool),
    /// When the screen turns off.
    ScreenOff(Supply, u16),
    /// When the computer sleeps.
    Sleep(Supply, u16),
    /// The lid.
    Lid(LidAction),
    /// The power button.
    Button(ButtonAction),
}

impl Setting {
    /// Its key.
    pub const fn key(self) -> &'static Key {
        match self {
            Self::Percent(_) => &desk::BATTERY_PERCENT,
            Self::ScreenOff(Supply::Battery, _) => &power::SCREEN_OFF_BATTERY,
            Self::ScreenOff(Supply::PluggedIn, _) => &power::SCREEN_OFF_PLUGGED_IN,
            Self::Sleep(Supply::Battery, _) => &power::SLEEP_BATTERY,
            Self::Sleep(Supply::PluggedIn, _) => &power::SLEEP_PLUGGED_IN,
            Self::Lid(_) => &power::LID,
            Self::Button(_) => &power::POWER_BUTTON,
        }
    }

    /// Its value.
    pub fn value(self) -> Value {
        match self {
            Self::Percent(on) => Value::Bool(on),
            Self::ScreenOff(_, minutes) | Self::Sleep(_, minutes) => Value::Int(minutes.into()),
            Self::Lid(action) => Value::text(action.words().0),
            Self::Button(action) => Value::text(action.words().0),
        }
    }

    /// Whether it lives in `desk.toml` and not in `power.toml`.
    pub const fn in_desk(self) -> bool {
        matches!(self, Self::Percent(_))
    }
}

/// What the Power page asks to have done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerCommand {
    /// Put the computer in this mode.
    Mode(Profile),
    /// Write this setting ([`write_power`]) and read the files again.
    Write(Setting),
}

/// Something that happened on the Power page.
#[derive(Clone, Debug, PartialEq)]
pub enum PowerEvent {
    /// The machine's account: when the page opens, and after every change.
    Heard(PowerHeard),
    /// The files' account.
    Config(PowerConfig),
    /// A power mode was clicked.
    ChooseMode(Profile),
    /// A switch or a list was used.
    Choose(Setting),
    /// The store answered a write.
    Wrote(Result<Written, StoreError>),
}

/// The Power page's part of the app's state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PowerState {
    heard: Option<PowerHeard>,
    config: Option<PowerConfig>,
    unsaved: Option<String>,
}

impl PowerState {
    /// What the machine last said.
    pub fn heard(&self) -> Option<&PowerHeard> {
        self.heard.as_ref()
    }
}

/// Whether `setting` is what the files already say.
fn holds(config: &PowerConfig, setting: Setting) -> bool {
    let file = if setting.in_desk() {
        &config.desk
    } else {
        &config.power
    };
    file.value(setting.key()) == setting.value()
}

/// The next state and what is asked. Only a mode the machine offers is asked for, and a file
/// another tool keeps is never written.
pub(crate) fn step(state: &mut PowerState, event: PowerEvent) -> Option<PowerCommand> {
    match event {
        PowerEvent::Heard(heard) => {
            state.heard = Some(heard);
            None
        }
        PowerEvent::Config(config) => {
            state.config = Some(config);
            state.unsaved = None;
            None
        }
        PowerEvent::ChooseMode(mode) => state
            .heard
            .as_ref()
            .filter(|h| h.mode != Some(mode) && h.offered.contains(&mode))
            .map(|_| PowerCommand::Mode(mode)),
        PowerEvent::Choose(setting) => state
            .config
            .as_ref()
            .filter(|c| {
                let managed = if setting.in_desk() {
                    c.desk_managed
                } else {
                    c.power_managed
                };
                !managed && !holds(c, setting)
            })
            .map(|_| PowerCommand::Write(setting)),
        PowerEvent::Wrote(result) => {
            state.unsaved = result.err().map(|error| match error {
                StoreError::Managed { link, .. } => {
                    format!("{link} is kept by another tool, so it is changed there.")
                }
                StoreError::Unwritable(path) => format!("{path} cannot be written."),
                StoreError::Edit(_) => "That value was refused.".to_owned(),
                StoreError::Io(reason) => reason,
            });
            None
        }
    }
}

fn problem(file: &str, diagnostics: &[Diagnostic]) -> Option<String> {
    diagnostics
        .iter()
        .find(|d| d.severity() == Severity::Error)
        .map(|d| {
            format!(
                "{file} has a mistake on line {}; what it last said is kept.",
                d.line
            )
        })
}

/// The files' account, as the event that carries it.
pub fn power_report(store: &impl ConfigStore) -> PowerEvent {
    let (power_config, mut power_problems) = store.get(&power::SCHEMA);
    let (desk_config, desk_problems) = store.get(&desk::SCHEMA);
    let managed = |source| matches!(source, SourceInfo::Managed { .. });
    let first =
        problem("power.toml", &power_problems).or_else(|| problem("desk.toml", &desk_problems));
    power_problems.clear();
    PowerEvent::Config(PowerConfig {
        power: power_config,
        desk: desk_config,
        power_managed: managed(store.source(&power::SCHEMA)),
        desk_managed: managed(store.source(&desk::SCHEMA)),
        problem: first,
    })
}

/// Carries out a [`PowerCommand::Write`], as the event that answers it.
pub fn write_power(store: &impl ConfigStore, setting: Setting) -> PowerEvent {
    let schema = if setting.in_desk() {
        &desk::SCHEMA
    } else {
        &power::SCHEMA
    };
    PowerEvent::Wrote(store.set(schema, setting.key(), setting.value()))
}

/// The battery group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatteryRow {
    /// Its glyph, the taskbar's.
    pub icon: IconName,
    /// "82% · about 5 h 20 min left".
    pub words: Text,
    /// 0 to 100.
    pub percent: u8,
    /// The switch for the percentage in the taskbar.
    pub in_taskbar: bool,
}

/// One power mode.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModeRow {
    /// The mode.
    pub mode: Profile,
    /// Its glyph.
    pub icon: IconName,
    /// Its name.
    pub title: Text,
    /// What it costs.
    pub detail: Text,
    /// It is the one in use.
    pub chosen: bool,
    /// What assistive technology reads.
    pub label: Label,
}

/// A list to choose one value from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    /// "On battery" or "Plugged in", where there are two.
    pub caption: Option<Text>,
    /// What assistive technology reads.
    pub label: Label,
    /// Each option and the setting choosing it asks for.
    pub options: Vec<(Text, Setting)>,
    /// The option the file holds.
    pub selected: usize,
    /// The file is kept by another tool.
    pub read_only: bool,
}

/// A row with its lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChoiceRow {
    /// The row's name.
    pub title: Text,
    /// A line under it.
    pub detail: Option<Text>,
    /// One list, or one for each supply.
    pub choices: Vec<Choice>,
}

/// The Power page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Power {
    /// The battery first, on a computer that has one.
    pub battery: Option<BatteryRow>,
    /// The modes on offer.
    pub modes: Vec<ModeRow>,
    /// Screen off and sleep; empty until the files are read.
    pub idle: Vec<ChoiceRow>,
    /// The lid, on a computer with a battery and a lid.
    pub lid: Option<ChoiceRow>,
    /// The power button, on a computer without a battery.
    pub button: Option<ChoiceRow>,
    /// Something wrong with a file or a write.
    pub notice: Option<Text>,
}

/// The times a list offers, in minutes. Never (0) is offered last.
pub const TIMES: [u16; 7] = [1, 2, 5, 10, 15, 30, 60];

/// "5 min", "2 h", "Never".
fn time_words(minutes: u16) -> String {
    match minutes {
        0 => "Never".to_owned(),
        m if m >= 60 && m.is_multiple_of(60) => format!("{} h", m.saturating_div(60)),
        m => format!("{m} min"),
    }
}

/// The list for a time: the usual ones, and the file's own if it is another.
fn times(held: u16) -> Vec<u16> {
    let mut all = TIMES.to_vec();
    if held != 0 && !all.contains(&held) {
        all.push(held);
        all.sort_unstable();
    }
    all.push(0);
    all
}

fn choice(
    caption: Option<&str>,
    label: String,
    held: usize,
    options: Vec<(String, Setting)>,
    read_only: bool,
) -> Result<Choice, ViewError> {
    Ok(Choice {
        caption: caption.map(Text::new),
        label: Label::new(label)?,
        selected: held,
        options: options
            .into_iter()
            .map(|(words, setting)| (Text::new(words), setting))
            .collect(),
        read_only,
    })
}

fn idle_row(
    title: &str,
    detail: Option<&str>,
    config: &PowerConfig,
    laptop: bool,
    of: impl Fn(Supply, u16) -> Setting,
) -> Result<ChoiceRow, ViewError> {
    let supplies: &[(Supply, Option<&str>)] = if laptop {
        &[
            (Supply::Battery, Some("On battery")),
            (Supply::PluggedIn, Some("Plugged in")),
        ]
    } else {
        &[(Supply::PluggedIn, None)]
    };
    let choices = supplies
        .iter()
        .map(|(supply, caption)| {
            let key = of(*supply, 0).key();
            let held = u16::try_from(config.power.int(key)).unwrap_or(0);
            let all = times(held);
            let selected = all.iter().position(|m| *m == held).unwrap_or(0);
            let options = all
                .into_iter()
                .map(|m| (time_words(m), of(*supply, m)))
                .collect();
            let label = match caption {
                Some(c) => format!("{title}, {}", c.to_lowercase()),
                None => title.to_owned(),
            };
            choice(*caption, label, selected, options, config.power_managed)
        })
        .collect::<Result<_, ViewError>>()?;
    Ok(ChoiceRow {
        title: Text::new(title),
        detail: detail.map(Text::new),
        choices,
    })
}

fn action_row<A: Copy>(
    title: &str,
    detail: Option<&str>,
    config: &PowerConfig,
    key: &Key,
    all: &[A],
    words: impl Fn(A) -> (&'static str, &'static str),
    setting: impl Fn(A) -> Setting,
) -> Result<ChoiceRow, ViewError> {
    let held = config.power.text(key);
    let selected = all.iter().position(|a| words(*a).0 == held).unwrap_or(0);
    let options = all
        .iter()
        .map(|a| (words(*a).1.to_owned(), setting(*a)))
        .collect();
    Ok(ChoiceRow {
        title: Text::new(title),
        detail: detail.map(Text::new),
        choices: vec![choice(
            None,
            title.to_owned(),
            selected,
            options,
            config.power_managed,
        )?],
    })
}

fn battery_glyph(battery: Battery) -> &'static str {
    match (battery.charging, battery.percent) {
        (true, _) => "battery-charging",
        (_, 0..=10) => "battery-warning",
        (_, 11..=30) => "battery-low",
        (_, 31..=84) => "battery-medium",
        _ => "battery-full",
    }
}

fn mode_row(mode: Profile, chosen: bool) -> Result<ModeRow, ViewError> {
    let (icon, detail) = match mode {
        Profile::PowerSaver => ("leaf", "Longer on battery; slower and quieter."),
        Profile::Balanced => ("gauge", "Fast when you need it."),
        Profile::Performance => ("zap", "As fast as it can go; warmer and louder."),
    };
    Ok(ModeRow {
        mode,
        icon: IconName::new(icon)?,
        title: Text::new(mode.label()),
        detail: Text::new(detail),
        chosen,
        label: Label::new(format!("{}, {detail}", mode.label()))?,
    })
}

/// What the Power page shows.
pub(crate) fn view(state: &PowerState) -> Result<Power, ViewError> {
    let empty = PowerHeard::default();
    let heard = state.heard.as_ref().unwrap_or(&empty);
    let laptop = heard.battery.is_some();
    let config = state.config.as_ref();
    let battery = heard
        .battery
        .zip(config)
        .map(|(battery, config)| {
            let (percent, time) = battery.lines();
            let words = if time.is_empty() {
                percent
            } else {
                format!("{percent} · {time}")
            };
            Ok::<_, ViewError>(BatteryRow {
                icon: IconName::new(battery_glyph(battery))?,
                words: Text::new(words),
                percent: battery.percent,
                in_taskbar: config.desk.bool(&desk::BATTERY_PERCENT),
            })
        })
        .transpose()?;
    let modes = Profile::ALL
        .into_iter()
        .filter(|m| heard.offered.contains(m))
        .map(|m| mode_row(m, heard.mode == Some(m)))
        .collect::<Result<_, _>>()?;
    let mut idle = Vec::new();
    let (mut lid, mut button) = (None, None);
    // Which rows there are depends on the battery, so both accounts are waited for.
    if let Some(config) = config.filter(|_| state.heard.is_some()) {
        idle.push(idle_row(
            "Turn off the screen",
            None,
            config,
            laptop,
            Setting::ScreenOff,
        )?);
        let stays = (!laptop).then_some("Open apps stay as they are.");
        idle.push(idle_row("Sleep", stays, config, laptop, Setting::Sleep)?);
        if laptop && heard.lid {
            lid = Some(action_row(
                "When the lid is closed",
                Some("With another display connected, it keeps running."),
                config,
                &power::LID,
                &LidAction::ALL,
                LidAction::words,
                Setting::Lid,
            )?);
        }
        if !laptop {
            button = Some(action_row(
                "When the power button is pressed",
                None,
                config,
                &power::POWER_BUTTON,
                &ButtonAction::ALL,
                ButtonAction::words,
                Setting::Button,
            )?);
        }
    }
    let notice = state
        .unsaved
        .clone()
        .or_else(|| config.and_then(|c| c.problem.clone()))
        .or_else(|| {
            config
                .filter(|c| c.power_managed)
                .map(|_| "power.toml is kept by another tool, so it is changed there.".to_owned())
        })
        .map(Text::new);
    Ok(Power {
        battery,
        modes,
        idle,
        lid,
        button,
        notice,
    })
}

/// The port to the machine's power state.
pub trait PowerPort {
    /// What the services say now.
    fn read(&self) -> PowerHeard;
    /// Put the computer in `mode`. A change that fails shows as one that did not happen at the
    /// next [`PowerPort::read`].
    fn set_mode(&self, mode: Profile);
}

/// A machine in memory.
#[derive(Debug, Default)]
pub struct FakePower {
    heard: RefCell<PowerHeard>,
}

impl FakePower {
    /// A machine that says `heard`.
    pub fn new(heard: PowerHeard) -> Self {
        Self {
            heard: RefCell::new(heard),
        }
    }
}

impl PowerPort for FakePower {
    fn read(&self) -> PowerHeard {
        self.heard.borrow().clone()
    }

    fn set_mode(&self, mode: Profile) {
        let mut heard = self.heard.borrow_mut();
        if heard.offered.contains(&mode) {
            heard.mode = Some(mode);
        }
    }
}

#[cfg(test)]
mod tests;
