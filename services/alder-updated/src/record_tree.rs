//! Local filesystem [`Tree`] implementation for atomic durable persistence of
//! `/var/lib/alder-update/record.json` via [`alder_update_core::RecordFile`].

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path as StdPath, PathBuf};

use alder_fileops::{
    Comparison, Entry, EntryId, EntryKind, FsError, Mtime, Name, Path, RenameMode, Size, Stamp,
    Tree, WriteMode,
};
use alder_update_core::RecordFile;

/// Opens a [`RecordFile`] backed by [`LocalTree`], creating the parent directory if needed.
///
/// # Errors
///
/// Returns an I/O error if the parent directory cannot be created or if `path` is not a valid
/// absolute normalized path.
pub fn open_record_file(path: &StdPath) -> io::Result<RecordFile<LocalTree>> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let text = path
        .to_str()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "non-UTF-8 record path"))?;
    let parsed = Path::parse(text).map_err(|e| {
        io::Error::new(io::ErrorKind::InvalidInput, format!("bad record path: {e}"))
    })?;
    Ok(RecordFile::new(LocalTree, parsed))
}

/// Minimal local filesystem adapter implementing [`Tree`] for the update record.
#[derive(Clone, Copy, Debug, Default)]
pub struct LocalTree;

fn std_path(path: &Path) -> PathBuf {
    PathBuf::from(path.to_string())
}

fn map_io(err: &io::Error, path: &Path) -> FsError {
    match err.kind() {
        io::ErrorKind::NotFound => FsError::NotFound(path.clone()),
        io::ErrorKind::AlreadyExists => FsError::Exists(path.clone()),
        io::ErrorKind::PermissionDenied => FsError::PermissionDenied(path.clone()),
        io::ErrorKind::NotADirectory => FsError::NotAFolder(path.clone()),
        io::ErrorKind::IsADirectory => FsError::NotAFile(path.clone()),
        io::ErrorKind::DirectoryNotEmpty => FsError::NotEmpty(path.clone()),
        io::ErrorKind::StorageFull => FsError::NoSpace(path.clone()),
        io::ErrorKind::Interrupted => FsError::Interrupted,
        _ => FsError::Io,
    }
}

fn stamp_from_meta(meta: &fs::Metadata) -> Stamp {
    let ms = u64::try_from(
        meta.mtime()
            .saturating_mul(1_000)
            .saturating_add(meta.mtime_nsec() / 1_000_000),
    )
    .unwrap_or(0);
    Stamp {
        id: EntryId::new(meta.ino()),
        size: Size::new(meta.len()),
        mtime: Mtime::new(ms),
        hash: None,
    }
}

fn entry_from_meta(name: Name, meta: &fs::Metadata) -> Entry {
    let kind = if meta.is_dir() {
        EntryKind::Folder
    } else if meta.file_type().is_symlink() {
        EntryKind::Link
    } else {
        EntryKind::File
    };
    Entry {
        name,
        kind,
        size: Size::new(meta.len()),
        mtime: stamp_from_meta(meta).mtime,
        stamp: stamp_from_meta(meta),
    }
}

fn write_atomic_new(target: &StdPath, data: &[u8], mode: u32) -> io::Result<fs::Metadata> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(target)?;
    file.write_all(data)?;
    file.metadata()
}

impl Tree for LocalTree {
    fn list(&self, dir: &Path) -> Result<Vec<Entry>, FsError> {
        let p = std_path(dir);
        let read_dir = fs::read_dir(&p).map_err(|e| map_io(&e, dir))?;
        let mut entries = Vec::new();
        for item in read_dir {
            let item = item.map_err(|e| map_io(&e, dir))?;
            let Some(name_str) = item.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            let Ok(name) = Name::new(&name_str) else {
                continue;
            };
            let meta = fs::symlink_metadata(item.path()).map_err(|e| map_io(&e, dir))?;
            entries.push(entry_from_meta(name, &meta));
        }
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(entries)
    }

    fn stat(&self, path: &Path) -> Result<Entry, FsError> {
        let Some(name) = path.name().cloned() else {
            return Err(FsError::IsRoot);
        };
        let meta = fs::symlink_metadata(std_path(path)).map_err(|e| map_io(&e, path))?;
        Ok(entry_from_meta(name, &meta))
    }

    fn read(&self, path: &Path) -> Result<Vec<u8>, FsError> {
        let p = std_path(path);
        let meta = fs::symlink_metadata(&p).map_err(|e| map_io(&e, path))?;
        if !meta.is_file() {
            return Err(FsError::NotAFile(path.clone()));
        }
        fs::read(&p).map_err(|e| map_io(&e, path))
    }

    fn create_folder(&mut self, path: &Path) -> Result<Entry, FsError> {
        let Some(name) = path.name().cloned() else {
            return Err(FsError::IsRoot);
        };
        let p = std_path(path);
        fs::create_dir(&p).map_err(|e| map_io(&e, path))?;
        let meta = fs::symlink_metadata(&p).map_err(|e| map_io(&e, path))?;
        Ok(entry_from_meta(name, &meta))
    }

    fn write(&mut self, path: &Path, data: &[u8], mode: WriteMode) -> Result<Stamp, FsError> {
        let p = std_path(path);
        let meta = match mode {
            WriteMode::CreateNew => {
                write_atomic_new(&p, data, 0o644).map_err(|e| map_io(&e, path))?
            }
            WriteMode::Overwrite => {
                if let Ok(existing) = fs::symlink_metadata(&p)
                    && !existing.is_file()
                {
                    return Err(FsError::NotAFile(path.clone()));
                }
                let mut file = OpenOptions::new()
                    .write(true)
                    .create(true)
                    .truncate(true)
                    .open(&p)
                    .map_err(|e| map_io(&e, path))?;
                file.write_all(data).map_err(|e| map_io(&e, path))?;
                file.metadata().map_err(|e| map_io(&e, path))?
            }
        };
        Ok(stamp_from_meta(&meta))
    }

    fn create_like(&mut self, path: &Path, data: &[u8], like: &Path) -> Result<Stamp, FsError> {
        let like_meta = fs::symlink_metadata(std_path(like)).map_err(|e| map_io(&e, like))?;
        if !like_meta.is_file() {
            return Err(FsError::NotAFile(like.clone()));
        }
        let target_mode = like_meta.permissions().mode() & 0o7777;
        let p = std_path(path);
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&p)
            .map_err(|e| map_io(&e, path))?;
        if let Err(e) = file.set_permissions(fs::Permissions::from_mode(target_mode)) {
            let _ = fs::remove_file(&p);
            return Err(map_io(&e, path));
        }
        if let Err(e) = file.write_all(data) {
            let _ = fs::remove_file(&p);
            return Err(map_io(&e, path));
        }
        let meta = file.metadata().map_err(|e| map_io(&e, path))?;
        Ok(stamp_from_meta(&meta))
    }

    fn copy(
        &mut self,
        from: &Path,
        to: &Path,
        replace: bool,
        progress: &mut dyn FnMut(Size) -> bool,
    ) -> Result<Stamp, FsError> {
        let data = self.read(from)?;
        if !progress(Size::new(u64::try_from(data.len()).unwrap_or(u64::MAX))) {
            return Err(FsError::Interrupted);
        }
        let mode = if replace {
            WriteMode::Overwrite
        } else {
            WriteMode::CreateNew
        };
        self.write(to, &data, mode)
    }

    fn sync(&mut self, path: &Path) -> Result<(), FsError> {
        let p = std_path(path);
        let file = File::open(&p).map_err(|e| map_io(&e, path))?;
        file.sync_all().map_err(|e| map_io(&e, path))?;
        if let Some(parent) = p.parent()
            && let Ok(dir) = File::open(parent)
        {
            dir.sync_all().map_err(|e| map_io(&e, path))?;
        }
        Ok(())
    }

    fn rename(&mut self, from: &Path, to: &Path, mode: RenameMode) -> Result<Stamp, FsError> {
        if from == to {
            return self.stat(to).map(|e| e.stamp);
        }
        let src = std_path(from);
        let dst = std_path(to);
        if matches!(mode, RenameMode::NoReplace) && fs::symlink_metadata(&dst).is_ok() {
            return Err(FsError::Exists(to.clone()));
        }
        if matches!(mode, RenameMode::ReplaceFile)
            && let Ok(meta) = fs::symlink_metadata(&dst)
            && meta.is_dir()
        {
            return Err(FsError::NotAFile(to.clone()));
        }
        fs::rename(&src, &dst).map_err(|e| map_io(&e, to))?;
        let meta = fs::symlink_metadata(&dst).map_err(|e| map_io(&e, to))?;
        Ok(stamp_from_meta(&meta))
    }

    fn remove(&mut self, path: &Path) -> Result<(), FsError> {
        let p = std_path(path);
        let meta = fs::symlink_metadata(&p).map_err(|e| map_io(&e, path))?;
        if meta.is_dir() {
            fs::remove_dir(&p).map_err(|e| map_io(&e, path))
        } else {
            fs::remove_file(&p).map_err(|e| map_io(&e, path))
        }
    }

    fn compare(&self, a: &Path, b: &Path) -> Result<Comparison, FsError> {
        let left = self.read(a)?;
        let right = self.read(b)?;
        Ok(if left == right {
            Comparison::Identical
        } else {
            Comparison::Different
        })
    }
}
