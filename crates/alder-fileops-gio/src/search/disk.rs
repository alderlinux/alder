//! The disk as a [`Source`](alder_fileops::search_walk::Source): listing and bounded reads with
//! `std::fs`, never following a link.

use std::fs;
use std::io::{self, Read};
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;

use alder_fileops::search_walk::Source;
use alder_fileops::{Entry, EntryId, EntryKind, FsError, Mtime, Name, Path, Size, Stamp};

/// The real files.
#[derive(Clone, Copy, Debug, Default)]
pub struct Disk;

pub(crate) fn std_path(path: &Path) -> PathBuf {
    PathBuf::from(path.to_string())
}

fn map(e: &io::Error, path: &Path) -> FsError {
    match e.kind() {
        io::ErrorKind::NotFound => FsError::NotFound(path.clone()),
        io::ErrorKind::PermissionDenied => FsError::PermissionDenied(path.clone()),
        _ => match e.raw_os_error() {
            Some(20) => FsError::NotAFolder(path.clone()),
            Some(107 | 112 | 5) => FsError::Disconnected(path.clone()),
            _ => FsError::Io,
        },
    }
}

fn entry_of(name: Name, meta: &fs::Metadata) -> Entry {
    let kind = if meta.file_type().is_symlink() {
        EntryKind::Link
    } else if meta.is_dir() {
        EntryKind::Folder
    } else {
        EntryKind::File
    };
    let size = Size::new(meta.len());
    let mtime = Mtime::new(u64::try_from(meta.mtime().saturating_mul(1000)).unwrap_or(0));
    Entry {
        name,
        kind,
        size,
        mtime,
        stamp: Stamp {
            id: EntryId::new(meta.ino()),
            size,
            mtime,
            hash: None,
        },
    }
}

impl Disk {
    /// The entry at `path`, a link as itself.
    pub fn stat(&self, path: &Path) -> Result<Entry, FsError> {
        let name = path.name().cloned().ok_or(FsError::IsRoot)?;
        let meta = fs::symlink_metadata(std_path(path)).map_err(|e| map(&e, path))?;
        Ok(entry_of(name, &meta))
    }
}

impl Source for Disk {
    fn list(&self, dir: &Path) -> Result<Vec<Entry>, FsError> {
        let mut out = Vec::new();
        for item in fs::read_dir(std_path(dir)).map_err(|e| map(&e, dir))? {
            let Ok(item) = item else { continue };
            let Ok(name) = item.file_name().into_string() else {
                continue;
            };
            let Ok(name) = Name::new(&name) else { continue };
            // An entry that vanished or cannot be read is left out of the listing.
            if let Ok(meta) = fs::symlink_metadata(item.path()) {
                out.push(entry_of(name, &meta));
            }
        }
        out.sort_by(|a, b| a.name.as_str().cmp(b.name.as_str()));
        Ok(out)
    }

    fn read_bounded(&self, path: &Path, max: u64) -> Result<Vec<u8>, FsError> {
        let file = fs::File::open(std_path(path)).map_err(|e| map(&e, path))?;
        let mut bytes = Vec::new();
        file.take(max.saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(|e| map(&e, path))?;
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > max {
            return Err(FsError::Io);
        }
        Ok(bytes)
    }
}
