//! GIO errors, mapped to the ports' typed error.

use alder_fileops::{FsError, Path};
use gio::IOErrorEnum;

/// The [`FsError`] for a failure at `path`. `path` is the one that was missing or in the way.
pub fn map(error: &glib::Error, path: &Path) -> FsError {
    match error.kind::<IOErrorEnum>() {
        Some(IOErrorEnum::NotFound) => FsError::NotFound(path.clone()),
        Some(IOErrorEnum::Exists | IOErrorEnum::WouldMerge) => FsError::Exists(path.clone()),
        Some(IOErrorEnum::NotDirectory) => FsError::NotAFolder(path.clone()),
        Some(IOErrorEnum::IsDirectory | IOErrorEnum::WouldRecurse) => {
            FsError::NotAFile(path.clone())
        }
        Some(IOErrorEnum::NotEmpty) => FsError::NotEmpty(path.clone()),
        Some(IOErrorEnum::PermissionDenied | IOErrorEnum::ReadOnly) => {
            FsError::PermissionDenied(path.clone())
        }
        Some(IOErrorEnum::NoSpace) => FsError::NoSpace(path.clone()),
        Some(IOErrorEnum::Cancelled | IOErrorEnum::TimedOut | IOErrorEnum::HostUnreachable) => {
            FsError::Interrupted
        }
        Some(IOErrorEnum::NotSupported) => FsError::NoTrash(path.clone()),
        // GIO adds codes between releases; whatever has no better name is an I/O failure.
        Some(_) | None => FsError::Io,
    }
}
