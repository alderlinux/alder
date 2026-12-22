//! Named states for `--fixture <name>` and for tests. Each is what [`step`] makes of a report
//! from a [`FakeConfig`], so a fixture cannot hold a state the app could not reach.

use alder_config::areas::appearance::SCHEMA;
use alder_config::{FakeConfig, Source, SourceInfo};
use alder_fileops::Path;

use crate::{Event, State, TimeOfDay, report, step};

/// The names [`named`] answers to.
pub const NAMES: [&str; 5] = [
    "appearance-light",
    "appearance-dark",
    "appearance-error",
    "appearance-managed",
    "appearance-unreadable",
];

const HOME: &str = "/home/sam";

/// The state after the store has spoken, with the mockups' update count and sunset.
fn heard(event: Event) -> State {
    let start = State::new(HOME);
    [
        Event::UpdatesWaiting(1),
        Event::DarkAt(TimeOfDay::new(16, 12)),
        event,
    ]
    .into_iter()
    .fold(start, |state, event| step(state, event).0)
}

fn file(text: &str) -> State {
    let store = FakeConfig::new();
    store.put(&SCHEMA, Source::User, text);
    heard(report(&store))
}

/// `13-settings-appearance`: a fresh home.
pub fn appearance_light() -> State {
    heard(report(&FakeConfig::new()))
}

/// `13b-settings-appearance-dark`: the dark style chosen.
pub fn appearance_dark() -> State {
    file("style = \"dark\"\n")
}

/// `13g-settings-file-error`: a value is wrong on line 3.
pub fn appearance_error() -> State {
    file("style = \"light\"\n\naccent = \"orange\"\n")
}

/// `13k-settings-file-unreadable`: the file does not parse.
pub fn appearance_unreadable() -> State {
    file("style = \"light\"\n\n\n\n\n\n[fonts\n")
}

/// `13h-settings-file-managed`: a link into a dotfiles tool's store.
pub fn appearance_managed() -> State {
    let mut event = report(&FakeConfig::new());
    let link = Path::parse(&format!("{HOME}/.config/alder/appearance.toml"));
    let target = Path::parse(&format!("{HOME}/dotfiles/alder/appearance.toml"));
    if let (Event::Reported(report), Ok(link), Ok(target)) = (&mut event, link, target) {
        report.source = SourceInfo::Managed { link, target };
    }
    heard(event)
}

/// A fixture by name, or `None` when there is no such fixture.
pub fn named(name: &str) -> Option<State> {
    match name {
        "appearance-light" => Some(appearance_light()),
        "appearance-dark" => Some(appearance_dark()),
        "appearance-error" => Some(appearance_error()),
        "appearance-managed" => Some(appearance_managed()),
        "appearance-unreadable" => Some(appearance_unreadable()),
        _ => None,
    }
}
