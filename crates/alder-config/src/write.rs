//! Where a write goes, decided from what the adapter found. A link is never replaced.

use alder_fileops::Path;

/// One link of a chain: `link` is a symbolic link whose target is `target`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub link: Path,
    pub target: Path,
}

/// What the adapter found about the final target (the last link's target, or the file itself).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facts {
    pub target_exists: bool,
    pub target_writable: bool,
    pub folder_exists: bool,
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

/// The plan for changing `file`, which the adapter found to be the start of `chain` (empty when
/// `file` is not a link). The chain is in order: the first link is `file` itself.
///
/// For any chain: a write is beside the final target only, never beside or over a link, and a
/// link never leads to a created folder.
pub fn plan(file: &Path, chain: &[Link], facts: &Facts) -> WritePlan {
    match chain.last() {
        Some(last) => {
            let first = chain
                .first()
                .map_or_else(|| file.clone(), |l| l.link.clone());
            if facts.target_exists && facts.target_writable && facts.folder_writable {
                WritePlan::WriteBeside(last.target.clone())
            } else {
                WritePlan::Managed {
                    link: first,
                    target: last.target.clone(),
                }
            }
        }
        None => {
            if !facts.folder_exists {
                WritePlan::CreateFolderThenWrite(file.clone())
            } else if !facts.folder_writable || (facts.target_exists && !facts.target_writable) {
                WritePlan::Unwritable(file.clone())
            } else {
                WritePlan::WriteBeside(file.clone())
            }
        }
    }
}
