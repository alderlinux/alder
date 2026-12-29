//! Welcome's model (#190): the apps Alder brings, the rows of "Start here", and the switch that
//! decides whether the window opens at the next sign-in. Plain data and one reducer, `step`; the
//! app turns each [`Command`] into a launch, a write or a close, and reports what it learned as an
//! [`Event`]. Nothing here reads the machine.
//!
//! The window never blocks the desktop: nothing in it waits, and every state of an app is a value
//! the person can read and walk away from.

pub mod fixtures;
mod release;
pub mod restore;
pub mod restore_view;
mod view;

pub use alder_config::areas::apps::welcome::{SCHEMA, SHOW_AT_SIGN_IN};
pub use release::version_line;
pub use view::{AppView, StartView, View, view};

/// An app Welcome shows under "Your apps".
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum AppKey {
    /// Alder Terminal.
    Terminal,
    /// Visual Studio Code.
    VsCode,
    /// Google Chrome.
    Chrome,
}

impl AppKey {
    /// Every app, in the order the window lists them.
    pub const ALL: [Self; 3] = [Self::Terminal, Self::VsCode, Self::Chrome];

    /// The name shown.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Terminal => "Terminal",
            Self::VsCode => "VS Code",
            Self::Chrome => "Google Chrome",
        }
    }

    /// The line under the name when the app is ready.
    pub const fn blurb(self) -> &'static str {
        match self {
            Self::Terminal => "Command line, with your groves",
            Self::VsCode => "Code editor",
            Self::Chrome => "Web browser",
        }
    }

    /// The primary desktop id of the app, which is how the machine says whether it is installed.
    pub const fn desktop_id(self) -> &'static str {
        match self {
            Self::Terminal => "dev.alderlinux.Terminal",
            Self::VsCode => "code",
            Self::Chrome => "com.google.Chrome",
        }
    }
}

/// Battery percentage threshold below which background downloads pause on battery
/// (`/usr/libexec/alder-download-rules`).
pub const LOW_BATTERY_PERCENT: u8 = 40;

/// Why an app is not installing right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// There is no network.
    NoNetwork,
    /// The connection is metered, and the first-run unit does not download over one.
    Metered,
    /// On battery below 40%, so `alder-download-rules` pauses background downloads.
    LowBattery,
    /// It is next in line.
    Queued,
}

/// Where an app is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Installed and usable.
    Ready,
    /// Arriving from its source (Microsoft or Flathub). `total` is 0 until the size is known, and
    /// then the bar waits.
    Installing {
        /// Bytes fetched.
        done: u64,
        /// Bytes in all, or 0 when not known.
        total: u64,
    },
    /// Not installing, and it says why.
    Waiting(Why),
    /// Previously preinstalled and removed by the user, so it will not be installed again.
    Removed,
}

/// Machine conditions that decide whether an uninstalled app is currently installing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Environment {
    /// Whether a network connection is available.
    pub network_up: bool,
    /// Whether the connection is metered.
    pub metered: bool,
    /// Whether the machine is on battery below [`LOW_BATTERY_PERCENT`].
    pub low_battery: bool,
    /// Whether this app was already preinstalled and removed by the user.
    pub removed: bool,
}

/// Whether UPower readings indicate low battery under `/usr/libexec/alder-download-rules`
/// (`OnBattery == true` and floored `Percentage < 40`). Missing or invalid readings never trigger
/// a pause, matching the script.
#[must_use]
pub fn is_low_battery(on_battery: Option<bool>, percentage: Option<f64>) -> bool {
    if on_battery != Some(true) {
        return false;
    }
    percentage
        .is_some_and(|pct| pct.is_finite() && pct >= 0.0 && pct < f64::from(LOW_BATTERY_PERCENT))
}

/// Whether an OSTree Flatpak repo config (`/var/lib/flatpak/repo/config`) records `app_id` in
/// `[core]` `xa.preinstalled`, meaning `flatpak preinstall` already installed it once and will
/// not reinstall it after user removal.
#[must_use]
pub fn recorded_preinstalled(repo_config: &str, app_id: &str) -> bool {
    if app_id.is_empty() {
        return false;
    }
    let mut in_core = false;
    for line in repo_config.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_core = trimmed == "[core]";
            continue;
        }
        if in_core
            && let Some((key, value)) = trimmed.split_once('=')
            && key.trim() == "xa.preinstalled"
        {
            return value.split(';').any(|entry| {
                let mut parts = entry.trim().split('/');
                parts.next() == Some("app") && parts.next() == Some(app_id)
            });
        }
    }
    false
}

/// Pure decision for one app's [`Status`] from whether it is installed and the current
/// [`Environment`] (#1441).
#[must_use]
pub fn app_status(key: AppKey, installed: bool, env: Environment) -> Status {
    if installed {
        Status::Ready
    } else if key == AppKey::Terminal {
        // The terminal is the image's own, not a download: it is not "installing".
        Status::Waiting(Why::Queued)
    } else if env.removed {
        Status::Removed
    } else if !env.network_up {
        Status::Waiting(Why::NoNetwork)
    } else if env.metered {
        Status::Waiting(Why::Metered)
    } else if env.low_battery {
        Status::Waiting(Why::LowBattery)
    } else {
        Status::Installing { done: 0, total: 0 }
    }
}

/// A row of "Start here".
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum StartRow {
    /// Restore from a backup: the dialog of #573, in this window.
    Restore,
    /// Find anything: the launcher.
    Find,
    /// Create the first grove.
    Grove,
    /// Get more apps: Bazaar.
    MoreApps,
    /// Make it yours: Settings, Appearance.
    Appearance,
}

impl StartRow {
    /// Every row, in the order the window lists them.
    pub const ALL: [Self; 5] = [
        Self::Restore,
        Self::Find,
        Self::Grove,
        Self::MoreApps,
        Self::Appearance,
    ];
}

/// What Welcome knows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    /// "Your apps", in [`AppKey::ALL`] order.
    pub apps: Vec<(AppKey, Status)>,
    /// Whether Welcome opens at the next sign-in.
    pub show_at_sign_in: bool,
    /// The last move of the switch could not be saved.
    pub save_failed: bool,
    /// Done was pressed.
    pub closed: bool,
}

impl Default for State {
    /// Before anything is known: every app waits its turn, and the switch is on.
    fn default() -> Self {
        Self {
            apps: AppKey::ALL
                .iter()
                .map(|k| (*k, Status::Waiting(Why::Queued)))
                .collect(),
            show_at_sign_in: true,
            save_failed: false,
            closed: false,
        }
    }
}

/// What happened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The window opened.
    Started,
    /// The machine says how one app stands.
    AppChanged(AppKey, Status),
    /// The configuration says whether Welcome opens at sign-in.
    ShowRead(bool),
    /// The network came or went; apps that are waiting say so.
    NetworkChanged {
        /// Whether there is a network.
        up: bool,
    },
    /// The person moved the switch.
    ShowToggled(bool),
    /// The value [`Command::WriteShow`] asked for could not be written.
    ShowNotSaved {
        /// The value that was not written.
        wanted: bool,
    },
    /// The person opened a row of "Start here".
    RowOpened(StartRow),
    /// The person pressed Done.
    DonePressed,
}

/// What the app should do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Ask the machine how each app stands, and follow it.
    WatchApps,
    /// Read the switch.
    ReadShow,
    /// Remember the switch.
    WriteShow(bool),
    /// Open what the row names.
    Open(StartRow),
    /// Close the window.
    Close,
}

/// The reducer.
pub fn step(mut state: State, event: Event) -> (State, Vec<Command>) {
    let mut commands = Vec::new();
    match event {
        Event::Started => {
            commands.push(Command::WatchApps);
            commands.push(Command::ReadShow);
        }
        Event::AppChanged(key, status) => {
            if let Some(slot) = state.apps.iter_mut().find(|(k, _)| *k == key) {
                slot.1 = status;
            }
        }
        Event::ShowRead(on) => state.show_at_sign_in = on,
        Event::NetworkChanged { up } => {
            for (_, status) in &mut state.apps {
                *status = match (*status, up) {
                    (Status::Waiting(_), false) => Status::Waiting(Why::NoNetwork),
                    (Status::Waiting(Why::NoNetwork), true) => Status::Waiting(Why::Queued),
                    (other, _) => other,
                };
            }
        }
        Event::ShowToggled(on) => {
            if state.show_at_sign_in != on {
                state.show_at_sign_in = on;
                state.save_failed = false;
                commands.push(Command::WriteShow(on));
            }
        }
        // The switch goes back to what is still stored, so it never shows a choice that the
        // next sign-in will not have (#1143).
        Event::ShowNotSaved { wanted } => {
            state.show_at_sign_in = !wanted;
            state.save_failed = true;
        }
        Event::RowOpened(row) => commands.push(Command::Open(row)),
        Event::DonePressed => {
            state.closed = true;
            commands.push(Command::Close);
        }
    }
    (state, commands)
}

#[cfg(test)]
mod restore_tests;
#[cfg(test)]
mod tests;
