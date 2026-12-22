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

use alder_config::{Area, Fallback, Key, Kind, Schema};
pub use release::version_line;
pub use view::{AppView, StartView, View, view};

/// `~/.config/alder/apps/welcome.toml`: the one thing Welcome remembers.
pub static SHOW_AT_SIGN_IN: Key = Key {
    path: "show_at_sign_in",
    kind: Kind::Bool,
    fallback: Fallback::Bool(true),
    description: "Open Welcome when I sign in. The switch at the foot of the window.",
    earlier: &[],
};
static KEYS: [Key; 1] = [SHOW_AT_SIGN_IN];
/// Welcome's configuration area.
pub static SCHEMA: Schema = Schema::new(Area::new("apps/welcome"), &KEYS);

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

    /// The desktop id of the app, which is how the machine says whether it is installed.
    pub const fn desktop_id(self) -> &'static str {
        match self {
            Self::Terminal => "dev.alderlinux.Terminal",
            Self::VsCode => "com.visualstudio.code",
            Self::Chrome => "com.google.Chrome",
        }
    }
}

/// Why an app is not installing right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// There is no network.
    NoNetwork,
    /// The connection is metered, and the first-run unit does not download over one.
    Metered,
    /// It is next in line.
    Queued,
}

/// Where an app is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Installed and usable.
    Ready,
    /// Arriving from Flathub. `total` is 0 until the size is known, and then the bar waits.
    Installing {
        /// Bytes fetched.
        done: u64,
        /// Bytes in all, or 0 when not known.
        total: u64,
    },
    /// Not installing, and it says why.
    Waiting(Why),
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
