use crate::{AppKey, StartRow, State, Status, Why};
use alder_view::{Permille, Text};

/// One row of "Your apps", as words and a ratio.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppView {
    /// Which app.
    pub key: AppKey,
    /// Its name.
    pub name: Text,
    /// The line under the name.
    pub line: Text,
    /// At the right: "Ready", or the size so far. Empty when there is nothing to say.
    pub trailing: Text,
    /// Installed and usable.
    pub ready: bool,
    /// A bar is drawn when the app is installing; `None` in it means the size is not known yet.
    pub bar: Option<Option<Permille>>,
}

/// One row of "Start here".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartView {
    /// Which row.
    pub row: StartRow,
    /// Its title.
    pub title: Text,
    /// The line under it.
    pub line: Text,
}

/// The whole window as data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    /// "Your apps".
    pub apps: Vec<AppView>,
    /// "Start here".
    pub start: Vec<StartView>,
    /// The switch.
    pub show_at_sign_in: bool,
    /// The line under the switch when its last move could not be saved.
    pub switch_problem: Option<Text>,
    /// The version line on the left panel.
    pub version: Text,
}

/// Megabytes as the window writes them: decimal, rounded.
fn megabytes(bytes: u64) -> u64 {
    bytes
        .saturating_add(500_000)
        .checked_div(1_000_000)
        .unwrap_or(0)
}

fn ratio(done: u64, total: u64) -> Permille {
    let part = u128::from(done.min(total))
        .saturating_mul(1000)
        .checked_div(u128::from(total))
        .unwrap_or(0);
    Permille::new(u16::try_from(part).unwrap_or(1000)).unwrap_or(Permille::FULL)
}

/// Where a not-yet-installed app comes from, for the line under its name.
fn source(key: AppKey) -> &'static str {
    match key {
        AppKey::Terminal => "the Alder apps",
        AppKey::VsCode => "Microsoft",
        AppKey::Chrome => "Flathub",
    }
}

fn app_view(key: AppKey, status: Status) -> AppView {
    let from = source(key);
    let (line, trailing, ready, bar) = match status {
        Status::Ready => (key.blurb().to_owned(), "Ready".to_owned(), true, None),
        Status::Installing { done, total: 0 } => (
            format!("Installing from {from}"),
            if done == 0 {
                String::new()
            } else {
                format!("{} MB", megabytes(done))
            },
            false,
            Some(None),
        ),
        Status::Installing { done, total } => (
            format!("Installing from {from}"),
            format!("{} of {} MB", megabytes(done), megabytes(total)),
            false,
            Some(Some(ratio(done, total))),
        ),
        Status::Waiting(Why::NoNetwork) => (
            "Waiting for the network".to_owned(),
            String::new(),
            false,
            None,
        ),
        Status::Waiting(Why::Metered) => (
            "Waiting for an unmetered connection".to_owned(),
            String::new(),
            false,
            None,
        ),
        Status::Waiting(Why::LowBattery) => (
            "Waiting for power (battery under 40%)".to_owned(),
            String::new(),
            false,
            None,
        ),
        Status::Waiting(Why::Queued) => (format!("Coming from {from}"), String::new(), false, None),
        Status::Removed => ("Removed".to_owned(), String::new(), false, None),
    };
    AppView {
        key,
        name: Text::new(key.name()),
        line: Text::new(line),
        trailing: Text::new(trailing),
        ready,
        bar,
    }
}

fn start_view(row: StartRow) -> StartView {
    let (title, line) = match row {
        StartRow::Restore => (
            "Restore from a backup",
            "Coming from another Alder? Bring back your files and groves.",
        ),
        StartRow::Find => (
            "Find anything",
            "Press Super and type: apps, files, settings, windows.",
        ),
        StartRow::Grove => (
            "Create your first grove",
            "Ubuntu, Fedora or Arch for your tools, apart from the system.",
        ),
        StartRow::MoreApps => ("Get more apps", "Bazaar installs apps from Flathub."),
        StartRow::Appearance => (
            "Make it yours",
            "Light or dark, and an accent, in Settings.",
        ),
    };
    StartView {
        row,
        title: Text::new(title),
        line: Text::new(line),
    }
}

/// The window for a state. `version` is the line at the foot of the left panel,
/// from [`crate::version_line`].
pub fn view(state: &State, version: &str) -> View {
    View {
        apps: state.apps.iter().map(|(k, s)| app_view(*k, *s)).collect(),
        start: StartRow::ALL.iter().map(|r| start_view(*r)).collect(),
        show_at_sign_in: state.show_at_sign_in,
        switch_problem: state
            .save_failed
            .then(|| Text::new("That could not be saved, so the switch is back as it was.")),
        version: Text::new(version),
    }
}
