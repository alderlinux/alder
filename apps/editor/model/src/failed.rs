//! A save that failed (`17p`): why, how much of the text is not in the file, the banner that
//! says so and the name of the copy it offers. All of it is plain data.

use alder_fileops::{FsError, Path};
use alder_view::{Action, ActionId, Banner, Emphasis, IconName, Label, Text, Tone};
use std::collections::BTreeMap;

/// The banner's "Save as…".
pub const SAVE_AS: &str = "save-as";
/// The banner's "Save a copy in Documents".
pub const SAVE_COPY: &str = "save-copy";

/// Why the text is not in its file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// The removable drive of this name is not there.
    DriveRemoved(String),
    FolderGone,
    NotConnected,
    NoPermission,
    DiskFull,
    Other,
}

/// The name of the removable drive `path` is on, from where removable drives are mounted:
/// `/run/media/<user>/<name>/…` or `/media/<user>/<name>/…`.
pub fn drive_name(path: &Path) -> Option<String> {
    let text = path.to_string();
    let rest = text
        .strip_prefix("/run/media/")
        .or_else(|| text.strip_prefix("/media/"))?;
    let mut parts = rest.split('/');
    let _user = parts.next()?;
    let name = parts.next()?;
    // The last part is the file itself, not a drive.
    parts.next()?;
    Some(name.to_owned())
}

impl Why {
    /// What a failed write of `path` means. `NotFound` is a write that found no folder to
    /// write in: a deleted file in a folder that is there is a conflict, not a failed save.
    pub fn of(error: &FsError, path: &Path) -> Self {
        match error {
            FsError::NotFound(_) | FsError::NotAFolder(_) => {
                drive_name(path).map_or(Self::FolderGone, Self::DriveRemoved)
            }
            FsError::Disconnected(_) => Self::NotConnected,
            FsError::PermissionDenied(_) => Self::NoPermission,
            FsError::NoSpace(_) => Self::DiskFull,
            FsError::Exists(_)
            | FsError::NotAFile(_)
            | FsError::NotEmpty(_)
            | FsError::IsRoot
            | FsError::IntoItself(_)
            | FsError::NoTrash(_)
            | FsError::NotInTrash(_)
            | FsError::NoSuchVolume(_)
            | FsError::Busy(_)
            | FsError::NoSuchDevice(_)
            | FsError::DeviceBusy(_)
            | FsError::NeedsPassword(_)
            | FsError::WrongPassword(_)
            | FsError::DeviceLocked(_)
            | FsError::NotSupportedHere(_)
            | FsError::NoSuchConnection(_)
            | FsError::Interrupted
            | FsError::Io => Self::Other,
        }
    }

    fn sentence(&self) -> String {
        match self {
            Self::DriveRemoved(name) => format!("The drive \u{201c}{name}\u{201d} was removed."),
            Self::FolderGone => "Its folder is not there any more.".to_owned(),
            Self::NotConnected => "The place it is in is not connected.".to_owned(),
            Self::NoPermission => "You are not allowed to write to it.".to_owned(),
            Self::DiskFull => "There is no room left where it is.".to_owned(),
            Self::Other => "The file could not be written.".to_owned(),
        }
    }

    /// The end of "Editor tries again …".
    fn again(&self) -> &'static str {
        match self {
            Self::DriveRemoved(_) => "when the drive is back",
            Self::FolderGone => "when the folder is back",
            Self::NotConnected => "when it is connected again",
            Self::NoPermission => "until it can write there",
            Self::DiskFull => "when there is room",
            Self::Other => "until it works",
        }
    }
}

/// How many lines of `now` are not in `saved`, each line of `saved` counted once. A line that
/// only moved is not counted, nor is a removed one.
pub fn unsaved_lines(saved: &str, now: &str) -> usize {
    let mut have: BTreeMap<&str, usize> = BTreeMap::new();
    for line in saved.lines() {
        let n = have.entry(line).or_default();
        *n = n.saturating_add(1);
    }
    now.lines()
        .filter(|line| match have.get_mut(line) {
            Some(n) if *n > 0 => {
                *n = n.saturating_sub(1);
                false
            }
            _ => true,
        })
        .count()
}

/// The banner of a save that failed. `kept` is whether the text is in a draft on disk: the
/// banner never says it is safe when it is not. `retries` is whether Editor tries again alone.
pub fn banner(name: &str, why: &Why, lines: usize, kept: bool, retries: bool) -> Option<Banner> {
    let safe = match (kept, lines) {
        (true, 0) => "Your unsaved changes are kept safe in Editor and nothing is lost".to_owned(),
        (true, 1) => "Your 1 unsaved line is kept safe in Editor and nothing is lost".to_owned(),
        (true, n) => format!("Your {n} unsaved lines are kept safe in Editor and nothing is lost"),
        (false, _) => {
            "Editor could not keep a draft either, so save the text somewhere else before closing"
                .to_owned()
        }
    };
    let again = if retries {
        format!("; Editor tries again {}", why.again())
    } else {
        String::new()
    };
    let action = |id: &str, text: &str| {
        Some(Action::new(
            ActionId::new(id).ok()?,
            Text::new(text),
            Label::new(text).ok()?,
        ))
    };
    let glyph = match why {
        Why::DriveRemoved(_) => "usb",
        Why::FolderGone | Why::NotConnected | Why::NoPermission | Why::DiskFull | Why::Other => {
            "triangle-alert"
        }
    };
    Some(Banner {
        tone: Tone::Danger,
        icon: IconName::new(glyph).ok(),
        title: Text::new(format!("Couldn\u{2019}t save {name}")),
        detail: Some(Text::new(format!("{} {safe}{again}.", why.sentence()))),
        actions: vec![
            action(SAVE_AS, "Save as\u{2026}")?,
            action(SAVE_COPY, "Save a copy in Documents")?.with_emphasis(Emphasis::Primary),
        ],
    })
}

/// The `nth` name to try for a copy of `name`: the name itself, then `name 2.ext`.
pub fn copy_name(name: &str, nth: u32) -> String {
    if nth <= 1 {
        return name.to_owned();
    }
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => format!("{stem} {nth}.{ext}"),
        _ => format!("{name} {nth}"),
    }
}

#[cfg(test)]
mod tests;
