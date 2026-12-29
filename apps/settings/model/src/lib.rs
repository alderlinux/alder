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

mod about;
mod appearance;
pub mod displays;
pub mod door;
pub mod fixtures;
mod pages;
pub mod power;
pub mod sound;
pub mod updates;

use std::collections::BTreeMap;

use alder_config::areas::appearance::{
    ACCENT, FROST, SCHEMA, STYLE, WALLPAPER_FILE, WALLPAPER_MOOD,
};
use alder_config::{
    Config, ConfigStore, Diagnostic, EditError, Key, SourceInfo, StoreError, Value, Written,
};

pub use about::{
    About, DiskSpace, Fact, FakeSystem, FolderRow, Machine, SystemInfo, cores, device_name,
    disk_size, memory_gb, version,
};
pub use appearance::{
    AccentRow, Appearance, FrostRow, OwnWallpaper, Preview, StyleCard, Swatch, WallpaperChooser,
    WallpaperItem, WallpaperPreview, WallpaperRow,
};
pub use pages::{Body, Elsewhere, Home, Page, View, view};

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
    /// The wallpaper row.
    Wallpaper,
}

/// What the desk can show behind everything.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wallpaper {
    /// Fen, following the time of day.
    Automatic,
    /// Fen at dawn, always.
    Dawn,
    /// Fen at dusk, always.
    Dusk,
    /// Fen at night, always.
    Night,
    /// A picture of the person's own, by path.
    File(String),
}

impl Wallpaper {
    /// The desk's own, in the order they are offered.
    pub const FEN: [Self; 4] = [Self::Automatic, Self::Dawn, Self::Dusk, Self::Night];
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
    /// A choice of the wallpaper row.
    Wallpaper(Wallpaper),
}

impl Change {
    /// The control that asked.
    pub const fn control(&self) -> Control {
        match self {
            Self::Style(_) => Control::Style,
            Self::Accent(_) => Control::Accent,
            Self::Frost(_) => Control::Frost,
            Self::Wallpaper(_) => Control::Wallpaper,
        }
    }

    /// The key of `appearance.toml` it is about.
    pub const fn key(&self) -> &'static Key {
        match self {
            Self::Style(_) => &STYLE,
            Self::Accent(_) => &ACCENT,
            Self::Frost(_) => &FROST,
            Self::Wallpaper(Wallpaper::File(_)) => &WALLPAPER_FILE,
            Self::Wallpaper(
                Wallpaper::Automatic | Wallpaper::Dawn | Wallpaper::Dusk | Wallpaper::Night,
            ) => &WALLPAPER_MOOD,
        }
    }

    /// The value it gives that key.
    pub fn value(&self) -> Value {
        match self {
            Self::Style(style) => Value::text(style.word()),
            Self::Accent(name) => Value::text(name),
            Self::Frost(on) => Value::Bool(*on),
            Self::Wallpaper(Wallpaper::Automatic) => Value::text("automatic"),
            Self::Wallpaper(Wallpaper::Dawn) => Value::text("dawn"),
            Self::Wallpaper(Wallpaper::Dusk) => Value::text("dusk"),
            Self::Wallpaper(Wallpaper::Night) => Value::text("night"),
            Self::Wallpaper(Wallpaper::File(path)) => Value::text(path),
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
    displays: displays::DisplaysState,
    power: power::PowerState,
    updates_page: updates::UpdatesState,
    updates: u32,
    dark_at: Option<TimeOfDay>,
    /// The machine, once About has read it.
    machine: Option<Machine>,
    /// A KDE module that would not start.
    unopened: Option<Page>,
    /// Whether the Wallpaper chooser dialog (`13w`, `13x`) is open over Appearance.
    wallpaper_open: bool,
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
            displays: displays::DisplaysState::default(),
            power: power::PowerState::default(),
            updates_page: updates::UpdatesState::default(),
            updates: 0,
            dark_at: None,
            machine: None,
            unopened: None,
            wallpaper_open: false,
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

    /// The Displays page's part.
    pub fn displays(&self) -> &displays::DisplaysState {
        &self.displays
    }

    /// The Power page's part.
    pub fn power(&self) -> &power::PowerState {
        &self.power
    }

    /// The System Updates page's part.
    pub fn updates(&self) -> &updates::UpdatesState {
        &self.updates_page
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
    /// Something on the Displays page (Night light & display arrangement).
    Displays(displays::DisplaysEvent),
    /// Something on the Power page.
    Power(power::PowerEvent),
    /// Something on the System Updates page.
    Updates(updates::UpdatesEvent),
    /// A row of the sidebar was chosen.
    Select(Page),
    /// A control was used.
    Choose(Change),
    /// The Wallpaper row of Appearance: opens the Wallpaper chooser dialog (`13w`, `13x`).
    OpenWallpaperChooser,
    /// Done, close button or Escape in the Wallpaper chooser dialog.
    CloseWallpaperChooser,
    /// "Choose a picture…" inside the Wallpaper chooser: opens the system file chooser.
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
    /// The answer to [`Command::ReadMachine`].
    MachineRead(Machine),
    /// The row of About that opens the folder of settings files.
    OpenSettingsFolder,
    /// The row of a page Alder has not written.
    OpenModule,
    /// The module of this page could not be started.
    ModuleFailed(Page),
}

/// What the app must do after a [`step`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Nothing.
    None,
    /// Change the machine's sound, then report it with [`sound::SoundEvent::Heard`].
    Sound(sound::SoundCommand),
    /// Read or apply Night light settings on Displays, then report with [`displays::DisplaysEvent`].
    Displays(displays::DisplaysCommand),
    /// Change the power mode or a file, then report it with a [`power::PowerEvent`].
    Power(power::PowerCommand),
    /// Carry out an action for System Updates, then report it with an [`updates::UpdatesEvent`].
    Updates(updates::UpdatesCommand),
    /// Set one key of `appearance.toml`, and answer with [`Event::Wrote`].
    Write(Change),
    /// Read the area again ([`report`]). A write that changes a file's text but no value in
    /// force is not announced by the store, so the wait is ended by asking.
    Read,
    /// Open this file in Editor.
    OpenInEditor(String),
    /// Show this file in Files.
    ShowInFiles(String),
    /// Ask for a picture, and answer with [`Event::Choose`] of that file.
    OpenWallpaper,
    /// Read the machine ([`Machine::read`]), and answer with [`Event::MachineRead`].
    ReadMachine,
    /// Show the folder of settings files in Files.
    OpenSettingsFolder,
    /// Start `kcmshell6` with this module, for this page.
    OpenModule(Page, &'static str),
}

/// The next state and the command to carry out. Total: every event has an answer.
pub fn step(mut state: State, event: Event) -> (State, Command) {
    let command = match event {
        Event::Started => entered(state.page),
        Event::Select(page) => {
            let left = state.page == Page::Sound && page != Page::Sound;
            if page != Page::Appearance {
                state.wallpaper_open = false;
            }
            state.page = page;
            state.unopened = None;
            if page == Page::Displays {
                state.displays.set_kscreen_failed(false);
            }
            match left.then(|| state.sound.leave()).flatten() {
                Some(command) => Command::Sound(command),
                None => entered(page),
            }
        }
        Event::Displays(event) => match displays::step(&mut state.displays, event) {
            Some(displays::DisplaysCommand::OpenKscreen) => {
                Command::OpenModule(Page::Displays, "kcm_kscreen")
            }
            Some(command) => Command::Displays(command),
            None => Command::None,
        },
        Event::Power(event) => match power::step(&mut state.power, event) {
            Some(command) => Command::Power(command),
            None => Command::None,
        },
        Event::Updates(event) => {
            let sync_badge = matches!(
                event,
                updates::UpdatesEvent::Snapshot(_)
                    | updates::UpdatesEvent::CheckFailed(_)
                    | updates::UpdatesEvent::RollbackQueued
                    | updates::UpdatesEvent::RollbackCancelled(_)
            );
            let cmd = updates::step(&mut state.updates_page, event);
            if sync_badge {
                state.updates = state.updates_page.waiting_count();
            }
            match cmd {
                Some(command) => Command::Updates(command),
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
        Event::MachineRead(machine) => {
            state.machine = Some(machine);
            Command::None
        }
        Event::OpenSettingsFolder => Command::OpenSettingsFolder,
        Event::OpenModule => {
            state.unopened = None;
            match state.page.home() {
                Home::Module(module) => Command::OpenModule(state.page, module),
                Home::Written | Home::Nowhere(_) => Command::None,
            }
        }
        Event::ModuleFailed(page) => {
            state.unopened = Some(page);
            if page == Page::Displays {
                state.displays.set_kscreen_failed(true);
            }
            Command::None
        }
        Event::Choose(change) => {
            if appearance::writable(&state) && appearance::offered(&change) {
                state.pending.insert(change.control(), change.clone());
                Command::Write(change)
            } else {
                Command::None
            }
        }
        Event::OpenWallpaperChooser => {
            if appearance::writable(&state) {
                state.wallpaper_open = true;
            }
            Command::None
        }
        Event::CloseWallpaperChooser => {
            state.wallpaper_open = false;
            Command::None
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
        Event::Reported(mut report) => {
            // A file that does not parse changes nothing on the desk, so the page keeps what it
            // showed before the mistake rather than the defaults underneath the file.
            if appearance::broken(&report.diagnostics)
                && let Some(before) = &state.report
            {
                report.config = before.config.clone();
            }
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

/// What a page needs when it is shown.
fn entered(page: Page) -> Command {
    match page {
        // Read each time, so that the free space is today's.
        Page::About => Command::ReadMachine,
        Page::Displays => Command::Displays(displays::DisplaysCommand::Read),
        Page::SystemUpdates => Command::Updates(updates::UpdatesCommand::Refresh),
        _ => Command::None,
    }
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
    let mut result = store.set(&SCHEMA, change.key(), change.value());
    // A picture of one's own wins over the mood, so choosing Fen also has to empty it.
    let fen = matches!(change, Change::Wallpaper(chosen) if Wallpaper::FEN.contains(chosen));
    if fen && !store.get(&SCHEMA).0.text(&WALLPAPER_FILE).is_empty() {
        result = result.and_then(|first| {
            store
                .set(&SCHEMA, &WALLPAPER_FILE, Value::text(""))
                .map(|second| match (first, second) {
                    (Written::Unchanged, Written::Unchanged) => Written::Unchanged,
                    (Written::Changed, _) | (_, Written::Changed) => Written::Changed,
                })
        });
    }
    Event::Wrote(change.control(), result)
}

#[cfg(test)]
mod tests;
