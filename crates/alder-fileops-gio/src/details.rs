//! [`Properties`] over GIO: an entry's details, its permissions in words, whether a folder takes
//! new items, and a folder's measured size.
//!
//! The mode rules are `alder-fileops`' own pure functions ([`Permissions::from_mode`] and
//! [`Permissions::apply_to`]); this file only reads and writes the `unix::mode` attribute, so the
//! octal never leaves it (F15 on real files is `tests/details.rs`).

use alder_apps::MimeType;
use alder_fileops::{
    Cancel, Details, EntryKind, FsError, Measured, Path, Permissions, Properties, Size, Tree,
};
use gio::prelude::*;

use crate::convert;
use crate::error::map;
use crate::fs::GioFs;

const DETAILS: &str = "standard::type,standard::size,standard::content-type,time::modified,\
time::created,time::access,owner::user,owner::group,unix::mode,unix::uid,access::can-write,\
filesystem::readonly";

/// The uid of this process (the owner of `/proc/self`).
pub(crate) fn my_uid() -> u32 {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata("/proc/self").map_or(u32::MAX, |m| m.uid())
}

fn time(info: &gio::FileInfo, attribute: &str) -> Option<alder_fileops::Mtime> {
    info.has_attribute(attribute)
        .then(|| convert::mtime(info.attribute_uint64(attribute), 0))
        .filter(|m| m.millis() > 0)
}

impl Properties for GioFs {
    fn details(&self, path: &Path) -> Result<Details, FsError> {
        if path.is_root() {
            return Err(FsError::IsRoot);
        }
        let info = convert::file(path)
            .query_info(
                DETAILS,
                gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS,
                self.token(),
            )
            .map_err(|e| map(&e, path))?;
        let is_folder = info.file_type() == gio::FileType::Directory;
        let items = if is_folder {
            let read = convert::file(path)
                .enumerate_children(
                    "standard::name",
                    gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS,
                    self.token(),
                )
                .map_err(|e| map(&e, path))?;
            let mut n: u64 = 0;
            while read
                .next_file(self.token())
                .map_err(|e| map(&e, path))?
                .is_some()
            {
                n = n.saturating_add(1);
            }
            Some(n)
        } else {
            None
        };
        let content = info
            .content_type()
            .and_then(|c| MimeType::parse(c.as_str()).ok())
            .or_else(|| MimeType::parse("application/octet-stream").ok())
            .ok_or(FsError::Io)?;
        let mode = info.attribute_uint32("unix::mode");
        Ok(Details {
            mime: content,
            size: Size::new(u64::try_from(info.size()).unwrap_or(0)),
            items,
            modified: time(&info, "time::modified"),
            created: time(&info, "time::created"),
            opened: time(&info, "time::access"),
            owner: info
                .attribute_string("owner::user")
                .map(|s| s.to_string())
                .unwrap_or_default(),
            group: info
                .attribute_string("owner::group")
                .map(|s| s.to_string())
                .unwrap_or_default(),
            owned_by_me: info.attribute_uint32("unix::uid") == my_uid(),
            permissions: Permissions::from_mode(mode, is_folder),
        })
    }

    fn set_permissions(&mut self, path: &Path, permissions: &Permissions) -> Result<(), FsError> {
        if path.is_root() {
            return Err(FsError::IsRoot);
        }
        let file = convert::file(path);
        let info = file
            .query_info(
                "unix::mode,unix::uid",
                gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS,
                self.token(),
            )
            .map_err(|e| map(&e, path))?;
        if info.attribute_uint32("unix::uid") != my_uid() {
            return Err(FsError::PermissionDenied(path.clone()));
        }
        let current = info.attribute_uint32("unix::mode");
        let is_folder = current & 0o170_000 == 0o040_000;
        let wanted = permissions.apply_to(current, is_folder);
        if wanted == current {
            return Ok(());
        }
        file.set_attribute_uint32(
            "unix::mode",
            wanted,
            gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS,
            self.token(),
        )
        .map_err(|e| map(&e, path))
    }

    fn can_write(&self, folder: &Path) -> Result<bool, FsError> {
        if folder.is_root() {
            return Ok(false);
        }
        let info = convert::file(folder)
            .query_info(DETAILS, gio::FileQueryInfoFlags::NONE, self.token())
            .map_err(|e| map(&e, folder))?;
        if info.file_type() != gio::FileType::Directory {
            return Err(FsError::NotAFolder(folder.clone()));
        }
        let readonly =
            info.has_attribute("filesystem::readonly") && info.boolean("filesystem::readonly");
        Ok(!readonly && info.boolean("access::can-write"))
    }

    fn measure(
        &self,
        folder: &Path,
        cancel: &Cancel,
        progress: &mut dyn FnMut(Measured),
    ) -> Result<Measured, FsError> {
        let top = self.stat(folder)?;
        if top.kind != EntryKind::Folder {
            return Err(FsError::NotAFolder(folder.clone()));
        }
        let mut total = Measured::default();
        let mut pending = vec![folder.clone()];
        progress(total);
        while let Some(dir) = pending.pop() {
            let read = convert::file(&dir)
                .enumerate_children(
                    "standard::name,standard::type,standard::size",
                    gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS,
                    self.token(),
                )
                .map_err(|e| map(&e, &dir))?;
            loop {
                if cancel.is_cancelled() {
                    return Err(FsError::Interrupted);
                }
                let Some(child) = read.next_file(self.token()).map_err(|e| map(&e, &dir))? else {
                    break;
                };
                total.items = total.items.saturating_add(1);
                if child.file_type() == gio::FileType::Directory {
                    if let Some(name) = child
                        .name()
                        .to_str()
                        .and_then(|n| alder_fileops::Name::new(n).ok())
                    {
                        pending.push(dir.join(&name));
                    }
                } else {
                    total.bytes = total
                        .bytes
                        .checked_add(Size::new(u64::try_from(child.size()).unwrap_or(0)))
                        .unwrap_or(Size::new(u64::MAX));
                }
                progress(total);
            }
        }
        Ok(total)
    }
}
