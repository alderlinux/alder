//! Screenshots (#1356): what a key press captures, whether it may, where the picture is written and
//! what the toast says. Core: no I/O, no clock, no D-Bus. `alder-screenshot` carries out what
//! [`step`] asks and reports back what happened.
//!
//! The rule that matters is that **nothing is captured from a locked screen**. A picture is asked
//! for only after the lock state was answered `Unlocked`, and it is delivered (clipboard, file,
//! toast) only after a second answer of `Unlocked`, with no lock reported in between. A state that
//! cannot be read is treated as locked.

use std::path::{Path, PathBuf};

use alder_command::{Chord, Command, CommandError, CommandId, CommandTable, Context};
use alder_config::areas::keys::DESK;

/// The application id the shortcuts and the toast belong to.
pub const APP_ID: &str = "dev.alderlinux.Screenshot";

/// What is captured.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    /// Every screen of the desk.
    Screen,
    /// The window that has focus.
    Window,
}

impl Target {
    /// The command id in `keys.toml` that asks for this.
    pub fn command(self) -> &'static str {
        match self {
            Target::Screen => "shell.screenshot",
            Target::Window => "shell.screenshot-window",
        }
    }

    /// The target of a command id.
    pub fn of_command(id: &str) -> Option<Target> {
        [Target::Screen, Target::Window]
            .into_iter()
            .find(|t| t.command() == id)
    }
}

/// The desk's screenshot commands with their default chords, as `keys.toml` overrides them.
///
/// # Errors
///
/// Only if the list in `alder-config` is not a valid table, which a test rules out.
pub fn commands() -> Result<CommandTable, CommandError> {
    let context = Context::new("desk")?;
    let list = DESK
        .iter()
        .map(|k| {
            Ok(
                Command::new(CommandId::new(k.id)?, k.title, context.clone())?
                    .with_chord(Chord::parse(k.chord)?),
            )
        })
        .collect::<Result<Vec<_>, CommandError>>()?;
    CommandTable::new(APP_ID, list)
}

const QT_SHIFT: i32 = 0x0200_0000;
const QT_CTRL: i32 = 0x0400_0000;
const QT_ALT: i32 = 0x0800_0000;
const QT_META: i32 = 0x1000_0000;
const QT_PRINT: i32 = 0x0100_0009;
const QT_SYSREQ: i32 = 0x0100_000a;

/// The Qt key codes KWin's global shortcuts take for `chord`; empty for a key it has no code
/// here. `Print` with `Alt` is two codes: the keyboard reports `SysRq` for that pair.
pub fn qt_keys(chord: &Chord) -> Vec<i32> {
    let parts = chord.parts();
    let Some((key, modifiers)) = parts.split_last() else {
        return Vec::new();
    };
    let mut mods = 0;
    for m in modifiers {
        mods |= match *m {
            "Ctrl" => QT_CTRL,
            "Alt" => QT_ALT,
            "Shift" => QT_SHIFT,
            "Super" => QT_META,
            _ => 0,
        };
    }
    let Some(code) = qt_code(key) else {
        return Vec::new();
    };
    let mut out = vec![mods | code];
    if code == QT_PRINT && mods & QT_ALT != 0 {
        out.push(mods | QT_SYSREQ);
    }
    out
}

fn qt_code(key: &str) -> Option<i32> {
    let mut chars = key.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        // Qt's codes for letters and digits are their ASCII codes.
        return i32::try_from(u32::from(c))
            .ok()
            .filter(|_| c.is_ascii_alphanumeric());
    }
    if let Some(n) = key.strip_prefix('F').and_then(|n| n.parse::<i32>().ok()) {
        return (1..=24)
            .contains(&n)
            .then(|| 0x0100_002f_i32.saturating_add(n));
    }
    Some(match key {
        "Esc" => 0x0100_0000,
        "Tab" => 0x0100_0001,
        "Backspace" => 0x0100_0003,
        "Enter" => 0x0100_0004,
        "Insert" => 0x0100_0006,
        "Delete" => 0x0100_0007,
        "Print" => QT_PRINT,
        "Home" => 0x0100_0010,
        "End" => 0x0100_0011,
        "Left" => 0x0100_0012,
        "Up" => 0x0100_0013,
        "Right" => 0x0100_0014,
        "Down" => 0x0100_0015,
        "PageUp" => 0x0100_0016,
        "PageDown" => 0x0100_0017,
        "Space" => 0x20,
        _ => return None,
    })
}

/// Whether the screen is locked, as far as it can be told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lock {
    Unlocked,
    Locked,
    /// The locker did not answer.
    Unknown,
}

/// Why the compositor gave no picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureError {
    /// There is no window to take a picture of.
    NoWindow,
    /// Anything else: refused, timed out or unreadable.
    Failed,
}

/// Where a screenshot run is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum State {
    #[default]
    Idle,
    /// Waiting for the lock state before capturing.
    Asking(Target),
    /// The compositor is taking the picture.
    Capturing,
    /// The picture is held; waiting for the lock state again.
    Checking,
}

/// What happened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// A shortcut was pressed.
    Pressed(Target),
    /// The answer to [`Effect::QueryLock`].
    Lock(Lock),
    /// The locker said the screen is being locked, asked or not.
    Locked,
    /// The answer to [`Effect::Capture`].
    Captured(Result<(), CaptureError>),
}

/// What to do next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    QueryLock,
    Capture(Target),
    /// Put the held picture on the clipboard, write it and say where.
    Deliver,
    /// Forget any held picture: nothing is written and nothing is said.
    Discard,
    /// No picture was taken; say why.
    Failed(CaptureError),
}

/// The next state and what to do. A press while a run is in progress is ignored, and an answer
/// that was not asked for changes nothing.
pub fn step(state: State, event: Event) -> (State, Option<Effect>) {
    match (state, event) {
        (State::Idle, Event::Pressed(t)) => (State::Asking(t), Some(Effect::QueryLock)),
        (State::Asking(t), Event::Lock(Lock::Unlocked)) => {
            (State::Capturing, Some(Effect::Capture(t)))
        }
        (State::Asking(_), Event::Lock(Lock::Unknown)) => {
            (State::Idle, Some(Effect::Failed(CaptureError::Failed)))
        }
        (State::Capturing, Event::Captured(Ok(()))) => (State::Checking, Some(Effect::QueryLock)),
        (State::Capturing, Event::Captured(Err(why))) => (State::Idle, Some(Effect::Failed(why))),
        (State::Checking, Event::Lock(Lock::Unlocked)) => (State::Idle, Some(Effect::Deliver)),
        (State::Asking(_), Event::Lock(Lock::Locked) | Event::Locked) => (State::Idle, None),
        (State::Capturing, Event::Lock(Lock::Locked) | Event::Locked)
        | (State::Checking, Event::Lock(Lock::Locked | Lock::Unknown) | Event::Locked) => {
            (State::Idle, Some(Effect::Discard))
        }
        (s, _) => (s, None),
    }
}

/// The local date and time a picture was taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

/// The file name of the `nth` picture of one second, from 1: `Screenshot 2026-12-22 14-03-05.png`,
/// then `... 14-03-05 2.png`. No colon, so the name is valid on any drive.
pub fn file_name(at: Stamp, nth: u32) -> String {
    let Stamp {
        year,
        month,
        day,
        hour,
        minute,
        second,
    } = at;
    let again = if nth > 1 {
        format!(" {nth}")
    } else {
        String::new()
    };
    format!("Screenshot {year:04}-{month:02}-{day:02} {hour:02}-{minute:02}-{second:02}{again}.png")
}

/// `<pictures>/Screenshots`. `pictures` is the desk's Pictures folder; when there is none, it is
/// relative, or it is the Home folder itself (how a folder is switched off), `~/Pictures` stands
/// in.
pub fn folder(pictures: Option<&Path>, home: &Path) -> PathBuf {
    match pictures {
        Some(p) if p.is_absolute() && p != home => p.join("Screenshots"),
        _ => home.join("Pictures").join("Screenshots"),
    }
}

/// Why a file was not written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteError {
    /// A file of that name is already there; nothing was changed.
    Exists,
    /// The disk or the quota is full.
    Full,
    /// The folder cannot be written to.
    Denied,
    Other,
}

/// The filesystem, as far as a screenshot needs it.
pub trait Folder {
    /// Make the folder and every missing one above it.
    fn create(&mut self, folder: &Path) -> Result<(), WriteError>;
    /// Write a new file, whole or not at all, and never over an existing one.
    fn write_new(&mut self, path: &Path, bytes: &[u8]) -> Result<(), WriteError>;
}

/// How many names of one second are tried.
pub const MAX_PER_SECOND: u32 = 100;

/// Write `bytes` into `folder` under the first free name for `at`.
///
/// # Errors
///
/// The folder's, or [`WriteError::Exists`] when every name of that second is taken.
pub fn save(
    disk: &mut impl Folder,
    folder: &Path,
    at: Stamp,
    bytes: &[u8],
) -> Result<PathBuf, WriteError> {
    disk.create(folder)?;
    for nth in 1..=MAX_PER_SECOND {
        let path = folder.join(file_name(at, nth));
        match disk.write_new(&path, bytes) {
            Ok(()) => return Ok(path),
            Err(WriteError::Exists) => {}
            Err(e) => return Err(e),
        }
    }
    Err(WriteError::Exists)
}

/// How a run that took (or tried to take) a picture ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Saved { path: PathBuf, copied: bool },
    NotSaved { why: WriteError, copied: bool },
    NotTaken(CaptureError),
}

/// The toast for an outcome. `files` is the file the two buttons act on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Toast {
    pub title: &'static str,
    pub body: String,
    pub file: Option<PathBuf>,
}

/// One toast for every outcome.
pub fn toast(outcome: &Outcome) -> Toast {
    match outcome {
        Outcome::Saved { path, copied } => {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let copied = if *copied { " It is also copied." } else { "" };
            Toast {
                title: "Screenshot saved",
                body: format!("{name}.{copied}"),
                file: Some(path.clone()),
            }
        }
        Outcome::NotSaved { why, copied } => {
            let why = match why {
                WriteError::Full => "The disk is full.",
                WriteError::Denied => "The folder cannot be written to.",
                WriteError::Exists | WriteError::Other => "The file could not be written.",
            };
            let copied = if *copied {
                " The picture is copied, so you can paste it."
            } else {
                ""
            };
            Toast {
                title: "Screenshot not saved",
                body: format!("{why}{copied}"),
                file: None,
            }
        }
        Outcome::NotTaken(why) => Toast {
            title: "No screenshot taken",
            body: match why {
                CaptureError::NoWindow => "No window has the focus.".to_owned(),
                CaptureError::Failed => "The screen could not be captured.".to_owned(),
            },
            file: None,
        },
    }
}

#[cfg(test)]
mod tests;
