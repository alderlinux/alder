//! Startup apps (14k): what starts at sign-in, its measured first-minute
//! impact, and a switch that changes only the next sign-in.
//!
//! - Alder's shell and KWin always start and are excluded from the list.
//! - Groves startup entries remain deferred per Monitor RFC Q7.
//! - This machine only ever reads startup entries and requests `set_startup`:
//!   it never launches, stops, or uninstalls an app.
//! - Unobserved impact and sign-in times are absent, never invented (MN2).
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};

use alder_apps::{AppEntry, Apps, AppsError, Change};
use alder_domain::{AppId, Form, Millis, quantity};
use alder_proc::Bytes;
use alder_view::{AppIconName, Banner, EmptyState, IconName, Lead, Text, Tone, ViewError};

/// Whether an entry belongs to Alder's shell or KWin, which always start and
/// are never listed or toggleable.
#[must_use]
pub fn is_session_component(id: &AppId) -> bool {
    let lower = id.as_str().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "dev.alderlinux.shell"
            | "dev.alderlinux.taskbar"
            | "dev.alderlinux.launcher"
            | "dev.alderlinux.notify"
            | "dev.alderlinux.notifyd"
            | "dev.alderlinux.quicksettings"
            | "dev.alderlinux.quick-settings"
            | "dev.alderlinux.wallpaper"
            | "dev.alderlinux.lock"
            | "dev.alderlinux.lockd"
            | "alder-shell"
            | "alder-taskbar"
            | "alder-launcher"
            | "alder-notifyd"
            | "alder-quick-settings"
            | "alder-wallpaper"
            | "alder-lockd"
            | "kwin"
            | "kwin_wayland"
            | "org.kde.kwin"
    ) || lower.starts_with("org.kde.kwin.")
        || lower.starts_with("org.kde.kwin_")
}

/// Measured first-minute cost recorded after sign-in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FirstMinute {
    /// Processor time consumed during the first minute.
    pub cpu: Millis,
    /// Peak resident memory during the first minute.
    pub peak_memory: Bytes,
    /// Observed contribution to sign-in time, if measured.
    pub sign_in_cost: Option<Millis>,
}

/// Impact level derived strictly from measured first-minute observations (or
/// `None` when the app is switched off).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Impact {
    /// Switched off for next sign-in.
    None,
    /// Measured light first-minute use.
    Low,
    /// Measured moderate first-minute use.
    Medium,
    /// Measured heavy first-minute use; the only level rendered in warning ink.
    High,
}

impl Impact {
    /// Classify a measured first-minute observation for an enabled app.
    #[must_use]
    pub const fn from_observation(obs: FirstMinute) -> Self {
        if obs.cpu.get() >= 3_000 || obs.peak_memory.get() >= 500_000_000 {
            Self::High
        } else if obs.cpu.get() >= 1_000 || obs.peak_memory.get() >= 150_000_000 {
            Self::Medium
        } else {
            Self::Low
        }
    }

    /// Only `High` uses warning ink (`14k`).
    #[must_use]
    pub const fn is_warning(self) -> bool {
        matches!(self, Self::High)
    }

    /// English display text.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
        }
    }
}

/// Availability of the startup app store, distinct from an empty or disabled list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Availability {
    /// Initial state before the first read completes.
    #[default]
    Loading,
    /// Startup settings were read successfully.
    Available,
    /// The startup settings backend could not be read.
    Unavailable,
}

/// One tracked startup entry in the state machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartupEntry {
    /// Desktop entry identity.
    pub id: AppId,
    /// Display name.
    pub name: Text,
    /// Description shown while enabled.
    pub description: Option<Text>,
    /// Kit app icon for fixtures.
    pub app_icon: Option<AppIconName>,
    /// Symbolic icon fallback.
    pub icon: Option<IconName>,
    /// Theme icon from desktop entry.
    pub desktop_icon: Option<alder_apps::IconName>,
    /// Last confirmed state from `Apps::startup`.
    pub enabled: bool,
    /// In-flight switch target awaiting write confirmation; rolled back on error.
    pub pending: Option<bool>,
    /// Measured first-minute cost, if observed. Never invented.
    pub observation: Option<FirstMinute>,
}

impl StartupEntry {
    /// State currently shown on the switch.
    #[must_use]
    pub const fn displayed(&self) -> bool {
        match self.pending {
            Some(on) => on,
            None => self.enabled,
        }
    }

    /// Effective impact shown on the row.
    #[must_use]
    pub const fn impact(&self) -> Option<Impact> {
        if !self.displayed() {
            Some(Impact::None)
        } else {
            match self.observation {
                Some(obs) => Some(Impact::from_observation(obs)),
                None => None,
            }
        }
    }
}

/// Inputs to the Startup apps machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartupEvent {
    /// Fresh read from [`Apps::startup`] and optionally [`Apps::list`].
    Synced {
        /// Enabled startup entries from the port, or its error.
        startup: Result<Vec<AppEntry>, AppsError>,
        /// All installed apps, so uninstalled entries are pruned cleanly.
        installed: Option<Vec<AppEntry>>,
    },
    /// Notification from [`Apps::watch`].
    ExternalChanged(Change),
    /// Person toggled the switch for `app` (affects next sign-in only).
    Toggle {
        /// Target desktop app id.
        app: AppId,
        /// Desired state at next sign-in.
        on: bool,
    },
    /// Result of [`StartupCommand::SetStartup`].
    WriteFinished {
        /// Target desktop app id.
        app: AppId,
        /// Value that was requested.
        requested: bool,
        /// Whether the desktop accepted the change.
        result: Result<(), AppsError>,
    },
}

/// Side-effects requested by the Startup apps machine.
/// By construction, no command ever launches, stops, or uninstalls an app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartupCommand {
    /// Re-read startup and installed entries from [`Apps`].
    Reload,
    /// Persist whether `app` starts at the next sign-in via [`Apps::set_startup`].
    SetStartup {
        /// Target desktop app id.
        app: AppId,
        /// Whether to start at next sign-in.
        on: bool,
    },
}

/// Sans-IO state for the Startup apps page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StartupState {
    /// Whether the startup store was read successfully.
    pub availability: Availability,
    /// Known entries (enabled, or disabled during this session / scripted).
    pub entries: BTreeMap<AppId, StartupEntry>,
    /// Measured total sign-in duration, if observed.
    pub sign_in_time: Option<Millis>,
    /// Last refused/failed write notice, cleared on success.
    pub error: Option<Text>,
}

impl StartupState {
    /// Construct an available state from pre-populated entries and optional
    /// measured sign-in duration (used by fixtures and tests).
    #[must_use]
    pub fn from_entries(entries: Vec<StartupEntry>, sign_in_time: Option<Millis>) -> Self {
        let map = entries
            .into_iter()
            .filter(|e| !is_session_component(&e.id))
            .map(|e| (e.id.clone(), e))
            .collect();
        Self {
            availability: Availability::Available,
            entries: map,
            sign_in_time,
            error: None,
        }
    }

    /// Advance the state machine.
    pub fn step(&mut self, event: StartupEvent) -> Vec<StartupCommand> {
        match event {
            StartupEvent::Synced { startup, installed } => {
                self.synced(startup, installed);
                Vec::new()
            }
            StartupEvent::ExternalChanged(change) => match change {
                Change::StartupChanged(_)
                | Change::Installed(_)
                | Change::Removed(_)
                | Change::Updated(_) => vec![StartupCommand::Reload],
                Change::DefaultChanged(_) => Vec::new(),
            },
            StartupEvent::Toggle { app, on } => self.toggle(app, on),
            StartupEvent::WriteFinished {
                app,
                requested,
                result,
            } => {
                self.write_finished(&app, requested, result);
                Vec::new()
            }
        }
    }

    fn synced(
        &mut self,
        startup: Result<Vec<AppEntry>, AppsError>,
        installed: Option<Vec<AppEntry>>,
    ) {
        let Ok(enabled_entries) = startup else {
            self.availability = Availability::Unavailable;
            for entry in self.entries.values_mut() {
                entry.pending = None;
            }
            return;
        };
        self.availability = Availability::Available;
        if let Some(installed) = installed {
            let present: BTreeSet<AppId> = installed.into_iter().map(|e| e.id).collect();
            self.entries.retain(|id, _| present.contains(id));
        }
        let filtered: Vec<AppEntry> = enabled_entries
            .into_iter()
            .filter(|e| !is_session_component(&e.id))
            .collect();
        let enabled_ids: BTreeSet<AppId> = filtered.iter().map(|e| e.id.clone()).collect();
        for (id, entry) in &mut self.entries {
            let now_enabled = enabled_ids.contains(id);
            entry.enabled = now_enabled;
            // External changes supersede any stale optimistic state.
            entry.pending = None;
        }
        for app in filtered {
            self.entries
                .entry(app.id.clone())
                .and_modify(|existing| {
                    existing.name = Text::new(&app.name);
                    if existing.description.is_none() {
                        existing.description = app.generic_name.as_deref().map(Text::new);
                    }
                    if existing.desktop_icon.is_none() {
                        existing.desktop_icon = app.icon.clone();
                    }
                    existing.enabled = true;
                    existing.pending = None;
                })
                .or_insert_with(|| StartupEntry {
                    id: app.id,
                    name: Text::new(&app.name),
                    description: app.generic_name.as_deref().map(Text::new),
                    app_icon: None,
                    icon: None,
                    desktop_icon: app.icon,
                    enabled: true,
                    pending: None,
                    observation: None,
                });
        }
    }

    fn toggle(&mut self, app: AppId, on: bool) -> Vec<StartupCommand> {
        if self.availability != Availability::Available || is_session_component(&app) {
            return Vec::new();
        }
        let Some(entry) = self.entries.get_mut(&app) else {
            return Vec::new();
        };
        if entry.displayed() == on {
            return Vec::new();
        }
        entry.pending = Some(on);
        self.error = None;
        vec![StartupCommand::SetStartup { app, on }]
    }

    fn write_finished(&mut self, app: &AppId, requested: bool, result: Result<(), AppsError>) {
        let Some(entry) = self.entries.get_mut(app) else {
            return;
        };
        if entry.pending != Some(requested) {
            return;
        }
        entry.pending = None;
        match result {
            Ok(()) => {
                entry.enabled = requested;
                self.error = None;
            }
            Err(_) => {
                // Roll back the displayed switch to the confirmed state.
                self.error = Some(Text::new(format!(
                    "Could not change startup setting for {}. Nothing was changed for your next sign-in.",
                    entry.name.as_str()
                )));
            }
        }
    }

    /// Number of enabled startup entries, or `None` when unavailable or loading.
    #[must_use]
    pub fn enabled_count(&self) -> Option<u32> {
        if self.availability != Availability::Available {
            return None;
        }
        let count = self.entries.values().filter(|e| e.displayed()).count();
        u32::try_from(count).ok()
    }

    /// Render the pure view model for the Startup apps page.
    ///
    /// # Errors
    /// Returns [`ViewError`] if a kit icon name or banner label is invalid.
    pub fn view(&self) -> Result<StartupView, ViewError> {
        let unavailable = match self.availability {
            Availability::Unavailable => Some(EmptyState {
                icon: IconName::new("rocket")?,
                title: Text::new("Startup apps unavailable"),
                body: Some(Text::new(
                    "Monitor could not read your startup settings. \
                     Existing entries are unchanged.",
                )),
                actions: Vec::new(),
            }),
            Availability::Loading | Availability::Available => None,
        };
        let error = self
            .error
            .as_ref()
            .map(|detail| -> Result<Banner, ViewError> {
                Ok(Banner {
                    tone: Tone::Warn,
                    icon: Some(IconName::new("circle-alert")?),
                    title: Text::new("Startup setting not saved"),
                    detail: Some(detail.clone()),
                    actions: Vec::new(),
                })
            })
            .transpose()?;
        let mut rows: Vec<StartupRow> = if self.availability == Availability::Available {
            let mut items: Vec<&StartupEntry> = self.entries.values().collect();
            items.sort_by(|a, b| {
                a.name
                    .as_str()
                    .to_lowercase()
                    .cmp(&b.name.as_str().to_lowercase())
                    .then_with(|| a.id.cmp(&b.id))
            });
            items
                .into_iter()
                .map(|entry| {
                    let enabled = entry.displayed();
                    let description = if !enabled {
                        Text::new("Not started at sign-in")
                    } else if let Some(desc) = &entry.description {
                        desc.clone()
                    } else {
                        Text::new("Starts at sign-in")
                    };
                    let lead = if let Some(app) = &entry.app_icon {
                        Lead::App(app.clone())
                    } else if let Some(icon) = &entry.icon {
                        Lead::Icon(icon.clone())
                    } else {
                        Lead::None
                    };
                    StartupRow {
                        id: entry.id.clone(),
                        name: entry.name.clone(),
                        description,
                        lead,
                        desktop_icon: entry.desktop_icon.clone(),
                        impact: entry.impact(),
                        enabled,
                        busy: entry.pending.is_some(),
                    }
                })
                .collect()
        } else {
            Vec::new()
        };
        // Keep a stable order even if empty.
        let enabled_now = rows.iter().filter(|r| r.enabled).count();
        let headline = match self.availability {
            Availability::Unavailable => Text::new(
                "Startup settings could not be read. Turning an app off affects only your next sign-in.",
            ),
            Availability::Loading => Text::new("Reading startup apps…"),
            Availability::Available => match enabled_now {
                0 => Text::new(
                    "No apps start when you sign in. Turning an app on or off affects only your next sign-in; nothing is stopped or uninstalled.",
                ),
                1 => Text::new(
                    "1 app starts when you sign in. Turn it off to save its memory and some seconds at the next sign-in; it stays installed.",
                ),
                n => Text::new(format!(
                    "{n} apps start when you sign in. Turn one off to save its memory and some seconds at the next sign-in; it stays installed."
                )),
            },
        };
        let note = self.sign_in_note();
        // Ensure rows are always empty when unavailable so disabled != unavailable.
        if unavailable.is_some() {
            rows.clear();
        }
        Ok(StartupView {
            headline,
            unavailable,
            error,
            rows,
            note,
        })
    }

    fn sign_in_note(&self) -> Text {
        let base = "Alder’s shell and KWin always start and are not listed.";
        let Some(total) = self.sign_in_time.filter(|t| t.get() > 0) else {
            return Text::new(base);
        };
        let mut heavy: Vec<(&str, u64)> = self
            .entries
            .values()
            .filter(|e| e.displayed() && matches!(e.impact(), Some(Impact::High | Impact::Medium)))
            .filter_map(|e| {
                let cost = e.observation?.sign_in_cost?.get();
                (cost > 0).then_some((e.name.as_str(), cost))
            })
            .collect();
        if heavy.is_empty() {
            return Text::new(base);
        }
        heavy.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        let saved: u64 = heavy
            .iter()
            .fold(0u64, |acc, (_, c)| acc.saturating_add(*c))
            .min(total.get());
        let without = Millis(total.get().saturating_sub(saved));
        let names = join_names(&heavy.iter().map(|(n, _)| *n).collect::<Vec<_>>());
        let total_text = quantity::duration(total, Form::Compact);
        let without_text = quantity::duration(without, Form::Compact);
        Text::new(format!(
            "{base} Signing in takes an estimated {total_text} with everything on, \
             and an estimated {without_text} without {names}."
        ))
    }
}

fn join_names(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [a, b] => format!("{a} and {b}"),
        [rest @ .., last] => format!("{}, and {last}", rest.join(", ")),
    }
}

/// Carry out one [`StartupCommand`] against any [`Apps`] port (`FakeApps` or
/// `GioApps`) and produce the resulting [`StartupEvent`].
pub fn run_command(port: &dyn Apps, command: StartupCommand) -> StartupEvent {
    match command {
        StartupCommand::Reload => StartupEvent::Synced {
            startup: port.startup(),
            installed: port.list().ok(),
        },
        StartupCommand::SetStartup { app, on } => {
            let result = port.set_startup(&app, on);
            StartupEvent::WriteFinished {
                app,
                requested: on,
                result,
            }
        }
    }
}

/// Checked view data for the Startup apps page (14k).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartupView {
    /// Explanation beneath the title.
    pub headline: Text,
    /// Shown when startup settings cannot be read (distinct from empty or disabled).
    pub unavailable: Option<EmptyState>,
    /// Warning banner when a switch write was refused.
    pub error: Option<Banner>,
    /// Startup app rows (Groves group deferred per RFC Q7).
    pub rows: Vec<StartupRow>,
    /// Info band naming shell/KWin exclusion and optional estimated sign-in savings.
    pub note: Text,
}

/// One row on the Startup apps page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartupRow {
    /// Desktop app id.
    pub id: AppId,
    /// Display name.
    pub name: Text,
    /// One-line description ("Not started at sign-in" when disabled).
    pub description: Text,
    /// App icon or symbolic glyph.
    pub lead: Lead,
    /// Theme icon from desktop entry.
    pub desktop_icon: Option<alder_apps::IconName>,
    /// Measured impact (`None`, `Low`, `Medium`, `High`), or absent when enabled
    /// without a first-minute measurement.
    pub impact: Option<Impact>,
    /// Displayed switch state (next sign-in only).
    pub enabled: bool,
    /// Whether a write is currently in flight.
    pub busy: bool,
}
