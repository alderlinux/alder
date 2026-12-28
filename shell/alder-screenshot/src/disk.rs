//! The [`Folder`] port over the real filesystem.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

use alder_shell_model::screenshot::{Folder, WriteError};

pub struct Disk;

fn why(e: &io::Error) -> WriteError {
    match e.kind() {
        io::ErrorKind::AlreadyExists => WriteError::Exists,
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => WriteError::Full,
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => WriteError::Denied,
        _ => WriteError::Other,
    }
}

/// Create `path`, which must not exist, with `bytes`; remove it again if that fails part way.
fn create_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    if written.is_err() {
        remove(path);
    }
    written
}

fn remove(path: &Path) {
    if let Err(e) = fs::remove_file(path) {
        tracing::warn!("could not remove {}: {e}", path.display());
    }
}

impl Folder for Disk {
    fn create(&mut self, folder: &Path) -> Result<(), WriteError> {
        fs::create_dir_all(folder).map_err(|e| {
            tracing::warn!("{}: {e}", folder.display());
            // A file where the folder should be is not "a screenshot already there".
            match why(&e) {
                WriteError::Exists => WriteError::Other,
                other => other,
            }
        })
    }

    /// Written beside the target and then linked to its name, so a reader never sees half a
    /// picture and an existing file is never replaced. A filesystem without hard links gets the
    /// file created in place.
    fn write_new(&mut self, path: &Path, bytes: &[u8]) -> Result<(), WriteError> {
        let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
            return Err(WriteError::Other);
        };
        let part = folder.join(format!(
            ".{}.{}.part",
            name.to_string_lossy(),
            std::process::id()
        ));
        // Left over if the service was killed while writing.
        if part.exists() {
            remove(&part);
        }
        create_whole(&part, bytes).map_err(|e| {
            tracing::warn!("{}: {e}", part.display());
            why(&e)
        })?;
        let linked = match fs::hard_link(&part, path) {
            Err(e) if e.kind() != io::ErrorKind::AlreadyExists => create_whole(path, bytes),
            other => other,
        };
        remove(&part);
        linked.map_err(|e| why(&e))
    }
}

#[cfg(test)]
mod tests {
    use alder_shell_model::screenshot::{Stamp, save};

    use super::*;

    const AT: Stamp = Stamp {
        year: 2026,
        month: 12,
        day: 22,
        hour: 9,
        minute: 0,
        second: 0,
    };

    #[test]
    fn a_missing_folder_is_made_and_nothing_is_written_over() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("Pictures/Screenshots");
        let first = save(&mut Disk, &folder, AT, b"one").unwrap();
        let second = save(&mut Disk, &folder, AT, b"two").unwrap();
        assert_eq!(fs::read(&first).unwrap(), b"one");
        assert_eq!(fs::read(&second).unwrap(), b"two");
        let names: Vec<_> = fs::read_dir(&folder)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names.len(), 2, "no part file stays: {names:?}");
    }

    #[test]
    fn a_file_where_the_folder_should_be_is_said() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("Pictures"), b"").unwrap();
        let folder = dir.path().join("Pictures/Screenshots");
        assert_eq!(save(&mut Disk, &folder, AT, b"x"), Err(WriteError::Other));
    }
}
