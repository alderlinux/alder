//! The three ports. The GIO adapter (`alder-fileops-gio`, #326) and [`MemFs`](crate::MemFs)
//! implement them and must agree; the contract of each method is its documentation, and the
//! conformance suite in `tests/` is written against these words.
//!
//! General rules for every method:
//! - A path is absolute and normalised ([`Path`]); nothing is resolved through symbolic links.
//! - A failing call changes nothing, except [`FsError::Interrupted`] and [`FsError::Io`], after
//!   which the caller re-reads state.
//! - Effects are not retried and nothing is asked: a refusal is a typed [`FsError`].
//! - Listings and Trash items are in a stable order: by [`Name`](crate::Name), by [`TrashId`].

use alder_fileops_kernel::DeletePermit;

use crate::trash::ExpiryPermit;
use crate::{
    Comparison, Entry, FsError, Path, RenameMode, Size, Stamp, TrashId, TrashItem, Volume,
    VolumeId, WriteMode,
};

/// How many bytes [`Tree::copy`] holds in memory at once, whatever the size of the file: the
/// bound of #1163. Progress is reported after each chunk, so it is also the finest progress and
/// the longest a cancellation can wait.
pub const COPY_CHUNK: u64 = 1 << 20;

/// Folders and files.
pub trait Tree {
    /// The entries directly inside `dir`, ordered by name. [`FsError::NotFound`] if `dir` does
    /// not exist, [`FsError::NotAFolder`] if it is not a folder.
    fn list(&self, dir: &Path) -> Result<Vec<Entry>, FsError>;

    /// The entry at `path`. [`FsError::NotFound`] if absent; [`FsError::IsRoot`] for `/` (the
    /// root has no name: list it, or ask [`Volumes`]).
    fn stat(&self, path: &Path) -> Result<Entry, FsError>;

    /// All the bytes of the file at `path`. [`FsError::NotAFile`] for a folder or a link.
    fn read(&self, path: &Path) -> Result<Vec<u8>, FsError>;

    /// Creates a folder whose parent exists. [`FsError::Exists`] if anything is at `path`,
    /// [`FsError::NotFound`] if the parent is absent, [`FsError::NotAFolder`] if it is a file.
    fn create_folder(&mut self, path: &Path) -> Result<Entry, FsError>;

    /// Writes `data` as the whole content of the file at `path` and returns its new [`Stamp`]
    /// (with a hash when the adapter has the bytes in hand).
    ///
    /// With [`WriteMode::CreateNew`] anything at `path` is [`FsError::Exists`]. With
    /// [`WriteMode::Overwrite`] an existing file keeps its [`EntryId`](crate::EntryId) and gets a
    /// new modification time; a folder or link at `path` is [`FsError::NotAFile`]. The parent
    /// must exist ([`FsError::NotFound`], [`FsError::NotAFolder`]). A volume with less free
    /// space than the growth needs refuses with [`FsError::NoSpace`], leaving the file as it was.
    fn write(&mut self, path: &Path, data: &[u8], mode: WriteMode) -> Result<Stamp, FsError>;

    /// Creates a new file at `path` holding `data`, made like the existing file at `like`: the
    /// same permission bits (including set-id bits), the same group and extended attributes
    /// where the person may set them. This is what a save makes its temporary file with, so a
    /// replacement is never wider than the file it replaces.
    ///
    /// The file is created private (readable and writable by the person only) and given `like`'s
    /// mode before the first byte is written, so no moment exists at which it is more readable
    /// than `like`. What cannot be kept is not an error, except the mode: where the volume has no
    /// permission bits at all the file keeps what the volume gives, if that is no wider than
    /// `like`'s mode, and is [`FsError::PermissionDenied`] otherwise (nothing is left behind). The
    /// owner is always the person, and the file is a new entry (a new [`EntryId`](crate::EntryId));
    /// the modification time is the time of the write.
    ///
    /// # Errors
    ///
    /// [`FsError::Exists`] if anything is at `path`; [`FsError::NotFound`] if `like` is absent
    /// (named with `like`'s path); [`FsError::NotAFile`] if `like` is a folder or link;
    /// [`FsError::PermissionDenied`] as above; the parent and space errors of
    /// [`write`](Tree::write).
    fn create_like(&mut self, path: &Path, data: &[u8], like: &Path) -> Result<Stamp, FsError>;

    /// Copies the file or symbolic link at `from` to `to`, streaming: it never holds more than
    /// [`COPY_CHUNK`] bytes of the file at once, so a 20 GB file costs the same memory as a small
    /// one. A link is copied *as a link* (the same target text, never followed); a folder is
    /// [`FsError::NotAFile`] (the job machine copies folders entry by entry).
    ///
    /// The copy is staged: the bytes go to a hidden sibling of `to` named by [`StageId::name`](crate::StageId::name)
    /// (`.<name>.alder-copy-<writer identity>-<n>`),
    /// which is synced and then renamed to `to` ([`RenameMode::NoReplace`] when `replace` is
    /// `false`, [`RenameMode::ReplaceFile`] when it is `true`). So at any cut, cancellation or
    /// failure `to` is absent (or, when replacing, holds the old file) or holds the whole new
    /// file, never a part of it, and a replacing copy never destroys the old file without a
    /// replacement. A failure other than [`FsError::Interrupted`] removes the staged file; after
    /// `Interrupted` it may remain, as after a power cut; the real adapter sweeps such leftovers whose
    /// writer is provably dead (#1227).
    ///
    /// The new file keeps `from`'s permission bits, modification time and extended attributes
    /// where the destination holds them (a volume without them drops them silently, except the
    /// mode, see [`create_like`](Tree::create_like)); it is a new entry owned by the person.
    /// `progress` is called with the bytes copied so far after each chunk (and once for an empty
    /// file or a link); returning `false` cancels: the staged file is removed and the call fails
    /// with [`FsError::Interrupted`] having changed nothing visible. The returned [`Stamp`] is the
    /// new file's, without a hash.
    ///
    /// # Errors
    ///
    /// [`FsError::NotFound`] (`from`, or the parent of `to`), [`FsError::NotAFile`] (`from` or,
    /// when replacing, `to` is a folder), [`FsError::Exists`] (`to` is taken and `replace` is
    /// `false`, or `from == to`), [`FsError::IsRoot`], [`FsError::NoSpace`] (checked before
    /// anything is written, for the whole file) and the failures of the volume.
    fn copy(
        &mut self,
        from: &Path,
        to: &Path,
        replace: bool,
        progress: &mut dyn FnMut(Size) -> bool,
    ) -> Result<Stamp, FsError>;

    /// A durability barrier: after it returns, what was written to `path` survives a power cut,
    /// and so does its name in the folder that holds it (the file and the folder are both
    /// flushed; a folder `path` is flushed too). A copy is not done until this has returned (#849).
    /// The save protocol (#324) calls it between writing the temporary file and renaming it.
    /// [`FsError::NotFound`] if absent.
    fn sync(&mut self, path: &Path) -> Result<(), FsError>;

    /// Moves `from` to `to` (a new name, a new folder, or both) on one filesystem, atomically,
    /// keeping its [`EntryId`](crate::EntryId) and modification time; a folder takes everything
    /// inside it. Renaming a path to itself does nothing.
    ///
    /// Errors: [`FsError::NotFound`] (source, or the destination's parent), [`FsError::IsRoot`]
    /// (either end), [`FsError::IntoItself`] (a folder into itself or below), and for an
    /// occupied destination [`FsError::Exists`] with [`RenameMode::NoReplace`], or with
    /// [`RenameMode::ReplaceFile`] [`FsError::Exists`] if the source is a folder and
    /// [`FsError::NotAFile`] if the destination is.
    fn rename(&mut self, from: &Path, to: &Path, mode: RenameMode) -> Result<Stamp, FsError>;

    /// Permanently removes a file or link, or an *empty* folder ([`FsError::NotEmpty`]
    /// otherwise). This is a delete, not a Trash: the kernel's plan needs a permit for it (F7).
    fn remove(&mut self, path: &Path) -> Result<(), FsError>;

    /// Whether the files at `a` and `b` hold the same bytes. A folder or link at either path is
    /// [`FsError::NotAFile`].
    fn compare(&self, a: &Path, b: &Path) -> Result<Comparison, FsError>;
}

/// The Trash.
pub trait Trash {
    /// Moves the file or folder (with everything inside) to the Trash. [`FsError::NoTrash`] if
    /// the volume it is on has none: the caller must ask before deleting permanently.
    /// [`FsError::NotFound`] if absent, [`FsError::IsRoot`] for `/`.
    fn trash(&mut self, path: &Path) -> Result<TrashItem, FsError>;

    /// Puts an item back where it was, with its [`EntryId`](crate::EntryId)s and times.
    /// [`FsError::NotInTrash`] for an unknown id; [`FsError::Exists`] if the original path is
    /// taken, [`FsError::NotFound`] if its parent is gone (the item stays in the Trash).
    fn restore(&mut self, id: TrashId) -> Result<Path, FsError>;

    /// Everything in the Trash, ordered by [`TrashId`].
    fn items(&self) -> Result<Vec<TrashItem>, FsError>;

    /// How many items are in the Trash. Always `items()?.len()`.
    fn count(&self) -> Result<usize, FsError>;

    /// Puts an item into `folder`, under its original name, whatever became of its original
    /// folder (#780). [`FsError::NotInTrash`] for an unknown id; [`FsError::NotFound`] or
    /// [`FsError::NotAFolder`] for `folder`; [`FsError::Exists`] if that name is taken there. A
    /// failing call changes nothing and the item stays in the Trash.
    fn restore_to(&mut self, id: TrashId, folder: &Path) -> Result<Path, FsError>;

    /// Removes one item from the Trash for good. [`FsError::NotInTrash`] for an unknown id. The
    /// permit is the kernel's (F7): only a dialog's handler has one.
    fn purge(&mut self, id: TrashId, permit: DeletePermit) -> Result<(), FsError>;

    /// Removes every item from the Trash for good, in the order of [`items`](Trash::items). A
    /// failure part of the way stops there: what was removed is gone, the rest stays listed.
    fn empty(&mut self, permit: DeletePermit) -> Result<(), FsError>;

    /// Removes one item that has passed the 30-day limit; the permit exists only for an expired
    /// item ([`ExpiryPermit::for_item`]). [`FsError::NotInTrash`] for an unknown id.
    fn purge_expired(&mut self, permit: ExpiryPermit) -> Result<(), FsError>;
}

/// Mounted volumes. Nothing on a disk the running system or the home folder
/// depends on is ever `ejectable`, here or in [`Devices`](crate::Devices).
pub trait Volumes {
    /// The mounted volumes, ordered by [`VolumeId`], with free and total space.
    fn volumes(&self) -> Result<Vec<Volume>, FsError>;

    /// Unmounts a volume so it can be unplugged. [`FsError::NoSuchVolume`] for an unknown id;
    /// [`FsError::PermissionDenied`] for a volume that is not ejectable; [`FsError::Busy`] if
    /// something holds it open. Afterwards nothing below its mount point is reachable.
    fn eject(&mut self, id: VolumeId) -> Result<(), FsError>;
}

/// Free space on the volume holding `path` is not part of [`Tree`]; callers ask [`Volumes`]
/// and pick the volume with the longest mount that is a prefix of the path.
pub fn volume_of<'v>(volumes: &'v [Volume], path: &Path) -> Option<&'v Volume> {
    volumes
        .iter()
        .filter(|v| path.starts_with(&v.mount))
        .max_by_key(|v| v.mount.names().len())
}
