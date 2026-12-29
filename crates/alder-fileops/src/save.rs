//! The save protocol (F9): temporary file, sync, rename; refused when the file on disk is not
//! the one that was opened.
//!
//! ```
//! use alder_fileops::{FileSpec, MemFs, Path, Tree, save::{load, save}};
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let mut fs = MemFs::build().file("/notes.txt", FileSpec::text("old")).finish()?;
//! let path = Path::parse("/notes.txt")?;
//! let opened = load(&fs, &path)?;
//! let stamp = save(&mut fs, &path, b"new", &opened.stamp, None)?;
//! assert_eq!(String::from_utf8_lossy(&fs.read(&path)?), "new");
//! # let _ = stamp; Ok(()) }
//! ```

use crate::{ContentHash, FsError, Name, Path, RenameMode, Stamp, Tree, WriteMode};

/// What [`load`] returns: the bytes and the [`Stamp`] to hand back to [`save`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loaded {
    pub bytes: Vec<u8>,
    /// Identity, size, modification time of what was read, with the content hash of `bytes`.
    pub stamp: Stamp,
}

/// Permission to overwrite a file that changed since it was opened. It is bound to the state the
/// user saw: the stamp of the file *on disk* when the "changed on disk" dialog was shown. If the
/// file changes again after that, the permit no longer fits and the save is refused again.
///
/// Only the interface's "Overwrite" handler constructs one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OverwritePermit {
    disk: Stamp,
}

impl OverwritePermit {
    /// The user chose to overwrite the version whose stamp is `disk` (the `disk` of
    /// [`SaveError::Changed`]).
    pub fn for_disk_version(disk: Stamp) -> Self {
        Self { disk }
    }
}

/// Why a save did not happen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveError {
    /// The file on disk is not the one that was opened. Nothing was written. `disk` is what is
    /// there now: load it to show the difference, or build an [`OverwritePermit`] from it.
    Changed { disk: Stamp },
    /// The file was deleted or moved away since it was opened. Nothing was written.
    Deleted,
    /// The port failed. The file at the destination is as it was before the call, unless the
    /// error is [`FsError::Interrupted`], where it is the old or the new text, never a mixture.
    /// `leftover` is the temporary file that could not be cleaned up, if one remains.
    Failed {
        error: FsError,
        leftover: Option<Path>,
    },
}

fn failed(error: FsError) -> SaveError {
    SaveError::Failed {
        error,
        leftover: None,
    }
}

/// Reads a file with the stamp it had. The stamp is checked after the read, so the bytes and
/// the stamp describe the same state: if the file changed meanwhile, [`FsError::Interrupted`]
/// (read again).
pub fn load<T: Tree>(tree: &T, path: &Path) -> Result<Loaded, FsError> {
    let before = tree.stat(path)?;
    let bytes = tree.read(path)?;
    let after = tree.stat(path)?;
    if !before.stamp.matches(&after.stamp) {
        return Err(FsError::Interrupted);
    }
    let mut stamp = after.stamp;
    stamp.hash = Some(ContentHash::of(bytes.iter().copied()));
    Ok(Loaded { bytes, stamp })
}

/// Whether the file at `path` may be replaced by a save that opened `expected`.
fn check<T: Tree>(
    tree: &T,
    path: &Path,
    expected: &Stamp,
    permit: Option<&OverwritePermit>,
) -> Result<(), SaveError> {
    match tree.stat(path) {
        Err(FsError::NotFound(_)) => Err(SaveError::Deleted),
        Err(e) => Err(failed(e)),
        Ok(entry) => {
            if entry.stamp.matches(expected) {
                return Ok(());
            }
            match permit {
                Some(p) if p.disk.matches(&entry.stamp) => Ok(()),
                _ => Err(SaveError::Changed { disk: entry.stamp }),
            }
        }
    }
}

/// How many temporary names to try before giving up (leftovers of earlier crashes).
const TEMP_ATTEMPTS: u32 = 16;

/// How a temporary file is made: like the file it will replace, or with the port's default.
#[derive(Clone, Copy)]
enum Made<'a> {
    Like(&'a Path),
    Default,
}

/// Writes `bytes` to a new sibling temporary file, returning its path.
fn write_temp<T: Tree>(
    tree: &mut T,
    path: &Path,
    bytes: &[u8],
    made: Made<'_>,
) -> Result<Path, FsError> {
    let (Some(parent), Some(name)) = (path.parent(), path.name()) else {
        return Err(FsError::IsRoot);
    };
    let mut last = FsError::Io;
    for attempt in 0..TEMP_ATTEMPTS {
        // A name made of a valid name plus ASCII cannot be refused; if it ever is, say so.
        let Ok(temp_name) = Name::new(&format!(".{name}.alder-save-{attempt}")) else {
            return Err(FsError::Io);
        };
        let temp = parent.join(&temp_name);
        let made = match made {
            Made::Like(like) => tree.create_like(&temp, bytes, like),
            Made::Default => tree.write(&temp, bytes, WriteMode::CreateNew),
        };
        match made {
            Ok(_) => return Ok(temp),
            Err(FsError::Exists(p)) => last = FsError::Exists(p),
            Err(e) => return Err(e),
        }
    }
    Err(last)
}

/// Linear handle to a temporary sibling file created by [`write_temp`] (`TAU-R006`).
///
/// Every exit path must consume this handle via [`Self::commit`], [`Self::abort`], or
/// [`Self::abort_refusal`]; silently dropping it is rejected by `TAU-R006`.
#[tauten::must_finish]
struct StagedTemp {
    path: Option<Path>,
}

impl StagedTemp {
    fn new(path: Path) -> Self {
        Self { path: Some(path) }
    }

    fn sync<T: Tree>(&self, tree: &mut T) -> Result<(), FsError> {
        match &self.path {
            Some(path) => tree.sync(path),
            None => Err(FsError::Io),
        }
    }

    fn into_path(mut self) -> Path {
        let path = self.path.take();
        core::mem::forget(self);
        path.unwrap_or_else(Path::root)
    }

    fn commit<T: Tree>(
        self,
        tree: &mut T,
        dest: &Path,
        mode: RenameMode,
        bytes: &[u8],
    ) -> Result<Stamp, SaveError> {
        let temp = self.into_path();
        match tree.rename(&temp, dest, mode) {
            Ok(mut stamp) => {
                stamp.hash = Some(ContentHash::of(bytes.iter().copied()));
                Ok(stamp)
            }
            Err(e) => Err(clean_up(tree, &temp, e)),
        }
    }

    fn abort<T: Tree>(self, tree: &mut T, error: FsError) -> SaveError {
        let temp = self.into_path();
        clean_up(tree, &temp, error)
    }

    fn abort_refusal<T: Tree>(self, tree: &mut T, refusal: SaveError) -> SaveError {
        let temp = self.into_path();
        match refusal {
            SaveError::Failed { error, .. } => clean_up(tree, &temp, error),
            other @ (SaveError::Changed { .. } | SaveError::Deleted) => match tree.remove(&temp) {
                Ok(()) => other,
                Err(error) => SaveError::Failed {
                    error,
                    leftover: Some(temp),
                },
            },
        }
    }
}

/// Removes the temporary file after a failure; reports it if it could not be removed.
fn clean_up<T: Tree>(tree: &mut T, temp: &Path, error: FsError) -> SaveError {
    if error == FsError::Interrupted {
        // The filesystem is gone; whatever is left is for the next start to see.
        return SaveError::Failed {
            error,
            leftover: Some(temp.clone()),
        };
    }
    match tree.remove(temp) {
        Ok(()) => failed(error),
        Err(_) => SaveError::Failed {
            error,
            leftover: Some(temp.clone()),
        },
    }
}

/// Saves `bytes` over the file at `path`, which was opened with the stamp `expected`.
///
/// 1. The stamp on disk must [match](Stamp::matches) `expected`, else [`SaveError::Changed`]
///    (or [`SaveError::Deleted`]), unless `permit` was granted for exactly the version now on disk.
/// 2. The bytes go to a temporary sibling, which is synced.
/// 3. The check is made again, then the temporary file is renamed over the original.
///
/// So at any cut the file holds the old text or the new, whole (F9); a refusal changes nothing.
/// The returned stamp is the new file's, to be passed to the next save. The rename is atomic but
/// the port has no compare-and-rename, so a writer that lands between step 3's check and the
/// rename is still replaced: the window is two port calls, not the whole editing session.
///
/// # What a save keeps, and what it does not
///
/// The temporary file is made with [`Tree::create_like`] from the file it will replace: private
/// at creation, given that file's permission bits (set-id included), group and extended
/// attributes before any byte is written, so it is never more readable than the file it replaces,
/// not even after a crash. A script stays executable and a `0600` file stays `0600`.
///
/// What a save does not keep, by decision:
/// - **The entry.** The new file is a new entry (a new [`EntryId`](crate::EntryId)). A file with
///   several hard links is therefore *split*: the path saved gets the new text and the other
///   names keep the old file. Editor may show this (the entry changed) but the port does not
///   refuse it: refusing every saved hard link would make the save unusable on package files and
///   on some backup trees, and the old text is not lost.
/// - **The owner.** The new file belongs to the person saving. For a file owned by somebody else
///   in a folder the person may write to, the save succeeds and the owner changes; saving *as*
///   the owner is the privileged path's job (`alder-admin`), not this one.
/// - **What the volume cannot hold** (extended attributes on a FAT drive, a group the person is
///   not in, a security label the policy gives by folder): kept where the person may set them,
///   dropped silently otherwise. The mode is the exception, see [`Tree::create_like`].
///
/// A path that is a symbolic link is not saved through: [`load`] refuses it ([`FsError::NotAFile`],
/// nothing is resolved through links, see [`Tree`]), so Editor resolves a link at the edge
/// (`std::fs::canonicalize` on the path the person opened) and loads and saves the real path;
/// a save aimed at a link itself would replace the link with a file.
pub fn save<T: Tree>(
    tree: &mut T,
    path: &Path,
    bytes: &[u8],
    expected: &Stamp,
    permit: Option<&OverwritePermit>,
) -> Result<Stamp, SaveError> {
    check(tree, path, expected, permit)?;
    let staged = match write_temp(tree, path, bytes, Made::Like(path)) {
        Ok(temp) => StagedTemp::new(temp),
        // The file went away between the check and the copy of its mode.
        Err(FsError::NotFound(gone)) if &gone == path => return Err(SaveError::Deleted),
        Err(e) => return Err(failed(e)),
    };
    if let Err(e) = staged.sync(tree) {
        return Err(staged.abort(tree, e));
    }
    if let Err(e) = check(tree, path, expected, permit) {
        return Err(staged.abort_refusal(tree, e));
    }
    staged.commit(tree, path, RenameMode::ReplaceFile, bytes)
}

/// Saves a document that has no file yet (a new document's first save): the same protocol, with
/// nothing to replace, so the file gets the port's default for a created file, which is the
/// person's umask. [`FsError::Exists`] (in [`SaveError::Failed`]) if something is at `path`,
/// so a new document never overwrites a file somebody made meanwhile.
pub fn save_new<T: Tree>(tree: &mut T, path: &Path, bytes: &[u8]) -> Result<Stamp, SaveError> {
    let staged = StagedTemp::new(write_temp(tree, path, bytes, Made::Default).map_err(failed)?);
    if let Err(e) = staged.sync(tree) {
        return Err(staged.abort(tree, e));
    }
    staged.commit(tree, path, RenameMode::NoReplace, bytes)
}

impl std::fmt::Display for SaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SaveError::Changed { .. } => f.write_str("the file changed on disk"),
            SaveError::Deleted => f.write_str("the file was deleted"),
            SaveError::Failed { error, .. } => write!(f, "the save failed: {error}"),
        }
    }
}

impl std::error::Error for SaveError {}
