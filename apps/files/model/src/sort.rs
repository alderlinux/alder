use std::cmp::Reverse;

use crate::{Contents, EntryKey, EntryKind, Item};
use alder_fileops::{Mtime, Size};

/// Primary ordering; ties always resolve by name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortField {
    /// Case-insensitive by Unicode lowercase, then exact spelling.
    Name,
    /// Bytes, not the rounded size as printed.
    Size,
    /// Modification time, not the day as printed.
    Modified,
    /// Kind and, for files, the lowercase extension.
    Type,
}

/// The default is ascending Name, folders first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sort {
    /// Column to compare first.
    pub field: SortField,
    /// Reverse the order within each group.
    pub descending: bool,
    /// Put folders in their own group before other entries.
    pub folders_first: bool,
}

impl Default for Sort {
    fn default() -> Self {
        Self {
            field: SortField::Name,
            descending: false,
            folders_first: true,
        }
    }
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Primary {
    Name,
    Size(Size),
    Modified(Mtime),
    Folder,
    File(String),
    Link,
}

impl Sort {
    /// A listing has distinct names. The original spelling resolves lowercase
    /// ties, even for two names of the same file. No locale or arrival order.
    fn key(self, item: &Item) -> (Primary, String, EntryKey) {
        let entry = &item.entry;
        let name = entry.name.as_str().to_lowercase();
        let primary = match self.field {
            SortField::Name => Primary::Name,
            SortField::Size => Primary::Size(match (entry.kind, item.contents) {
                (EntryKind::Folder, Some(Contents::Aggregate(total))) => total,
                _ => entry.size,
            }),
            SortField::Modified => Primary::Modified(entry.mtime),
            SortField::Type => match entry.kind {
                EntryKind::Folder => Primary::Folder,
                EntryKind::Link => Primary::Link,
                // `Tree` supplies no MIME type. Group files by suffix; a
                // leading dot alone doesn't give a file an extension.
                EntryKind::File => Primary::File(match name.rsplit_once('.') {
                    Some((base, suffix)) if !base.is_empty() => suffix.to_owned(),
                    _ => String::new(),
                }),
            },
        };
        (primary, name, item.key())
    }

    /// Order a listing, computing each lowercase key only once.
    pub fn apply(self, items: &mut [Item]) {
        let group = |i: &Item| self.folders_first && i.entry.kind != EntryKind::Folder;
        if self.descending {
            items.sort_by_cached_key(|i| (group(i), Reverse(self.key(i))));
        } else {
            items.sort_by_cached_key(|i| (group(i), self.key(i)));
        }
    }
}
