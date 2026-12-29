//! Each Alder app's way in, as one typed value.
//!
//! The caller (the launcher, Files, Groves) builds a [`Door`] and formats it with [`Door::to_args`];
//! the receiving app reads its command line with [`parse`]. Both are in this crate so they cannot
//! disagree (claim OP3 `door_round_trips`: `parse(door.app(), &door.to_args()) == Ok(door)`).
//!
//! The arguments are flag and value pairs and nothing else, so a path is never mistaken for a flag
//! or split on a colon:
//!
//! | App | Door | Arguments |
//! | --- | --- | --- |
//! | Editor | files, each with an optional line and column | `--open PATH`, or `--open-at LINE[:COLUMN] PATH`, repeated |
//! | Terminal | a place, optional pinned identity, and optional folder | `--place host` or `--place grove=NAME [--expect PIN]`, then `--folder PATH` |
//! | Files | show items, or open a folder | `--show PATH` repeated, or `--folder PATH` |
//! | Monitor | a grove or an app | `--grove NAME` or `--app ID` |
//! | Settings | a page | `--page PAGE` |
//! | Groves | a grove, or a non-creating New grove pre-fill | `--grove NAME`, or `--new-grove DISTRO [--name NAME]` |
//!
//! The bus name of each app is `dev.alderlinux.<App>` ([`DoorApp::bus_name`]).

use alder_domain::AppId;
use core::fmt;
pub use groves_core::curated::StarterDistro;
pub use groves_core::entry::EntryRequest;
pub use groves_core::jobs::Pin;
use groves_core::kernel::GroveName;
use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

/// An Alder app that has a door.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DoorApp {
    /// The editor.
    Editor,
    /// The terminal.
    Terminal,
    /// The file manager.
    Files,
    /// The system monitor.
    Monitor,
    /// Settings.
    Settings,
    /// Groves.
    Groves,
}

impl DoorApp {
    /// The app's id, which is also its bus name: `dev.alderlinux.Editor`.
    pub const fn bus_name(self) -> &'static str {
        match self {
            Self::Editor => "dev.alderlinux.Editor",
            Self::Terminal => "dev.alderlinux.Terminal",
            Self::Files => "dev.alderlinux.Files",
            Self::Monitor => "dev.alderlinux.Monitor",
            Self::Settings => "dev.alderlinux.Settings",
            Self::Groves => "dev.alderlinux.Groves",
        }
    }

    /// The app's [`AppId`].
    pub fn app_id(self) -> AppId {
        AppId::new(self.bus_name())
    }
}

/// A line, and optionally a column, in a file. Both count from 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Position {
    /// The line, 1 or more.
    pub line: u32,
    /// The column, 1 or more, if given.
    pub column: Option<u32>,
}

impl Position {
    /// `None` for a line or column of 0.
    pub fn new(line: u32, column: Option<u32>) -> Option<Self> {
        (line > 0 && column != Some(0)).then_some(Self { line, column })
    }
}

/// A file to open, and where in it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FileAt {
    /// The file.
    pub path: PathBuf,
    /// Where to put the cursor.
    pub at: Option<Position>,
}

/// Where a terminal runs.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    /// On the host, shown as "Alder (system)".
    Host,
    /// Inside a grove.
    Grove(GroveName),
}

/// A page of Settings: lower-case letters, digits and `-`, 1 to 63 characters. The names are
/// Settings' own.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SettingsPage(String);

impl SettingsPage {
    /// `None` if `text` is not a page name.
    pub fn parse(text: &str) -> Option<Self> {
        let ok = !text.is_empty()
            && text.len() <= 63
            && text
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        ok.then(|| Self(text.to_owned()))
    }
    /// The name.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// What Files is asked to do.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum FilesDoor {
    /// Open the folder containing each item and select it. Empty: open Files.
    Show(Vec<PathBuf>),
    /// Open this folder.
    Open(PathBuf),
}

/// What Monitor is asked to show.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum MonitorDoor {
    /// A grove's processes and usage.
    Grove(GroveName),
    /// An app's processes.
    App(AppId),
}

/// A non-creating pre-fill for Groves' New grove sheet (#1085, 16g).
///
/// Carries only a validated starting-point distribution ([`StarterDistro`]) and an optional
/// validated suggested grove name (e.g. `"work"`). Confirmation, naming-collision handling, and
/// default selection stay inside Groves; activating or cancelling changes zero user data.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct NewGroveDraft {
    /// Validated starting-point distribution (`fedora`, `ubuntu`, or `arch`).
    pub distro: StarterDistro,
    /// Optional validated suggested grove name (e.g. `"work"`).
    pub suggested_name: Option<GroveName>,
}

impl NewGroveDraft {
    /// A pre-fill for `distro` with Groves' default suggested name for that distribution.
    #[must_use]
    pub const fn new(distro: StarterDistro) -> Self {
        Self {
            distro,
            suggested_name: None,
        }
    }

    /// The same pre-fill with a validated suggested grove name.
    #[must_use]
    pub fn with_name(mut self, name: GroveName) -> Self {
        self.suggested_name = Some(name);
        self
    }
}

/// One app's way in. See the [module documentation](self) for the argument forms.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Door {
    /// Editor: open these files (none: a new window).
    Editor(Vec<FileAt>),
    /// Terminal: a new terminal in `place`, in `folder`.
    Terminal {
        /// Where it runs.
        place: Place,
        /// The folder it starts in, as the place sees it; `None` is the place's own start.
        folder: Option<PathBuf>,
    },
    /// Terminal: a new terminal in a selected grove pinned to an observed container identity
    /// (`--place grove=NAME --expect PIN [--folder PATH]`, #1008).
    TerminalPinned {
        /// The selected grove.
        grove: GroveName,
        /// Pinned identity (`GROVE_ID:CONTAINER_ID` or `adopted:CONTAINER_ID`).
        expect: Pin,
        /// Optional explicit absolute in-grove directory.
        folder: Option<PathBuf>,
    },
    /// Files.
    Files(FilesDoor),
    /// Monitor.
    Monitor(MonitorDoor),
    /// Settings: this page.
    Settings(SettingsPage),
    /// Groves: this grove.
    Groves(GroveName),
    /// Groves: open the non-creating New grove sheet pre-filled with a validated starter choice
    /// and optional suggested name (#1085).
    GrovesNew(NewGroveDraft),
}

/// Why a command line is not a door.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DoorError {
    /// A flag this app does not have.
    UnknownFlag(String),
    /// A flag with no value after it.
    MissingValue(String),
    /// A value that does not parse.
    BadValue(String),
    /// A door that needs a flag (a folder, a grove, a page) and has none.
    Incomplete(String),
}

impl fmt::Display for DoorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownFlag(x) => write!(f, "unknown option {x}"),
            Self::MissingValue(x) => write!(f, "{x} needs a value"),
            Self::BadValue(x) => write!(f, "cannot read {x}"),
            Self::Incomplete(x) => write!(f, "{x} is required"),
        }
    }
}

impl std::error::Error for DoorError {}

impl Door {
    /// The app this door opens.
    pub fn app(&self) -> DoorApp {
        match self {
            Self::Editor(_) => DoorApp::Editor,
            Self::Terminal { .. } | Self::TerminalPinned { .. } => DoorApp::Terminal,
            Self::Files(_) => DoorApp::Files,
            Self::Monitor(_) => DoorApp::Monitor,
            Self::Settings(_) => DoorApp::Settings,
            Self::Groves(_) | Self::GrovesNew(_) => DoorApp::Groves,
        }
    }

    /// Convert a grove-targeted Terminal door into Groves' typed [`EntryRequest`]
    /// (`groves enter NAME [--expect PIN] [--folder PATH]`), with no private syntax.
    #[must_use]
    pub fn to_entry_request(&self) -> Option<EntryRequest> {
        match self {
            Self::Terminal {
                place: Place::Grove(grove),
                folder,
            } => Some(EntryRequest {
                grove: grove.clone(),
                expect: None,
                folder: folder.clone(),
            }),
            Self::TerminalPinned {
                grove,
                expect,
                folder,
            } => Some(EntryRequest {
                grove: grove.clone(),
                expect: Some(expect.clone()),
                folder: folder.clone(),
            }),
            Self::Terminal {
                place: Place::Host, ..
            }
            | Self::Editor(_)
            | Self::Files(_)
            | Self::Monitor(_)
            | Self::Settings(_)
            | Self::Groves(_)
            | Self::GrovesNew(_) => None,
        }
    }

    /// The arguments to give the app (after its own name).
    pub fn to_args(&self) -> Vec<OsString> {
        let mut out: Vec<OsString> = Vec::new();
        let mut put = |parts: &[&OsStr]| out.extend(parts.iter().map(|p| (*p).to_owned()));
        match self {
            Self::Editor(files) => {
                for f in files {
                    match f.at {
                        None => put(&[OsStr::new("--open"), f.path.as_os_str()]),
                        Some(p) => {
                            let at = match p.column {
                                Some(c) => format!("{}:{c}", p.line),
                                None => p.line.to_string(),
                            };
                            put(&[OsStr::new("--open-at"), OsStr::new(&at), f.path.as_os_str()]);
                        }
                    }
                }
            }
            Self::Terminal { place, folder } => {
                let place = match place {
                    Place::Host => "host".to_owned(),
                    Place::Grove(g) => format!("grove={g}"),
                };
                put(&[OsStr::new("--place"), OsStr::new(&place)]);
                if let Some(folder) = folder {
                    put(&[OsStr::new("--folder"), folder.as_os_str()]);
                }
            }
            Self::TerminalPinned {
                grove,
                expect,
                folder,
            } => {
                let place = format!("grove={grove}");
                let pin = expect.text();
                put(&[
                    OsStr::new("--place"),
                    OsStr::new(&place),
                    OsStr::new("--expect"),
                    OsStr::new(&pin),
                ]);
                if let Some(folder) = folder {
                    put(&[OsStr::new("--folder"), folder.as_os_str()]);
                }
            }
            Self::Files(FilesDoor::Show(items)) => {
                for i in items {
                    put(&[OsStr::new("--show"), i.as_os_str()]);
                }
            }
            Self::Files(FilesDoor::Open(folder)) => {
                put(&[OsStr::new("--folder"), folder.as_os_str()]);
            }
            Self::Monitor(MonitorDoor::Grove(g)) => {
                put(&[OsStr::new("--grove"), OsStr::new(g.as_str())]);
            }
            Self::Monitor(MonitorDoor::App(a)) => {
                put(&[OsStr::new("--app"), OsStr::new(a.as_str())]);
            }
            Self::Settings(p) => put(&[OsStr::new("--page"), OsStr::new(p.as_str())]),
            Self::Groves(g) => put(&[OsStr::new("--grove"), OsStr::new(g.as_str())]),
            Self::GrovesNew(draft) => {
                put(&[OsStr::new("--new-grove"), OsStr::new(draft.distro.key())]);
                if let Some(name) = &draft.suggested_name {
                    put(&[OsStr::new("--name"), OsStr::new(name.as_str())]);
                }
            }
        }
        out
    }
}

/// Reads the arguments the app was started with as its door.
///
/// # Errors
/// [`DoorError`] for an option the app does not have, a missing or unreadable value, or a door that
/// needs a value and has none.
pub fn parse(app: DoorApp, args: &[OsString]) -> Result<Door, DoorError> {
    let mut pairs: Vec<(String, Vec<OsString>)> = Vec::new();
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let name = flag
            .to_str()
            .ok_or_else(|| DoorError::UnknownFlag(flag.to_string_lossy().into_owned()))?
            .to_owned();
        let arity = match (app, name.as_str()) {
            (DoorApp::Editor, "--open-at") => 2,
            (DoorApp::Editor, "--open")
            | (DoorApp::Terminal, "--place" | "--folder" | "--expect")
            | (DoorApp::Files, "--show" | "--folder")
            | (DoorApp::Monitor, "--grove" | "--app")
            | (DoorApp::Settings, "--page")
            | (DoorApp::Groves, "--grove" | "--new-grove" | "--name") => 1,
            _ => return Err(DoorError::UnknownFlag(name)),
        };
        let mut values = Vec::new();
        for _ in 0..arity {
            values.push(
                it.next()
                    .ok_or_else(|| DoorError::MissingValue(name.clone()))?
                    .clone(),
            );
        }
        pairs.push((name, values));
    }
    build(app, &pairs)
}

fn text(v: &OsString, what: &str) -> Result<String, DoorError> {
    v.to_str()
        .map(str::to_owned)
        .ok_or_else(|| DoorError::BadValue(what.to_owned()))
}

fn grove(v: &OsString) -> Result<GroveName, DoorError> {
    GroveName::parse(&text(v, "a grove name")?)
        .map_err(|e| DoorError::BadValue(format!("a grove name: {e}")))
}

fn first<'a>(pairs: &'a [(String, Vec<OsString>)], flag: &str) -> Option<&'a OsString> {
    pairs
        .iter()
        .find(|(n, _)| n == flag)
        .and_then(|(_, v)| v.first())
}

fn build(app: DoorApp, pairs: &[(String, Vec<OsString>)]) -> Result<Door, DoorError> {
    let need =
        |flag: &str| first(pairs, flag).ok_or_else(|| DoorError::Incomplete(flag.to_owned()));
    Ok(match app {
        DoorApp::Editor => {
            let mut files = Vec::new();
            for (name, v) in pairs {
                match (name.as_str(), v.as_slice()) {
                    ("--open", [p]) => files.push(FileAt {
                        path: PathBuf::from(p),
                        at: None,
                    }),
                    ("--open-at", [at, p]) => files.push(FileAt {
                        path: PathBuf::from(p),
                        at: Some(read_position(&text(at, "a position")?)?),
                    }),
                    _ => return Err(DoorError::UnknownFlag(name.clone())),
                }
            }
            Door::Editor(files)
        }
        DoorApp::Terminal => {
            for flag in ["--place", "--folder", "--expect"] {
                if pairs.iter().filter(|(n, _)| n == flag).count() > 1 {
                    return Err(DoorError::UnknownFlag(flag.to_owned()));
                }
            }
            let place = text(need("--place")?, "a place")?;
            let place = match place.strip_prefix("grove=") {
                Some(g) => Place::Grove(
                    GroveName::parse(g)
                        .map_err(|e| DoorError::BadValue(format!("a grove name: {e}")))?,
                ),
                None if place == "host" => Place::Host,
                None => return Err(DoorError::BadValue("a place".into())),
            };
            let folder = first(pairs, "--folder").map(PathBuf::from);
            match (place, first(pairs, "--expect")) {
                (Place::Grove(grove), Some(raw_pin)) => {
                    let expect = Pin::parse(&text(raw_pin, "an identity pin")?)
                        .ok_or_else(|| DoorError::BadValue("an identity pin".into()))?;
                    Door::TerminalPinned {
                        grove,
                        expect,
                        folder,
                    }
                }
                (Place::Host, Some(_)) => {
                    return Err(DoorError::BadValue(
                        "--expect requires a grove place".into(),
                    ));
                }
                (place, None) => Door::Terminal { place, folder },
            }
        }
        DoorApp::Files => match first(pairs, "--folder") {
            Some(f) if pairs.len() == 1 => Door::Files(FilesDoor::Open(PathBuf::from(f))),
            Some(_) => return Err(DoorError::UnknownFlag("--folder".into())),
            None => Door::Files(FilesDoor::Show(
                pairs
                    .iter()
                    .filter_map(|(_, v)| v.first().map(PathBuf::from))
                    .collect(),
            )),
        },
        DoorApp::Monitor => match (first(pairs, "--grove"), first(pairs, "--app")) {
            (Some(g), None) => Door::Monitor(MonitorDoor::Grove(grove(g)?)),
            (None, Some(a)) => Door::Monitor(MonitorDoor::App(
                AppId::parse(&text(a, "an app id")?)
                    .ok_or_else(|| DoorError::BadValue("an app id".into()))?,
            )),
            _ => return Err(DoorError::Incomplete("--grove or --app".into())),
        },
        DoorApp::Settings => Door::Settings(
            SettingsPage::parse(&text(need("--page")?, "a page")?)
                .ok_or_else(|| DoorError::BadValue("a page".into()))?,
        ),
        DoorApp::Groves => {
            for flag in ["--grove", "--new-grove", "--name"] {
                if pairs.iter().filter(|(n, _)| n == flag).count() > 1 {
                    return Err(DoorError::UnknownFlag(flag.to_owned()));
                }
            }
            match (
                first(pairs, "--grove"),
                first(pairs, "--new-grove"),
                first(pairs, "--name"),
            ) {
                (Some(g), None, None) => Door::Groves(grove(g)?),
                (None, Some(distro_raw), name_raw) => {
                    let distro_text = text(distro_raw, "a starter distribution")?;
                    let distro = StarterDistro::parse(&distro_text)
                        .ok_or_else(|| DoorError::BadValue("a starter distribution".into()))?;
                    let suggested_name = name_raw.map(grove).transpose()?;
                    Door::GrovesNew(NewGroveDraft {
                        distro,
                        suggested_name,
                    })
                }
                (Some(_), _, _) => return Err(DoorError::UnknownFlag("--grove".into())),
                (None, None, Some(_)) => return Err(DoorError::Incomplete("--new-grove".into())),
                (None, None, None) => {
                    return Err(DoorError::Incomplete("--grove or --new-grove".into()));
                }
            }
        }
    })
}

fn read_position(s: &str) -> Result<Position, DoorError> {
    let bad = || DoorError::BadValue("a position".into());
    let (line, column) = match s.split_once(':') {
        Some((l, c)) => (
            l,
            Some(
                c.parse::<u32>()
                    .map_err(|e| DoorError::BadValue(format!("a position: {e}")))?,
            ),
        ),
        None => (s, None),
    };
    Position::new(
        line.parse::<u32>()
            .map_err(|e| DoorError::BadValue(format!("a position: {e}")))?,
        column,
    )
    .ok_or_else(bad)
}
