//! Where a write goes, decided from what the adapter found. A link is never replaced.

use alder_fileops::Path;

/// One link of a chain: `link` is a symbolic link whose target is `target`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub link: Path,
    pub target: Path,
}

/// What the adapter found out about the final target (the real file the links lead to, or the
/// file itself when there are none).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facts {
    /// The last link leads to nothing: the target, or a folder on the way to it, is missing and
    /// the link itself is what is missing it. Never true when the chain is empty.
    pub dangling: bool,
    /// The target file can be written, or is missing and so would be created.
    pub target_writable: bool,
    /// The target's folder exists.
    pub folder_exists: bool,
    /// The target's folder can be written.
    pub folder_writable: bool,
}

/// What to do to change a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WritePlan {
    /// Write a temporary file beside this path (never a link), sync it, rename it over this path.
    WriteBeside(Path),
    /// The folder does not exist: create it (mode 0700), then write this path.
    CreateFolderThenWrite(Path),
    /// The file is a link whose target cannot be written (or leads nowhere): write nothing.
    Managed { link: Path, target: Path },
    /// A plain file or folder that cannot be written: write nothing.
    Unwritable(Path),
}

/// The plan for changing `file`. `chain` is the links the adapter met on the way from `file` to
/// `target`, in order (empty when there are none), and `target` is the real path they lead to.
///
/// For any chain: a write is beside `target` only, never beside or over a link, and a link is
/// never filled in when it leads nowhere.
pub fn plan(file: &Path, chain: &[Link], target: &Path, facts: &Facts) -> WritePlan {
    match chain.first() {
        Some(first) => {
            if !facts.dangling
                && facts.folder_exists
                && facts.target_writable
                && facts.folder_writable
            {
                WritePlan::WriteBeside(target.clone())
            } else {
                WritePlan::Managed {
                    link: first.link.clone(),
                    target: target.clone(),
                }
            }
        }
        None => {
            if !facts.folder_exists {
                WritePlan::CreateFolderThenWrite(file.clone())
            } else if !facts.folder_writable || !facts.target_writable {
                WritePlan::Unwritable(file.clone())
            } else {
                WritePlan::WriteBeside(file.clone())
            }
        }
    }
}
