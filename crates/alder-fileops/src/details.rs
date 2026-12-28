//! An entry's details and permissions, in words (#781): what the Properties dialog shows, what a
//! folder can take, and the pure rules that turn a file mode into three words and back.
//!
//! # The words
//!
//! [`Permissions`] says who may do what in three [`Access`] values (the owner, the group and
//! everyone else) and whether a file runs as a program. **Octal never leaves the adapter**: the
//! adapter reads a mode, calls [`Permissions::from_mode`], and writes with
//! [`Permissions::apply_to`]. Both are here, pure, so `MemFs` and the real adapter agree and F15
//! is proved once.
//!
//! - A class's read and write bits are `ReadWrite`, `ReadOnly` or `None`. Write without read, or a
//!   set-id or sticky bit on the class, is [`Access::Other`], which keeps the class's four bits
//!   as they were and cannot be made by a caller.
//! - `runs_as_program` is the owner's execute bit of a file (a folder never "runs").
//! - [`Permissions::apply_to`] changes only what differs from the mode it is given: a class whose
//!   word is unchanged keeps all its bits (execute bits included); a class whose word changed
//!   gets exactly the new read and write bits; `runs_as_program` changing sets the execute bit of
//!   every class that can read, or clears them all. The file's type bits are never touched, and
//!   the owner and group are never changed.
//!
//! # Folder sizes
//!
//! [`Properties::details`] never walks a folder. [`Properties::measure`] does: it takes a [`Cancel`] and
//! reports [`Measured`] as it goes, so the dialog can say "counting".

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use alder_apps::MimeType;

use crate::{FsError, Mtime, Path, Size};

/// One class's read and write access, in a word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    ReadWrite,
    ReadOnly,
    None,
    /// Something the three words cannot say; it round-trips unchanged.
    Other(RawAccess),
}

/// The four bits of a class (set-id or sticky, read, write, execute) that no word covers.
/// Opaque: only [`Permissions::from_mode`] makes one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RawAccess(u8);

impl RawAccess {
    fn of(bits: u32) -> RawAccess {
        RawAccess(u8::try_from(bits & 0o17).unwrap_or(0))
    }
}

/// Who may do what to an entry, in words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Permissions {
    pub owner: Access,
    pub group: Access,
    pub others: Access,
    /// Whether a file may be run as a program (its owner's execute bit). Always `false` for a
    /// folder.
    pub runs_as_program: bool,
}

const READ: u32 = 0o4;
const WRITE: u32 = 0o2;
const EXEC: u32 = 0o1;
/// Each class's shift (owner, group, others) and its special bit (set-user-id, set-group-id,
/// sticky).
const CLASSES: [(u32, u32); 3] = [(6, 0o4000), (3, 0o2000), (0, 0o1000)];

/// The nine permission bits and the three special ones.
pub const MODE_MASK: u32 = 0o7777;

fn class_bits(mode: u32, (shift, special): (u32, u32)) -> u32 {
    ((mode >> shift) & 0o7) | (u32::from(mode & special != 0) << 3)
}

fn word_of(bits: u32) -> Access {
    if bits & 0o10 != 0 {
        return Access::Other(RawAccess::of(bits));
    }
    match (bits & READ != 0, bits & WRITE != 0) {
        (true, true) => Access::ReadWrite,
        (true, false) => Access::ReadOnly,
        (false, false) => Access::None,
        (false, true) => Access::Other(RawAccess::of(bits)),
    }
}

fn rw_of(word: Access) -> u32 {
    match word {
        Access::ReadWrite => READ | WRITE,
        Access::ReadOnly => READ,
        Access::None => 0,
        Access::Other(RawAccess(bits)) => u32::from(bits) & (READ | WRITE),
    }
}

impl Permissions {
    /// The words for a mode. `is_folder` says whether the entry is a folder.
    pub fn from_mode(mode: u32, is_folder: bool) -> Permissions {
        let [owner, group, others] = CLASSES.map(|c| word_of(class_bits(mode, c)));
        Permissions {
            owner,
            group,
            others,
            runs_as_program: !is_folder && mode & (EXEC << 6) != 0,
        }
    }

    fn classes(&self) -> [Access; 3] {
        [self.owner, self.group, self.others]
    }

    /// The mode after making `current` say `self`: only what differs changes (see the module
    /// documentation). Bits above [`MODE_MASK`] (the file type) are kept.
    pub fn apply_to(&self, current: u32, is_folder: bool) -> u32 {
        let was = Permissions::from_mode(current, is_folder);
        let mut mode = current;
        let pairs = self.classes().into_iter().zip(was.classes());
        for ((shift, special), (want, had)) in CLASSES.into_iter().zip(pairs) {
            if want == had {
                continue;
            }
            mode = match want {
                Access::Other(RawAccess(bits)) => {
                    let bits = u32::from(bits);
                    let kept = mode & !(0o7 << shift) & !special;
                    let set_special = if bits & 0o10 != 0 { special } else { 0 };
                    kept | ((bits & 0o7) << shift) | set_special
                }
                Access::ReadWrite | Access::ReadOnly | Access::None => {
                    (mode & !((READ | WRITE) << shift)) | (rw_of(want) << shift)
                }
            };
        }
        if !is_folder && self.runs_as_program != was.runs_as_program {
            for (shift, _) in CLASSES {
                mode &= !(EXEC << shift);
            }
            if self.runs_as_program {
                for (shift, _) in CLASSES {
                    if mode & (READ << shift) != 0 {
                        mode |= EXEC << shift;
                    }
                }
            }
        }
        mode
    }
}

/// Everything the Properties dialog shows about one entry. Times are optional: not every
/// filesystem has them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Details {
    pub mime: MimeType,
    /// The entry's own size in bytes; a folder's is measured by [`Properties::measure`], never here.
    pub size: Size,
    /// For a folder, how many items are directly inside it; `None` for anything else.
    pub items: Option<u64>,
    pub modified: Option<Mtime>,
    pub created: Option<Mtime>,
    pub opened: Option<Mtime>,
    /// The owner and the group, by name.
    pub owner: String,
    pub group: String,
    /// Whether the owner is the person asking.
    pub owned_by_me: bool,
    pub permissions: Permissions,
}

/// Progress of a folder measurement: what has been counted so far.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Measured {
    pub items: u64,
    pub bytes: Size,
}

/// Asks a running call to stop. Cloning shares the request; any clone can cancel.
#[derive(Clone, Debug, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn new() -> Cancel {
        Cancel::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// The facts about an entry that [`Tree`](crate::Tree) does not give. A port of its own so every
/// `Tree` adapter stays implementable.
pub trait Properties {
    /// The details of the entry at `path`. [`FsError::NotFound`] if absent;
    /// [`FsError::IsRoot`] for `/`. Never walks a folder.
    fn details(&self, path: &Path) -> Result<Details, FsError>;

    /// Changes `path`'s permissions to say `permissions`, touching only what differs
    /// ([`Permissions::apply_to`]). [`FsError::PermissionDenied`] when the person does not own
    /// the entry. Never changes the owner or the group and never recurses.
    fn set_permissions(&mut self, path: &Path, permissions: &Permissions) -> Result<(), FsError>;

    /// Whether the person can create a new item in `folder`: `false` for a place that is read
    /// only (a phone, an archive, a read-only mount) or whose permissions say no.
    /// [`FsError::NotFound`] / [`FsError::NotAFolder`] as for [`Tree::list`](crate::Tree::list).
    fn can_write(&self, folder: &Path) -> Result<bool, FsError>;

    /// Everything inside `folder`, counted: calls `progress` with the running total as it goes
    /// (at least once for each folder entered) and returns the final count. Stops with
    /// [`FsError::Interrupted`] once `cancel` is set. Links are counted, not followed.
    fn measure(
        &self,
        folder: &Path,
        cancel: &Cancel,
        progress: &mut dyn FnMut(Measured),
    ) -> Result<Measured, FsError>;
}

#[expect(unexpected_cfgs, reason = "Kani bounded verification harness")]
mod kani_proofs {
    #[cfg(kani)]
    use super::*;

    /// F15: exhaustive over all u32 modes (all 4,096 permission/special bit combinations and
    /// arbitrary file-type bits) for both files and folders: `from_mode` followed by `apply_to`
    /// is the exact identity function.
    #[cfg(kani)]
    #[kani::proof]
    fn f15_mode_round_trip() {
        let mode: u32 = kani::any();
        let is_folder: bool = kani::any();
        let perms = Permissions::from_mode(mode, is_folder);
        assert_eq!(perms.apply_to(mode, is_folder), mode);
    }

    /// F15: applying a single class access change never touches file-type bits above `MODE_MASK`
    /// or any other class's permission/special bits.
    #[cfg(kani)]
    #[kani::proof]
    fn f15_single_class_change_is_isolated() {
        let mode: u32 = kani::any();
        let is_folder: bool = kani::any();
        let class_idx: u8 = kani::any();
        kani::assume(class_idx < 3);
        let word_idx: u8 = kani::any();
        kani::assume(word_idx < 3);
        let word = match word_idx {
            0 => Access::None,
            1 => Access::ReadOnly,
            _ => Access::ReadWrite,
        };
        let mut perms = Permissions::from_mode(mode, is_folder);
        match class_idx {
            0 => perms.owner = word,
            1 => perms.group = word,
            _ => perms.others = word,
        }
        let next = perms.apply_to(mode, is_folder);
        // File-type bits above MODE_MASK are never touched.
        assert_eq!(next & !MODE_MASK, mode & !MODE_MASK);
        // Only the targeted class's read/write bits may differ.
        let (shift, _) = CLASSES[usize::from(class_idx)];
        let allowed_diff = (READ | WRITE) << shift;
        assert_eq!((next ^ mode) & !allowed_diff, 0);
    }
}
