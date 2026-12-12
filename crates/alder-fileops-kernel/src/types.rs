//! The plain data `plan` works over. The caller (the job machine, over the filesystem port)
//! interns entries as integers and answers the questions the kernel must not ask the disk.

use alloc::vec::Vec;

/// A source entry, as the caller numbered it. Unique within one plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct EntryId(pub u32);

/// A file or folder name: bytes, never empty, with no `/` and no NUL (checked by [`crate::plan`]).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Name(pub Vec<u8>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    File,
    Folder,
}

/// What is at the destination, at the place this source entry would be written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// Nothing is there.
    Absent,
    /// The destination is this very entry: a copy into the folder it already lives in.
    Itself,
    /// Something is there. `identical` is the adapter's byte comparison of two files; it is
    /// meaningless (and ignored) for folders and for a kind mismatch.
    Exists { kind: Kind, identical: bool },
}

/// One entry of the source set: a selected file or folder, and everything inside a folder.
/// Entries come parents first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub id: EntryId,
    /// The folder it is in, among the sources; `None` for a selected (top-level) entry.
    pub parent: Option<EntryId>,
    pub name: Name,
    pub kind: Kind,
    pub size: u64,
    pub target: Target,
    /// For a folder whose target is an existing folder: the names already inside that
    /// destination folder. Empty otherwise.
    pub taken: Vec<Name>,
}

/// Where the selection is going.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Destination {
    /// The names already in the destination folder.
    pub taken: Vec<Name>,
    /// `Some(entry)` if the destination folder is that source folder or lies inside it.
    pub inside_source: Option<EntryId>,
}

/// Permission to delete permanently. Only the dialog that says "This cannot be undone"
/// constructs one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeletePermit(());

impl DeletePermit {
    /// The user confirmed a permanent delete.
    pub const fn confirmed() -> Self {
        Self(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Copy,
    /// Move to the Trash. `available` says whether the volume has a Trash; if not, `plan`
    /// refuses and the interface asks whether to delete permanently (F7).
    Trash {
        available: bool,
    },
    /// Delete permanently. Needs the permit (F7).
    Delete(DeletePermit),
    /// A move. `same_device` says whether source and destination are on one filesystem, so a
    /// rename does it; otherwise it is a copy and the source is removed after the copy is synced.
    Move {
        same_device: bool,
    },
}

/// Permission to replace an existing file. Only the dialog's "Replace" handler constructs one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplacePermit {
    /// For this one entry.
    Entry(EntryId),
    /// "Do the same for the rest": for every conflict that has no answer of its own.
    Rest,
}

/// An answer to one conflict (mockup `15d`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Skip,
    Replace(ReplacePermit),
    KeepBoth,
}

/// "Do the same for the rest": the answer for every conflict without one of its own. A rest
/// `Replace` applies only where replacing is possible (two differing files); other conflicts
/// are asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rest {
    Skip,
    KeepBoth,
    Replace(ReplacePermit),
}

/// The answers given so far.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Policy {
    pub answers: Vec<(EntryId, Answer)>,
    pub rest: Option<Rest>,
}

/// How an entry's bytes get to the destination.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transfer {
    Copy,
    /// Same-device move: the filesystem renames it.
    Rename,
    /// Cross-device move: copy, and remove the source only after the copy is `Synced` (F5, #322).
    CopyThenRemove,
}

/// Why an entry is not transferred.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkipReason {
    /// Byte-identical at the destination (F3).
    Identical,
    /// The user chose Skip.
    Chosen,
    /// A move onto the place it is already in.
    SameLocation,
    /// Inside a folder that is skipped.
    Under(EntryId),
}

/// What kind of conflict an entry is, for the dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conflict {
    /// Two files that differ.
    Differs,
    /// A file where a folder is, or a folder where a file is.
    KindMismatch,
}

/// What to do with one entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Write a new file called `name`.
    Create {
        name: Name,
        size: u64,
        how: Transfer,
    },
    /// Make a new folder called `name`.
    CreateFolder {
        name: Name,
        how: Transfer,
    },
    /// The folder exists at the destination: go inside it.
    Merge,
    /// Replace the existing file. Carries the permit that allows it (F2).
    Replace {
        size: u64,
        how: Transfer,
        permit: ReplacePermit,
    },
    Skip(SkipReason),
    /// Move to the Trash (the whole folder, for a folder).
    Trash,
    /// Delete this entry permanently. A folder is deleted after what is inside it.
    Unlink {
        permit: DeletePermit,
    },
    /// Inside a folder that is trashed whole: done when it is.
    Within(EntryId),
    /// A conflict with no answer yet. The rest of the plan goes on.
    Ask(Conflict),
    /// Inside a folder whose own conflict has no answer yet.
    Held(EntryId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub entry: EntryId,
    pub action: Action,
}

/// One step per source entry, in source order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub steps: Vec<Step>,
}

/// Why there is no plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// F6: the destination is inside this selected folder.
    IntoItself(EntryId),
    /// An entry id appears twice.
    DuplicateEntry(EntryId),
    /// A parent that is not an earlier folder.
    BadParent(EntryId),
    /// A name that is empty or contains `/` or NUL.
    BadName(EntryId),
    /// Two siblings with the same name.
    DuplicateName(EntryId),
    /// `Destination::inside_source` names no entry.
    UnknownEntry(EntryId),
    /// An answer that names no entry, or whose permit is for another entry.
    BadAnswer(EntryId),
    /// Replace chosen where nothing can be replaced (a kind mismatch, or no conflict).
    CannotReplace(EntryId),
    /// F7: there is no Trash here; the caller asks before deleting permanently.
    NoTrash,
    /// No fresh name could be found (a counter that overflowed).
    NoFreshName(EntryId),
}

/// The answers a conflict offers, so the dialog draws exactly these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offered {
    pub skip: bool,
    pub replace: bool,
    pub keep_both: bool,
    /// The one to mark as suggested: the one that destroys nothing.
    pub suggested: Suggested,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Suggested {
    KeepBoth,
}
