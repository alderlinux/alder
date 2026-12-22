//! The model for Alder Settings.
//!
//! The app's whole state is one value, changed by [`step`], which takes an [`Event`] and
//! returns the next [`State`] and the [`Command`] the app must carry out. [`view`] says what
//! the window shows, as `alder-view` data. Nothing here touches a toolkit or the machine, so
//! every behaviour is a test of plain values.
//!
//! A control shows what the file says, never the click: a [`Change`] a person asks for is
//! *pending* until the configuration store reports the area again. [`report`] and [`write`] are
//! the two calls on the store's port ([`ConfigStore`]) that turn into events.

mod appearance;
pub mod fixtures;
mod pages;
pub mod sound;

use std::collections::BTreeMap;

use alder_config::areas::appearance::{ACCENT, FROST, SCHEMA, STYLE};
use alder_config::{
    Config, ConfigStore, Diagnostic, EditError, Key, SourceInfo, StoreError, Value, Written,
};

pub use appearance::{AccentRow, Appearance, FrostRow, Preview, StyleCard, Swatch, WallpaperRow};
pub use pages::{Body, Page, View, view};

/// The three styles a person can choose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// Light.
    Light,
    /// Warm charcoal, the one dark theme.
    Dark,
    /// Follow the sun.
    Auto,
}

impl Style {
    /// Every style, in the order the cards are drawn.
    pub const ALL: [Self; 3] = [Self::Light, Self::Dark, Self::Auto];

    /// The word in `appearance.toml`.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::Auto => "auto",
        }
    }
}

/// A control of the Appearance page that writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Control {
    /// The style cards.
    Style,
    /// The accent swatches.
    Accent,
    /// The frost switch.
    Frost,
}

/// What a person asked a control to be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// A style card.
    Style(Style),
    /// A swatch, by the accent's name in the tokens.
    Accent(String),
    /// The frost switch.
    Frost(bool),
}

impl Change {
    /// The control that asked.
    pub const fn control(&self) -> Control {
        match self {
            Self::Style(_) => Control::Style,
            Self::Accent(_) => Control::Accent,
            Self::Frost(_) => Control::Frost,
        }
    }

    /// The key it sets in `appearance.toml`.
    pub const fn key(&self) -> &'static Key {
        match self {
            Self::Style(_) => &STYLE,
            Self::Accent(_) => &ACCENT,
            Self::Frost(_) => &FROST,
        }
    }

    /// The value it sets.
    pub fn value(&self) -> Value {
        match self {
            Self::Style(style) => Value::text(style.word()),
            Self::Accent(name) => Value::text(name),
            Self::Frost(on) => Value::Bool(*on),
        }
    }
}

/// What the store says about the appearance area now.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    /// The effective configuration.
    pub config: Config,
    /// What is wrong or noted in the files.
    pub diagnostics: Vec<Diagnostic>,
    /// What the person's own file is.
    pub source: SourceInfo,
}

/// A time of day, 00:00 to 23:59.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeOfDay {
    hour: u8,
    minute: u8,
}

impl TimeOfDay {
    /// `None` when there is no such time.
    pub fn new(hour: u8, minute: u8) -> Option<Self> {
        (hour < 24 && minute < 60).then_some(Self { hour, minute })
    }
}

/// Everything the app holds.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    page: Page,
    /// The person's home folder, so that paths under it are shown with `~`.
    home: String,
    report: Option<Report>,
    pending: BTreeMap<Control, Change>,
    /// Why the last write did not happen, when the store did not say the file is managed.
    unsaved: Option<String>,
    sound: sound::SoundState,
    updates: u32,
    dark_at: Option<TimeOfDay>,
}

impl Default for State {
    fn default() -> Self {
        Self::new(String::new())
    }
}

impl State {
    /// Appearance selected, nothing heard from the store yet.
    pub fn new(home: impl Into<String>) -> Self {
        Self {
            page: Page::Appearance,
            home: home.into(),
            report: None,
            pending: BTreeMap::new(),
            unsaved: None,
            sound: sound::SoundState::default(),
            updates: 0,
            dark_at: None,
        }
    }

    /// The selected page.
    pub fn page(&self) -> Page {
        self.page
    }

    /// The Sound page's part.
    pub fn sound(&self) -> &sound::SoundState {
        &self.sound
    }

    /// The change a control has asked for and the store has not answered yet.
    pub fn pending(&self, control: Control) -> Option<&Change> {
        self.pending.get(&control)
    }
}

/// Something that happened to the app.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The window appeared.
    Started,
    /// Something on the Sound page.
    Sound(sound::SoundEvent),
    /// A row of the sidebar was chosen.
    Select(Page),
    /// A control was used.
    Choose(Change),
    /// The wallpaper row was chosen.
    OpenWallpaper,
    /// The banner's "Open in Editor".
    OpenInEditor,
    /// The banner's "Show in Files".
    ShowInFiles,
    /// The store's account of the area: at the start, and after every change.
    Reported(Report),
    /// The store answered a [`Command::Write`].
    Wrote(Control, Result<Written, StoreError>),
    /// How many system updates are waiting.
    UpdatesWaiting(u32),
    /// When "follow the sun" turns dark today, if that is known.
    DarkAt(Option<TimeOfDay>),
}

/// What the app must do after a [`step`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Nothing.
    None,
    /// Change the machine's sound, then report it with [`sound::SoundEvent::Heard`].
    Sound(sound::SoundCommand),
    /// Set one key of `appearance.toml`, and answer with [`Event::Wrote`].
    Write(Change),
    /// Read the area again ([`report`]). A write that changes a file's text but no value in
    /// force is not announced by the store, so the wait is ended by asking.
    Read,
    /// Open this file in Editor.
    OpenInEditor(String),
    /// Show this file in Files.
    ShowInFiles(String),
    /// Open the choice of wallpapers.
    OpenWallpaper,
}

/// The next state and the command to carry out. Total: every event has an answer.
pub fn step(mut state: State, event: Event) -> (State, Command) {
    let command = match event {
        Event::Started => Command::None,
        Event::Select(page) => {
            let left = state.page == Page::Sound && page != Page::Sound;
            state.page = page;
            match left.then(|| state.sound.leave()).flatten() {
                Some(command) => Command::Sound(command),
                None => Command::None,
            }
        }
        Event::Sound(event) => {
            // The tone and the microphone belong to the page on screen.
            let starts = matches!(event, sound::SoundEvent::Test) && state.page != Page::Sound;
            match (!starts)
                .then(|| sound::step(&mut state.sound, event))
                .flatten()
            {
                Some(command) => Command::Sound(command),
                None => Command::None,
            }
        }
        Event::Choose(change) => {
            if appearance::writable(&state) && appearance::offered(&change) {
                state.pending.insert(change.control(), change.clone());
                Command::Write(change)
            } else {
                Command::None
            }
        }
        Event::OpenWallpaper => {
            if appearance::writable(&state) {
                Command::OpenWallpaper
            } else {
                Command::None
            }
        }
        Event::OpenInEditor => {
            appearance::file(&state).map_or(Command::None, Command::OpenInEditor)
        }
        Event::ShowInFiles => appearance::file(&state).map_or(Command::None, Command::ShowInFiles),
        Event::Reported(report) => {
            state.report = Some(report);
            state.pending.clear();
            state.unsaved = None;
            Command::None
        }
        Event::Wrote(control, result) => wrote(&mut state, control, result),
        Event::UpdatesWaiting(count) => {
            state.updates = count;
            Command::None
        }
        Event::DarkAt(time) => {
            state.dark_at = time;
            Command::None
        }
    };
    (state, command)
}

fn wrote(state: &mut State, control: Control, result: Result<Written, StoreError>) -> Command {
    let error = match result {
        Ok(Written::Changed | Written::Unchanged) => return Command::Read,
        Err(error) => error,
    };
    state.pending.remove(&control);
    match error {
        StoreError::Managed { link, target } => {
            if let Some(report) = state.report.as_mut() {
                report.source = SourceInfo::Managed { link, target };
            }
        }
        StoreError::Unwritable(path) => state.unsaved = Some(format!("{path} cannot be written.")),
        StoreError::Edit(error) => state.unsaved = Some(refused(&error)),
        StoreError::Io(reason) => state.unsaved = Some(reason),
    }
    Command::None
}

fn refused(error: &EditError) -> String {
    match error {
        EditError::Rejected(_) => "That value was refused.".to_owned(),
        EditError::Syntax { line, message, .. } => format!("Line {line}: {message}"),
        EditError::NotATable(key) => format!("{key} is not a table."),
        EditError::Unreadable => "The change did not read back, so nothing was written.".to_owned(),
    }
}

/// The store's account of the appearance area, as the event that carries it.
pub fn report(store: &impl ConfigStore) -> Event {
    let (config, diagnostics) = store.get(&SCHEMA);
    Event::Reported(Report {
        config,
        diagnostics,
        source: store.source(&SCHEMA),
    })
}

/// Carries out a [`Command::Write`], as the event that answers it.
pub fn write(store: &impl ConfigStore, change: &Change) -> Event {
    Event::Wrote(
        change.control(),
        store.set(&SCHEMA, change.key(), change.value()),
    )
}

#[cfg(test)]
mod tests;
