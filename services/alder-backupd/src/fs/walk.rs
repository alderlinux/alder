//! Reading a tree into a `Listing`.

use std::cell::RefCell;
use std::fs;
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;

use alder_backup::exclude::{Exclusions, Facts, excluded};
use alder_backup::listing::{Listing, Node, NodeKind};
use alder_fileops::{EntryKind, Mtime, Name, Path, Size};

const TAG: &[u8] = b"Signature: 8a477f597d28d172789f06886806bc55";

/// A folder is a cache when it holds a `CACHEDIR.TAG` that starts with the standard signature.
fn has_cache_tag(dir: &std::path::Path) -> bool {
    let Ok(mut f) = fs::File::open(dir.join("CACHEDIR.TAG")) else {
        return false;
    };
    let mut buf = [0u8; 43];
    f.read_exact(&mut buf).is_ok() && buf == *TAG
}

pub(crate) fn millis(m: &fs::Metadata) -> u64 {
    let secs = u64::try_from(m.mtime()).unwrap_or(0);
    let nanos = u64::try_from(m.mtime_nsec()).unwrap_or(0);
    secs.saturating_mul(1000).saturating_add(nanos / 1_000_000)
}

pub(crate) fn ctime_nanos(m: &fs::Metadata) -> Option<u64> {
    let secs = u64::try_from(m.ctime()).ok()?;
    let nanos = u64::try_from(m.ctime_nsec()).ok()?;
    secs.checked_mul(1_000_000_000)?.checked_add(nanos)
}

/// Walks `root`. With `prune`, a folder the rules leave out is listed but not entered: a backup of
/// Home does not read through container storage to throw it away.
pub(crate) fn walk(
    root: &std::path::Path,
    prune: Option<&Exclusions>,
    skipped: &RefCell<Vec<String>>,
) -> std::io::Result<Listing> {
    let mut nodes = Vec::new();
    let mut stack: Vec<(PathBuf, Path, bool)> = vec![(root.to_path_buf(), Path::root(), false)];
    while let Some((dir, rel, tagged)) = stack.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(e) => e,
            Err(e) if rel.is_root() => return Err(e),
            Err(_) => {
                skipped
                    .borrow_mut()
                    .push(dir.to_string_lossy().into_owned());
                continue;
            }
        };
        for entry in entries.flatten() {
            let file_name = entry.file_name();
            let Some(text) = file_name.to_str() else {
                skipped
                    .borrow_mut()
                    .push(entry.path().to_string_lossy().into_owned());
                continue;
            };
            let Ok(name) = Name::new(text) else { continue };
            let Ok(meta) = fs::symlink_metadata(entry.path()) else {
                continue;
            };
            let path = rel.join(&name);
            let ft = meta.file_type();
            let kind = if ft.is_symlink() {
                let target = fs::read_link(entry.path()).unwrap_or_default();
                NodeKind::Link(target.to_string_lossy().into_owned())
            } else if ft.is_dir() {
                NodeKind::Folder
            } else if ft.is_file() {
                NodeKind::File
            } else {
                NodeKind::Special
            };
            let mut node = Node {
                path: path.clone(),
                kind,
                size: Size::new(if ft.is_file() { meta.len() } else { 0 }),
                mtime: Mtime::new(millis(&meta)),
                ctime: if ft.is_file() {
                    ctime_nanos(&meta)
                } else {
                    None
                },
                inode: if ft.is_file() { Some(meta.ino()) } else { None },
                mode: meta.mode() & 0o7777,
                cache_tag: false,
            };
            if ft.is_dir() {
                node.cache_tag = has_cache_tag(&entry.path());
                let below = tagged || node.cache_tag;
                let skip = prune.is_some_and(|ex| {
                    let facts = Facts {
                        kind: EntryKind::Folder,
                        in_tagged_cache: below,
                    };
                    excluded(ex, &path, &facts).is_some()
                });
                if !skip {
                    stack.push((entry.path(), path, below));
                }
            }
            nodes.push(node);
        }
    }
    Ok(Listing::new(nodes))
}
