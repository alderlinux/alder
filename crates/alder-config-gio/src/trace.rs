//! Following a path through links, the way the adapter needs it: every link met (a file or a
//! folder on the way), the real path they lead to, and the folders to watch so that any of them
//! being re-pointed is noticed.

use std::collections::{BTreeSet, VecDeque};
use std::ffi::OsString;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

use alder_config::write::{Facts, Link};
use gio::prelude::*;

/// More links than this on one path are taken to be a loop.
const MAX_LINKS: usize = 40;

/// What was found along a path.
///
/// A link of the system's layout is not listed: one that root owns, in a folder this process
/// cannot write, and that resolves (`/home -> var/home` on an installed system). The person did
/// not make it and cannot re-point it, so it says nothing about who keeps their files.
#[derive(Debug, Clone)]
pub struct Trace {
    /// Each link met, in order, with the absolute place it leads to.
    pub links: Vec<(PathBuf, PathBuf)>,
    /// The real path, with no link in it (it may not exist).
    pub real: PathBuf,
    /// Some link leads to nothing (or in a loop). A folder missing below a link that resolves
    /// does not make it dangle.
    pub dangling: bool,
    /// The folders holding each link met, and the real path's folder, nearest existing ancestor
    /// when it is missing, and the original path's: watch all of these.
    pub places: BTreeSet<PathBuf>,
}

fn components(path: &Path) -> VecDeque<OsString> {
    path.components()
        .filter_map(|c| match c {
            Component::Normal(n) => Some(n.to_os_string()),
            Component::ParentDir => Some(OsString::from("..")),
            Component::RootDir | Component::CurDir | Component::Prefix(_) => None,
        })
        .collect()
}

/// The nearest ancestor of `dir` (or `dir`) that exists as a folder.
pub fn nearest_folder(dir: &Path) -> PathBuf {
    let mut cur = dir.to_path_buf();
    while !cur.is_dir() {
        if !cur.pop() {
            return PathBuf::from("/");
        }
    }
    cur
}

/// Follows `file` (absolute) component by component.
pub fn trace(file: &Path) -> Trace {
    let mut pending = components(file);
    let mut cur = PathBuf::from("/");
    let mut links = Vec::new();
    let mut met = 0;
    let mut places = BTreeSet::new();
    let mut dangling = false;
    while let Some(part) = pending.pop_front() {
        if part == ".." {
            cur.pop();
            continue;
        }
        let next = cur.join(&part);
        match std::fs::symlink_metadata(&next) {
            Ok(meta) if meta.file_type().is_symlink() => {
                met += 1;
                if met > MAX_LINKS {
                    dangling = true;
                    cur = next;
                    break;
                }
                let Ok(to) = std::fs::read_link(&next) else {
                    dangling = true;
                    cur = next;
                    break;
                };
                places.insert(cur.clone());
                let target = if to.is_absolute() {
                    to.clone()
                } else {
                    cur.join(&to)
                };
                // Follows the link: an error is a target that is missing, or a loop.
                let resolves = std::fs::metadata(&next).is_ok();
                dangling |= !resolves;
                if !(resolves && meta.uid() == 0 && !can_write(&cur)) {
                    links.push((next, target));
                }
                if to.is_absolute() {
                    cur = PathBuf::from("/");
                }
                for c in components(&to).into_iter().rev() {
                    pending.push_front(c);
                }
            }
            Ok(_) => cur = next,
            Err(_) => {
                cur = next;
                for rest in pending.drain(..) {
                    cur.push(rest);
                }
            }
        }
    }
    let folder = cur
        .parent()
        .map_or_else(|| PathBuf::from("/"), Path::to_path_buf);
    places.insert(nearest_folder(&folder));
    if let Some(parent) = file.parent() {
        places.insert(nearest_folder(parent));
    }
    Trace {
        links,
        real: cur,
        dangling,
        places,
    }
}

/// Whether this process can write to `path` (false if it does not exist).
pub fn can_write(path: &Path) -> bool {
    gio::File::for_path(path)
        .query_info(
            "access::can-write",
            gio::FileQueryInfoFlags::NONE,
            gio::Cancellable::NONE,
        )
        .is_ok_and(|i| i.boolean("access::can-write"))
}

/// The facts [`alder_config::write::plan`] needs, and the chain, for a trace.
pub fn facts(t: &Trace) -> (Facts, Vec<Link>) {
    let folder = t
        .real
        .parent()
        .map_or_else(|| PathBuf::from("/"), Path::to_path_buf);
    let folder_exists = folder.is_dir();
    let exists = t.real.exists();
    let facts = Facts {
        dangling: t.dangling,
        target_writable: !exists || can_write(&t.real),
        folder_exists,
        folder_writable: can_write(&nearest_folder(&folder)),
    };
    let chain = t
        .links
        .iter()
        .filter_map(|(l, to)| {
            Some(Link {
                link: to_path(l)?,
                target: to_path(to)?,
            })
        })
        .collect();
    (facts, chain)
}

/// An absolute UTF-8 path as the contract's path type.
pub fn to_path(p: &Path) -> Option<alder_fileops::Path> {
    alder_fileops::Path::parse(p.to_str()?).ok()
}
