//! [`Trash`] over the freedesktop.org trash (named assumption 6).
//!
//! Trashing is `g_file_trash`, which picks the right trash directory for the file's filesystem
//! and writes the `.trashinfo`. Listing and restoring read those files directly.

use std::collections::BTreeSet;
use std::path::{Path as StdPath, PathBuf};

use alder_fileops::{
    DeletePermit, EntryKind, ExpiryPermit, FsError, Mtime, Path, Size, Trash, TrashId, TrashItem,
    TrashPlace, Tree,
};
use gio::prelude::*;

use crate::convert;
use crate::error::map;
use crate::fs::GioFs;

/// One item as the disk holds it.
#[derive(Clone, Debug)]
struct Found {
    /// The `.trashinfo` file.
    info: PathBuf,
    /// The trashed file or folder.
    payload: PathBuf,
    original: PathBuf,
    deleted: Mtime,
}

fn fnv(text: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

fn id_of(info: &StdPath) -> TrashId {
    TrashId::new(fnv(&info.to_string_lossy()))
}

/// Every trash directory that exists: the home trash and each mount's `.Trash-$uid`.
fn trash_dirs(home: PathBuf) -> Vec<PathBuf> {
    let mut dirs = vec![home];
    let uid = uid();
    let (mounts, _) = gio_unix::MountEntry::mounts();
    for mount in mounts {
        let top = mount.mount_path();
        dirs.push(top.join(format!(".Trash-{uid}")));
        dirs.push(top.join(".Trash").join(uid.to_string()));
    }
    dirs.sort();
    dirs.dedup();
    dirs.retain(|d| d.join("info").is_dir());
    dirs
}

fn uid() -> u32 {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata("/proc/self")
        .map(|m| m.uid())
        .unwrap_or(0)
}

/// The `Path=` of a `.trashinfo`, decoded, and its `DeletionDate=`.
fn read_info(text: &str, trash_dir: &StdPath) -> Option<(PathBuf, Mtime)> {
    let mut original = None;
    let mut deleted = Mtime::default();
    for line in text.lines() {
        if let Some(value) = line.strip_prefix("Path=") {
            let decoded = glib::uri_unescape_string(value, None::<&str>)?;
            let path = PathBuf::from(decoded.as_str());
            original = Some(if path.is_absolute() {
                path
            } else {
                // A topdir trash stores paths relative to the top of its filesystem.
                trash_dir.parent()?.join(path)
            });
        } else if let Some(value) = line.strip_prefix("DeletionDate=")
            && let Ok(when) = glib::DateTime::from_iso8601(value, Some(&glib::TimeZone::local()))
        {
            deleted = convert::mtime(u64::try_from(when.to_unix()).unwrap_or(0), 0);
        }
    }
    Some((original?, deleted))
}

fn scan(home: PathBuf) -> Vec<Found> {
    let mut found = Vec::new();
    for dir in trash_dirs(home) {
        let Ok(read) = std::fs::read_dir(dir.join("info")) else {
            continue;
        };
        for entry in read.flatten() {
            let info = entry.path();
            let Some(stem) = info
                .file_name()
                .and_then(|n| n.to_str())
                .and_then(|n| n.strip_suffix(".trashinfo"))
            else {
                continue;
            };
            let payload = dir.join("files").join(stem);
            if std::fs::symlink_metadata(&payload).is_err() {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&info) else {
                continue;
            };
            if let Some((original, deleted)) = read_info(&text, &dir) {
                found.push(Found {
                    info,
                    payload,
                    original,
                    deleted,
                });
            }
        }
    }
    found.sort_by_key(|f| id_of(&f.info));
    found
}

fn item_of(fs: &GioFs, found: &Found) -> Option<TrashItem> {
    let original = convert::path_of(&found.original)?;
    let payload = convert::path_of(&found.payload)?;
    let entry = fs.stat(&payload).ok()?;
    Some(TrashItem {
        id: id_of(&found.info),
        original,
        kind: entry.kind,
        size: if entry.kind == EntryKind::Folder {
            Size::new(0)
        } else {
            entry.size
        },
        deleted: found.deleted,
        // Only the home Trash is read until #784.
        place: TrashPlace::Computer,
    })
}

impl GioFs {
    /// Trashes into the home Trash if `path` is on its filesystem; `None` if it is not.
    fn trash_into_home(
        &self,
        path: &Path,
        original: &StdPath,
        home: &StdPath,
    ) -> Result<Option<Found>, FsError> {
        use std::os::unix::fs::MetadataExt;
        let (files, infos) = (home.join("files"), home.join("info"));
        for dir in [&files, &infos] {
            std::fs::create_dir_all(dir).map_err(|_e| FsError::PermissionDenied(path.clone()))?;
        }
        let same_fs = match (
            std::fs::symlink_metadata(original),
            std::fs::metadata(&files),
        ) {
            (Ok(a), Ok(b)) => a.dev() == b.dev(),
            (Err(_), _) | (_, Err(_)) => false,
        };
        if !same_fs {
            return Ok(None);
        }
        let base = original
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or(FsError::Io)?
            .to_string();
        let now = glib::DateTime::now_local().map_err(|_e| FsError::Io)?;
        let stamp = now.format("%Y-%m-%dT%H:%M:%S").map_err(|_e| FsError::Io)?;
        let text = format!(
            "[Trash Info]\nPath={}\nDeletionDate={stamp}\n",
            glib::uri_escape_string(original.to_string_lossy().as_ref(), Some("/"), true)
        );
        // The record is created first and exclusively: it claims the name.
        for attempt in 0u32..1000 {
            let name = if attempt == 0 {
                base.clone()
            } else {
                format!("{base}.{attempt}")
            };
            let info = infos.join(format!("{name}.trashinfo"));
            let payload = files.join(&name);
            if payload.symlink_metadata().is_ok() {
                continue;
            }
            let record = gio::File::for_path(&info);
            let out = match record.create(gio::FileCreateFlags::PRIVATE, self.token()) {
                Ok(out) => out,
                Err(e) if e.matches(gio::IOErrorEnum::Exists) => continue,
                Err(e) => return Err(map(&e, path)),
            };
            let written = out
                .write_all(text.as_bytes(), self.token())
                .map_err(|e| map(&e, path))
                .and_then(|_| out.close(self.token()).map_err(|e| map(&e, path)));
            let moved = written.and_then(|()| {
                convert::file(path)
                    .move_(
                        &gio::File::for_path(&payload),
                        gio::FileCopyFlags::NOFOLLOW_SYMLINKS
                            | gio::FileCopyFlags::NO_FALLBACK_FOR_MOVE,
                        self.token(),
                        None::<&mut dyn FnMut(i64, i64)>,
                    )
                    .map_err(|e| map(&e, path))
            });
            if let Err(e) = moved {
                // The claim is withdrawn; a record that stays is skipped (it has no payload).
                if let Err(_leftover) = std::fs::remove_file(&info) {}
                return Err(e);
            }
            return Ok(Some(Found {
                info,
                payload,
                original: original.to_path_buf(),
                deleted: convert::mtime(u64::try_from(now.to_unix()).unwrap_or(0), 0),
            }));
        }
        Err(FsError::Io)
    }
}

impl Trash for GioFs {
    fn trash(&mut self, path: &Path) -> Result<TrashItem, FsError> {
        if path.is_root() {
            return Err(FsError::IsRoot);
        }
        self.stat(path)?;
        let wanted = PathBuf::from(path.to_string());
        let home = self.home_trash();
        if let Some(info) = self.trash_into_home(path, &wanted, &home)? {
            return item_of(self, &info).ok_or(FsError::Io);
        }
        // Another filesystem: let GIO choose the trash directory and find what it wrote.
        let before: BTreeSet<PathBuf> = scan(home.clone()).into_iter().map(|f| f.info).collect();
        convert::file(path)
            .trash(self.token())
            .map_err(|e| map(&e, path))?;
        let appeared = scan(home)
            .into_iter()
            .find(|f| !before.contains(&f.info) && f.original == wanted);
        appeared.and_then(|f| item_of(self, &f)).ok_or(FsError::Io)
    }

    fn restore(&mut self, id: TrashId) -> Result<Path, FsError> {
        let Some(found) = scan(self.home_trash())
            .into_iter()
            .find(|f| id_of(&f.info) == id)
        else {
            return Err(FsError::NotInTrash(id));
        };
        let (Some(original), Some(payload)) = (
            convert::path_of(&found.original),
            convert::path_of(&found.payload),
        ) else {
            return Err(FsError::Io);
        };
        if self.stat(&original).is_ok() {
            return Err(FsError::Exists(original));
        }
        if let Some(parent) = original.parent()
            && !parent.is_root()
        {
            match self.stat(&parent) {
                Ok(e) if e.kind == EntryKind::Folder => {}
                Ok(_) => return Err(FsError::NotAFolder(parent)),
                Err(e) => return Err(e),
            }
        }
        convert::file(&payload)
            .move_(
                &convert::file(&original),
                gio::FileCopyFlags::NOFOLLOW_SYMLINKS | gio::FileCopyFlags::NO_FALLBACK_FOR_MOVE,
                self.token(),
                None::<&mut dyn FnMut(i64, i64)>,
            )
            .map_err(|e| map(&e, &original))?;
        // The item is back; its record goes. A record that cannot be removed is harmless: the
        // payload is gone, so it is not listed again.
        if let Err(_leftover) = std::fs::remove_file(&found.info) {}
        Ok(original)
    }

    fn items(&self) -> Result<Vec<TrashItem>, FsError> {
        Ok(scan(self.home_trash())
            .iter()
            .filter_map(|f| item_of(self, f))
            .collect())
    }

    fn count(&self) -> Result<usize, FsError> {
        Ok(self.items()?.len())
    }

    // The next four are the contract of #780; the real implementation is #784.
    fn restore_to(&mut self, _id: TrashId, _folder: &Path) -> Result<Path, FsError> {
        Err(FsError::Io)
    }

    fn purge(&mut self, _id: TrashId, _permit: DeletePermit) -> Result<(), FsError> {
        Err(FsError::Io)
    }

    fn empty(&mut self, _permit: DeletePermit) -> Result<(), FsError> {
        Err(FsError::Io)
    }

    fn purge_expired(&mut self, _permit: ExpiryPermit) -> Result<(), FsError> {
        Err(FsError::Io)
    }
}
