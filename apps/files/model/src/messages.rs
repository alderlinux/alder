//! Typed messages with their English rendering. Counts in the grid and in the
//! selection use the same grouping and plural forms.
use std::fmt;

use alder_domain::{
    Bytes,
    quantity::{SizeText, size},
};
use alder_fileops::{EntryKind, Name, Size, Volume};

use crate::{Item, State};

pub(crate) fn bytes(value: Size) -> SizeText {
    size(Bytes(value.bytes()))
}

struct Count(u64);

impl fmt::Display for Count {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let digits = self.0.to_string();
        for (i, digit) in digits.chars().enumerate() {
            if i != 0 && digits.len().saturating_sub(i).is_multiple_of(3) {
                f.write_str(",")?;
            }
            write!(f, "{digit}")?;
        }
        Ok(())
    }
}

/// The supplied folder detail; counts are never byte sizes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Contents {
    /// All direct children; zero is shown as Empty.
    Items(u64),
    /// Grove homes.
    Groves(u64),
    /// Repositories, when supplied by the caller.
    Repositories(u64),
    /// An explicitly supplied Projects annotation in a grove.
    Projects,
    /// A known total, supplied without walking the folder.
    Aggregate(Size),
}

/// Secondary line in the grid and Size column in the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Secondary {
    /// An annotated folder count or known byte total.
    Folder(Contents),
    /// A file size in the shared decimal format.
    Size(SizeText),
}

impl State {
    pub(crate) fn secondary(&self, item: &Item) -> Option<Secondary> {
        if item.entry.kind == EntryKind::Folder
            && item.entry.name.as_str() == "Groves"
            && let Some(home) = self.places.home.as_ref()
            && self.current() == Some(home)
            && let Some(groves) = &self.places.groves
            && let Ok(count) = u64::try_from(groves.len())
        {
            return Some(Secondary::Folder(Contents::Groves(count)));
        }
        Secondary::for_item(item)
    }
}

impl Secondary {
    pub(crate) fn for_item(item: &Item) -> Option<Self> {
        match item.entry.kind {
            EntryKind::Folder => item.contents.map(Self::Folder),
            EntryKind::File | EntryKind::Link => Some(Self::Size(bytes(item.entry.size))),
        }
    }
}

impl fmt::Display for Secondary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use Contents::{Groves, Items, Repositories};
        match *self {
            Self::Size(value) => value.fmt(f),
            Self::Folder(Contents::Projects) => f.write_str("Your ~/Projects"),
            Self::Folder(Contents::Aggregate(total)) => bytes(total).fmt(f),
            Self::Folder(Items(0)) => f.write_str("Empty"),
            Self::Folder(Items(1)) => f.write_str("1 item"),
            Self::Folder(Items(n)) => write!(f, "{} items", Count(n)),
            Self::Folder(Groves(1)) => f.write_str("1 grove"),
            Self::Folder(Groves(n)) => write!(f, "{} groves", Count(n)),
            Self::Folder(Repositories(1)) => f.write_str("1 repository"),
            Self::Folder(Repositories(n)) => write!(f, "{} repositories", Count(n)),
        }
    }
}

/// Left side of the status line. Don't invent free space for an unknown volume.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    /// Number of listed folders.
    pub folders: u64,
    /// Number of non-folder entries, including links.
    pub files: u64,
    /// Free and total space on the closest matching mount.
    pub space: Option<(SizeText, SizeText)>,
}

impl Status {
    pub(crate) fn new(items: &[Item], volume: Option<&Volume>) -> Self {
        let mut status = Self {
            folders: 0,
            files: 0,
            space: volume.map(|v| (bytes(v.free), bytes(v.total))),
        };
        for i in items {
            if i.entry.kind == EntryKind::Folder {
                status.folders = status.folders.saturating_add(1);
            } else {
                status.files = status.files.saturating_add(1);
            }
        }
        status
    }
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let folders = if self.folders == 1 {
            "folder"
        } else {
            "folders"
        };
        let files = if self.files == 1 { "file" } else { "files" };
        write!(
            f,
            "{} {folders}, {} {files}",
            Count(self.folders),
            Count(self.files)
        )?;
        if let Some((free, total)) = self.space {
            write!(f, " · {free} free of {total}")?;
        }
        Ok(())
    }
}

/// Right side. Sum file sizes only when all are known and the sum fits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Selection {
    /// One name and the same detail as on its tile.
    One(Name, Option<Secondary>),
    /// Selection count and optional total size.
    Many(u64, Option<SizeText>),
}

impl Selection {
    pub(crate) fn new(state: &State, items: &[&Item]) -> Option<Self> {
        match items {
            [] => None,
            [one] => Some(Self::One(one.entry.name.clone(), state.secondary(one))),
            many => {
                let total = many.iter().try_fold(Size::default(), |sum, item| {
                    if item.entry.kind == EntryKind::Folder {
                        None
                    } else {
                        sum.checked_add(item.entry.size)
                    }
                });
                Some(Self::Many(
                    u64::try_from(many.len()).ok()?,
                    total.map(bytes),
                ))
            }
        }
    }
}

impl fmt::Display for Selection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::One(name, detail) => {
                write!(f, "“{name}” selected")?;
                if let Some(value) = detail {
                    write!(f, ", {value}")?;
                }
            }
            Self::Many(n, total) => {
                write!(f, "{} selected", Count(*n))?;
                if let Some(value) = total {
                    write!(f, ", {value}")?;
                }
            }
        }
        Ok(())
    }
}
