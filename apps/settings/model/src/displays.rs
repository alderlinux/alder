//! Settings → Displays (`#1450`): Night light configuration synced with KWin (`kwinrc
//! [NightColor]` and `org.kde.KWin.NightLight`) plus the display-arrangement handoff to
//! `kcm_kscreen`.
//!
//! Pure state machine, `kwinrc [NightColor]` parser/updater, and view projection (`effects = []`).

use alder_view::{IconName, Label, Text, ViewError};

/// Lowest colour temperature offered in the UI (warm candlelight, Kelvin).
pub const MIN_TEMPERATURE: u32 = 2500;
/// Highest colour temperature offered in the UI (mild evening warmth, Kelvin).
pub const MAX_TEMPERATURE: u32 = 6000;
/// Default Night light colour temperature (Kelvin), matching KWin's default.
pub const DEFAULT_TEMPERATURE: u32 = 4500;
/// Step size for the colour temperature slider (Kelvin).
pub const TEMPERATURE_STEP: u32 = 100;

/// Quick temperature presets offered beside the colour temperature slider.
pub const TEMPERATURE_PRESETS: [(&str, u32); 3] = [
    ("Warm", 3200),
    ("Balanced", DEFAULT_TEMPERATURE),
    ("Mild", 5500),
];

/// Standard evening start times (`HHMM`) for the Manual schedule dropdown.
pub const EVENING_TIMES: [u16; 7] = [1700, 1800, 1900, 2000, 2100, 2200, 2300];
/// Standard morning end times (`HHMM`) for the Manual schedule dropdown.
pub const MORNING_TIMES: [u16; 6] = [500, 600, 700, 800, 900, 1000];

/// When Night light warms the screen (`kwinrc [NightColor] Mode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NightLightSchedule {
    /// Follow local sunset and sunrise (`Mode=Automatic`).
    #[default]
    Automatic,
    /// Follow fixed evening and morning times (`Mode=Times`).
    Manual,
    /// Stay warm at all times (`Mode=Constant`).
    AlwaysOn,
}

impl NightLightSchedule {
    /// All schedules, in the order the segmented control draws them.
    pub const ALL: [Self; 3] = [Self::Automatic, Self::Manual, Self::AlwaysOn];

    /// Stable identifier for focus names and tests.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Automatic => "automatic",
            Self::Manual => "manual",
            Self::AlwaysOn => "always",
        }
    }

    /// Button caption.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Automatic => "Sunset to sunrise",
            Self::Manual => "Manual",
            Self::AlwaysOn => "Always on",
        }
    }

    /// Explanatory subtitle under the Schedule row.
    pub const fn detail(self) -> &'static str {
        match self {
            Self::Automatic => "Warms the screen from sunset until sunrise.",
            Self::Manual => "Warms the screen between the times you choose.",
            Self::AlwaysOn => "Keeps warmer colours on all day.",
        }
    }

    /// Value written to `kwinrc [NightColor] Mode`.
    pub const fn kwin_mode(self) -> &'static str {
        match self {
            Self::Automatic => "Automatic",
            Self::Manual => "Times",
            Self::AlwaysOn => "Constant",
        }
    }

    /// Parses `kwinrc [NightColor] Mode`.
    pub fn from_kwin_mode(word: &str) -> Option<Self> {
        match word.trim() {
            "Automatic" | "Location" => Some(Self::Automatic),
            "Times" => Some(Self::Manual),
            "Constant" => Some(Self::AlwaysOn),
            _ => None,
        }
    }
}

/// Persistent Night light settings stored in `~/.config/kwinrc` under `[NightColor]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NightLightConfig {
    /// `Active=true|false`.
    pub enabled: bool,
    /// `Mode=Automatic|Times|Constant`.
    pub schedule: NightLightSchedule,
    /// `NightTemperature` in Kelvin, clamped to `MIN_TEMPERATURE..=MAX_TEMPERATURE`.
    pub temperature: u32,
    /// `EveningBeginFixed` in `HHMM` (e.g. `1900` for 19:00).
    pub evening_begin: u16,
    /// `MorningBeginFixed` in `HHMM` (e.g. `600` for 06:00).
    pub morning_begin: u16,
}

impl Default for NightLightConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            schedule: NightLightSchedule::Automatic,
            temperature: DEFAULT_TEMPERATURE,
            evening_begin: 1900,
            morning_begin: 600,
        }
    }
}

impl NightLightConfig {
    /// Clamps a Kelvin value into the supported UI range, rounded to the nearest 100 K.
    pub const fn clamp_temperature(kelvin: u32) -> u32 {
        let clamped = if kelvin < MIN_TEMPERATURE {
            MIN_TEMPERATURE
        } else if kelvin > MAX_TEMPERATURE {
            MAX_TEMPERATURE
        } else {
            kelvin
        };
        let half = TEMPERATURE_STEP / 2;
        ((clamped + half) / TEMPERATURE_STEP) * TEMPERATURE_STEP
    }
}

/// Live properties reported by KWin on `org.kde.KWin` `/org/kde/KWin/NightLight`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NightLightLive {
    /// Whether the display supports colour temperature control (`available`).
    pub available: bool,
    /// Whether Night light is enabled in KWin (`enabled`).
    pub enabled: bool,
    /// Whether Night light is actively warming the screen right now (`running`).
    pub running: bool,
    /// Whether Night light is temporarily paused (e.g. from Quick Settings, `inhibited`).
    pub inhibited: bool,
    /// Current colour temperature reported by KWin (`currentTemperature`), if any.
    pub current_temperature: Option<u32>,
}

/// Combined reading from `~/.config/kwinrc` and KWin's D-Bus Night light interface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NightLightHeard {
    /// Settings parsed from `kwinrc [NightColor]`.
    pub config: NightLightConfig,
    /// Live KWin D-Bus state, or `None` when KWin's Night light interface is not reachable.
    pub live: Option<NightLightLive>,
}

/// Formats an `HHMM` value (such as `1900` or `600`) as `"19:00"` or `"06:00"`.
pub fn format_hhmm(hhmm: u16) -> String {
    let hour = (hhmm / 100).min(23);
    let minute = (hhmm % 100).min(59);
    format!("{hour:02}:{minute:02}")
}

/// Parses an `HHMM` integer string (such as `"1900"` or `"0600"`) into a valid `HHMM` value.
pub fn parse_hhmm(text: &str) -> Option<u16> {
    let value: u16 = text.trim().parse().ok()?;
    let hour = value / 100;
    let minute = value % 100;
    (hour < 24 && minute < 60).then_some(hour * 100 + minute)
}

/// Parses `[NightColor]` from `kwinrc` text, falling back to defaults for absent or invalid keys.
pub fn parse_kwinrc_night_light(text: &str) -> NightLightConfig {
    let mut cfg = NightLightConfig::default();
    let mut in_section = false;
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_section = line == "[NightColor]";
            continue;
        }
        if !in_section {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        match key {
            "Active" => match value {
                "true" => cfg.enabled = true,
                "false" => cfg.enabled = false,
                _ => {}
            },
            "Mode" => {
                if let Some(schedule) = NightLightSchedule::from_kwin_mode(value) {
                    cfg.schedule = schedule;
                }
            }
            "NightTemperature" => {
                if let Ok(temp) = value.parse::<u32>() {
                    cfg.temperature = NightLightConfig::clamp_temperature(temp);
                }
            }
            "EveningBeginFixed" => {
                if let Some(time) = parse_hhmm(value) {
                    cfg.evening_begin = time;
                }
            }
            "MorningBeginFixed" => {
                if let Some(time) = parse_hhmm(value) {
                    cfg.morning_begin = time;
                }
            }
            _ => {}
        }
    }
    cfg
}

/// Surgically updates `[NightColor]` keys in `kwinrc` text, preserving every other section,
/// unknown key, comment, and blank line verbatim.
pub fn update_kwinrc_night_light(text: &str, cfg: &NightLightConfig) -> String {
    let temp = NightLightConfig::clamp_temperature(cfg.temperature);
    let desired: [(&str, String); 5] = [
        ("Active", cfg.enabled.to_string()),
        ("Mode", cfg.schedule.kwin_mode().to_owned()),
        ("NightTemperature", temp.to_string()),
        ("EveningBeginFixed", format!("{:04}", cfg.evening_begin)),
        ("MorningBeginFixed", format!("{:04}", cfg.morning_begin)),
    ];

    let mut out: Vec<String> = Vec::new();
    let mut in_section = false;
    let mut saw_section = false;
    let mut written = [false; 5];

    let flush_missing = |out: &mut Vec<String>, written: &mut [bool; 5]| {
        for (idx, (key, value)) in desired.iter().enumerate() {
            if !written[idx] {
                out.push(format!("{key}={value}"));
                written[idx] = true;
            }
        }
    };

    for raw_line in text.lines() {
        let trimmed = raw_line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if in_section {
                flush_missing(&mut out, &mut written);
            }
            in_section = trimmed == "[NightColor]";
            if in_section {
                saw_section = true;
            }
            out.push(raw_line.to_owned());
            continue;
        }
        if in_section
            && let Some((key, _)) = trimmed.split_once('=')
            && let Some(idx) = desired.iter().position(|(k, _)| *k == key.trim())
        {
            if !written[idx] {
                let (k, ref v) = desired[idx];
                out.push(format!("{k}={v}"));
                written[idx] = true;
            }
            continue;
        }
        out.push(raw_line.to_owned());
    }

    if in_section {
        flush_missing(&mut out, &mut written);
    } else if !saw_section {
        if !out.is_empty() && !out.last().is_some_and(String::is_empty) {
            out.push(String::new());
        }
        out.push("[NightColor]".to_owned());
        flush_missing(&mut out, &mut written);
    }

    let mut result = out.join("\n");
    if !result.ends_with('\n') {
        result.push('\n');
    }
    result
}

/// Something that happened on Settings → Displays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DisplaysEvent {
    /// Latest reading from `kwinrc` and KWin's D-Bus Night light interface.
    Heard(NightLightHeard),
    /// User toggled the Night light switch.
    SetEnabled(bool),
    /// User chose a Night light schedule mode.
    SetSchedule(NightLightSchedule),
    /// User changed the Night light colour temperature (Kelvin).
    SetTemperature(u32),
    /// User chose a manual evening start time (`HHMM`).
    SetEveningBegin(u16),
    /// User chose a manual morning end time (`HHMM`).
    SetMorningBegin(u16),
    /// Writing `kwinrc` or notifying KWin failed.
    SaveFailed(String),
    /// User clicked the Display arrangement row (`kcm_kscreen`).
    OpenKscreen,
}

/// Side effect requested by the Displays page state machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DisplaysCommand {
    /// Read `kwinrc [NightColor]` and KWin D-Bus Night light properties.
    Read,
    /// Write `kwinrc [NightColor]` and ask KWin to `reconfigure`.
    Apply(NightLightConfig),
    /// Launch KDE's display arrangement module (`kcm_kscreen`).
    OpenKscreen,
}

/// The Displays page's slice of Settings state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DisplaysState {
    heard: Option<NightLightHeard>,
    kscreen_failed: bool,
    notice: Option<String>,
}

impl DisplaysState {
    /// The last reading heard from KWin / `kwinrc`.
    pub fn heard(&self) -> Option<&NightLightHeard> {
        self.heard.as_ref()
    }

    /// Records whether `kcm_kscreen` failed to start.
    pub(crate) fn set_kscreen_failed(&mut self, failed: bool) {
        self.kscreen_failed = failed;
    }

    fn effective_config(&self) -> NightLightConfig {
        self.heard.map_or_else(NightLightConfig::default, |h| {
            let mut cfg = h.config;
            if let Some(live) = h.live {
                cfg.enabled = live.enabled;
            }
            cfg
        })
    }

    fn available(&self) -> bool {
        self.heard
            .and_then(|h| h.live)
            .is_none_or(|live| live.available)
    }
}

/// Pure transition for Settings → Displays.
pub(crate) fn step(state: &mut DisplaysState, event: DisplaysEvent) -> Option<DisplaysCommand> {
    match event {
        DisplaysEvent::Heard(heard) => {
            state.heard = Some(heard);
            state.notice = None;
            None
        }
        DisplaysEvent::SetEnabled(enabled) => {
            if !state.available() {
                return None;
            }
            let mut cfg = state.effective_config();
            if cfg.enabled == enabled {
                return None;
            }
            cfg.enabled = enabled;
            apply_local(state, cfg);
            Some(DisplaysCommand::Apply(cfg))
        }
        DisplaysEvent::SetSchedule(schedule) => {
            if !state.available() {
                return None;
            }
            let mut cfg = state.effective_config();
            if cfg.schedule == schedule {
                return None;
            }
            cfg.schedule = schedule;
            apply_local(state, cfg);
            Some(DisplaysCommand::Apply(cfg))
        }
        DisplaysEvent::SetTemperature(kelvin) => {
            if !state.available() {
                return None;
            }
            let clamped = NightLightConfig::clamp_temperature(kelvin);
            let mut cfg = state.effective_config();
            if cfg.temperature == clamped {
                return None;
            }
            cfg.temperature = clamped;
            apply_local(state, cfg);
            Some(DisplaysCommand::Apply(cfg))
        }
        DisplaysEvent::SetEveningBegin(hhmm) => {
            if !state.available() || hhmm / 100 >= 24 || hhmm % 100 >= 60 {
                return None;
            }
            let mut cfg = state.effective_config();
            if cfg.evening_begin == hhmm {
                return None;
            }
            cfg.evening_begin = hhmm;
            apply_local(state, cfg);
            Some(DisplaysCommand::Apply(cfg))
        }
        DisplaysEvent::SetMorningBegin(hhmm) => {
            if !state.available() || hhmm / 100 >= 24 || hhmm % 100 >= 60 {
                return None;
            }
            let mut cfg = state.effective_config();
            if cfg.morning_begin == hhmm {
                return None;
            }
            cfg.morning_begin = hhmm;
            apply_local(state, cfg);
            Some(DisplaysCommand::Apply(cfg))
        }
        DisplaysEvent::SaveFailed(reason) => {
            state.notice = Some(reason);
            None
        }
        DisplaysEvent::OpenKscreen => {
            state.kscreen_failed = false;
            Some(DisplaysCommand::OpenKscreen)
        }
    }
}

fn apply_local(state: &mut DisplaysState, cfg: NightLightConfig) {
    state.notice = None;
    let live = state.heard.and_then(|h| h.live).map(|mut l| {
        l.enabled = cfg.enabled;
        l
    });
    state.heard = Some(NightLightHeard { config: cfg, live });
}

// ---- view projection ----

/// One option in a manual schedule time dropdown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimeOption {
    /// Formatted label (`"19:00"`).
    pub label: Text,
    /// `HHMM` value (`1900`).
    pub hhmm: u16,
}

/// The Night light section of Settings → Displays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NightLightView {
    /// Section / row title (`"Night light"`).
    pub title: Text,
    /// Contextual status line (available / active / paused from Quick Settings / description).
    pub hint: Text,
    /// Whether the display supports Night light (`false` disables the controls).
    pub available: bool,
    /// Whether Night light is turned on.
    pub enabled: bool,
    /// Selected schedule mode.
    pub schedule: NightLightSchedule,
    /// Selected colour temperature in Kelvin.
    pub temperature: u32,
    /// Formatted colour temperature readout (e.g. `"4500 K"`).
    pub temperature_text: Text,
    /// Options for the Manual "From" dropdown (always includes the active value).
    pub evening_options: Vec<TimeOption>,
    /// Selected index in `evening_options`.
    pub evening_selected: usize,
    /// Options for the Manual "Until" dropdown (always includes the active value).
    pub morning_options: Vec<TimeOption>,
    /// Selected index in `morning_options`.
    pub morning_selected: usize,
    /// Leading icon for the Night light row.
    pub icon: IconName,
    /// Accessible label for the Night light switch.
    pub switch_label: Label,
}

/// The Display arrangement row linking to `kcm_kscreen`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KscreenRow {
    /// Row title.
    pub title: Text,
    /// Row subtitle (or launch error).
    pub hint: Text,
    /// Accessible label.
    pub label: Label,
}

/// Complete view model for Settings → Displays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Displays {
    /// The Night light section.
    pub night_light: NightLightView,
    /// The Display arrangement handoff row (`kcm_kscreen`).
    pub kscreen: KscreenRow,
    /// Optional error notice when saving fails.
    pub notice: Option<Text>,
}

fn time_options(presets: &[u16], current: u16) -> (Vec<TimeOption>, usize) {
    let mut values: Vec<u16> = presets.to_vec();
    if !values.contains(&current) {
        values.push(current);
        values.sort_unstable();
    }
    let selected = values.iter().position(|&v| v == current).unwrap_or(0);
    let options = values
        .into_iter()
        .map(|hhmm| TimeOption {
            label: Text::new(format_hhmm(hhmm)),
            hhmm,
        })
        .collect();
    (options, selected)
}

/// Projects [`DisplaysState`] into the view model rendered by `alder-settings`.
pub(crate) fn view(state: &DisplaysState) -> Result<Displays, ViewError> {
    let cfg = state.effective_config();
    let live = state.heard.and_then(|h| h.live);
    let available = live.is_none_or(|l| l.available);

    let hint = if !available {
        "Night light is not available on this display."
    } else if cfg.enabled && live.is_some_and(|l| l.inhibited) {
        "Paused from Quick Settings. Resume it from the panel or keep your schedule here."
    } else if cfg.enabled && live.is_some_and(|l| l.running) {
        "Warming the screen now to ease eye strain."
    } else {
        "Warmer colours in the evening to ease eye strain."
    };

    let (evening_options, evening_selected) = time_options(&EVENING_TIMES, cfg.evening_begin);
    let (morning_options, morning_selected) = time_options(&MORNING_TIMES, cfg.morning_begin);

    let kscreen_hint = if state.kscreen_failed {
        "kcm_kscreen could not be started."
    } else {
        "Resolution, scale, refresh rate and layout open in KDE\u{2019}s display settings (kcm_kscreen)."
    };

    Ok(Displays {
        night_light: NightLightView {
            title: Text::new("Night light"),
            hint: Text::new(hint),
            available,
            enabled: cfg.enabled,
            schedule: cfg.schedule,
            temperature: cfg.temperature,
            temperature_text: Text::new(format!("{} K", cfg.temperature)),
            evening_options,
            evening_selected,
            morning_options,
            morning_selected,
            icon: IconName::new("sunset")?,
            switch_label: Label::new("Night light")?,
        },
        kscreen: KscreenRow {
            title: Text::new("Display arrangement"),
            hint: Text::new(kscreen_hint),
            label: Label::new("Open Display arrangement in KDE\u{2019}s settings")?,
        },
        notice: state.notice.as_deref().map(Text::new),
    })
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn kwinrc_parser_and_updater_round_trip_and_preserve_other_groups() {
        let original = "\
# Managed by alder-appearance
[Windows]
FocusPolicy=ClickToFocus

[org.kde.kdecoration2]
ButtonsOnRight=IAX

[NightColor]
Active=true
Mode=Times
NightTemperature=3500
EveningBeginFixed=2000
MorningBeginFixed=0700
LatitudeFixed=51.5
";
        let parsed = parse_kwinrc_night_light(original);
        assert!(parsed.enabled);
        assert_eq!(parsed.schedule, NightLightSchedule::Manual);
        assert_eq!(parsed.temperature, 3500);
        assert_eq!(parsed.evening_begin, 2000);
        assert_eq!(parsed.morning_begin, 700);

        let updated = NightLightConfig {
            enabled: true,
            schedule: NightLightSchedule::AlwaysOn,
            temperature: 3200,
            evening_begin: 2100,
            morning_begin: 600,
        };
        let written = update_kwinrc_night_light(original, &updated);
        assert!(written.contains("[Windows]\nFocusPolicy=ClickToFocus"));
        assert!(written.contains("[org.kde.kdecoration2]\nButtonsOnRight=IAX"));
        assert!(written.contains("LatitudeFixed=51.5"));
        assert!(written.contains("Mode=Constant"));
        assert!(written.contains("NightTemperature=3200"));
        assert!(written.contains("EveningBeginFixed=2100"));
        assert!(written.contains("MorningBeginFixed=0600"));
        assert_eq!(parse_kwinrc_night_light(&written), updated);
    }

    #[test]
    fn kwinrc_updater_creates_night_color_section_when_missing() {
        let original = "[Windows]\nFocusPolicy=ClickToFocus\n";
        let cfg = NightLightConfig {
            enabled: true,
            schedule: NightLightSchedule::Automatic,
            temperature: 4200,
            evening_begin: 1900,
            morning_begin: 600,
        };
        let written = update_kwinrc_night_light(original, &cfg);
        assert!(written.contains("[Windows]\nFocusPolicy=ClickToFocus"));
        assert!(written.contains("[NightColor]\nActive=true\nMode=Automatic\n"));
        assert_eq!(parse_kwinrc_night_light(&written), cfg);
    }

    #[test]
    fn state_machine_toggles_schedule_and_temperature_and_respects_availability() {
        let mut state = DisplaysState::default();
        step(
            &mut state,
            DisplaysEvent::Heard(NightLightHeard {
                config: NightLightConfig::default(),
                live: Some(NightLightLive {
                    available: true,
                    enabled: false,
                    running: false,
                    inhibited: false,
                    current_temperature: None,
                }),
            }),
        );

        let cmd = step(&mut state, DisplaysEvent::SetEnabled(true));
        assert_eq!(
            cmd,
            Some(DisplaysCommand::Apply(NightLightConfig {
                enabled: true,
                ..NightLightConfig::default()
            }))
        );
        // Repeating the same value emits nothing.
        assert_eq!(step(&mut state, DisplaysEvent::SetEnabled(true)), None);

        let cmd = step(
            &mut state,
            DisplaysEvent::SetSchedule(NightLightSchedule::Manual),
        );
        assert!(matches!(
            cmd,
            Some(DisplaysCommand::Apply(c)) if c.schedule == NightLightSchedule::Manual
        ));

        let cmd = step(&mut state, DisplaysEvent::SetTemperature(3180));
        assert!(matches!(
            cmd,
            Some(DisplaysCommand::Apply(c)) if c.temperature == 3200
        ));

        let cmd = step(&mut state, DisplaysEvent::SetEveningBegin(2030));
        assert!(matches!(
            cmd,
            Some(DisplaysCommand::Apply(c)) if c.evening_begin == 2030
        ));
        let v = view(&state).unwrap();
        assert_eq!(
            v.night_light.evening_options[v.night_light.evening_selected]
                .label
                .as_str(),
            "20:30"
        );

        // When KWin reports unavailable, edits are ignored and hint explains why.
        step(
            &mut state,
            DisplaysEvent::Heard(NightLightHeard {
                config: NightLightConfig::default(),
                live: Some(NightLightLive {
                    available: false,
                    enabled: false,
                    running: false,
                    inhibited: false,
                    current_temperature: None,
                }),
            }),
        );
        assert_eq!(step(&mut state, DisplaysEvent::SetEnabled(true)), None);
        let v = view(&state).unwrap();
        assert!(!v.night_light.available);
        assert!(v.night_light.hint.as_str().contains("not available"));
    }

    #[test]
    fn paused_from_quick_settings_is_reflected_in_hint() {
        let mut state = DisplaysState::default();
        step(
            &mut state,
            DisplaysEvent::Heard(NightLightHeard {
                config: NightLightConfig {
                    enabled: true,
                    ..NightLightConfig::default()
                },
                live: Some(NightLightLive {
                    available: true,
                    enabled: true,
                    running: false,
                    inhibited: true,
                    current_temperature: Some(6500),
                }),
            }),
        );
        let v = view(&state).unwrap();
        assert!(v.night_light.enabled);
        assert!(v.night_light.hint.as_str().contains("Quick Settings"));
    }

    proptest! {
        #[test]
        fn kwinrc_updater_round_trips_any_valid_config(
            enabled in any::<bool>(),
            schedule_idx in 0usize..3,
            temp in 1000u32..8000,
            eh in 0u16..24,
            em in 0u16..60,
            mh in 0u16..24,
            mm in 0u16..60,
        ) {
            let cfg = NightLightConfig {
                enabled,
                schedule: NightLightSchedule::ALL[schedule_idx],
                temperature: NightLightConfig::clamp_temperature(temp),
                evening_begin: eh * 100 + em,
                morning_begin: mh * 100 + mm,
            };
            let text = update_kwinrc_night_light("[Windows]\nFocusPolicy=ClickToFocus\n", &cfg);
            prop_assert!(text.contains("[Windows]\nFocusPolicy=ClickToFocus"));
            prop_assert_eq!(parse_kwinrc_night_light(&text), cfg);
        }
    }
}
