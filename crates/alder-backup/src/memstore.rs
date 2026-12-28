//! `MemStore`: Home, a backup location and the Trash in memory, with faults. It is the store the
//! fault tests run over; it refuses what a correct run never does (writing onto a path that
//! exists in Home), so a plan's mistake shows as a failure.

use std::collections::{BTreeMap, BTreeSet};

use alder_fileops::{Mtime, Path, Size};

use crate::listing::{Listing, Node, NodeKind};
use crate::manifest;
use crate::plan::{BackupStep, RestoreStep};
use crate::run::{BackupCommand, Fault};
use crate::store::{Store, Walk};

/// What an entry holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
    File(Vec<u8>),
    Folder,
    Link(String),
    Special,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub content: Content,
    pub mode: u32,
    pub mtime: u64,
    pub ctime: u64,
    pub inode: u64,
}

impl Entry {
    pub fn file(bytes: &[u8], mtime: u64) -> Self {
        Self {
            content: Content::File(bytes.to_vec()),
            mode: 0o644,
            mtime,
            ctime: mtime,
            inode: 1,
        }
    }
    pub fn folder() -> Self {
        Self {
            content: Content::Folder,
            mode: 0o755,
            mtime: 0,
            ctime: 0,
            inode: 0,
        }
    }
}

/// A tree of entries and, for a backup, its manifest.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tree {
    pub entries: BTreeMap<Path, Entry>,
    pub manifest: Option<String>,
}

fn size_of(e: &Entry) -> u64 {
    match &e.content {
        Content::File(b) => u64::try_from(b.len()).unwrap_or(u64::MAX),
        Content::Folder | Content::Link(_) | Content::Special => 0,
    }
}

fn listing(tree: &BTreeMap<Path, Entry>, tagged: &BTreeSet<Path>) -> Listing {
    Listing::new(
        tree.iter()
            .map(|(path, e)| {
                let kind = match &e.content {
                    Content::File(_) => NodeKind::File,
                    Content::Folder => NodeKind::Folder,
                    Content::Link(t) => NodeKind::Link(t.clone()),
                    Content::Special => NodeKind::Special,
                };
                let mut node = Node::new(path.clone(), kind, size_of(e), e.mtime, e.mode);
                if node.kind == NodeKind::File {
                    node.ctime = Some(e.ctime);
                    node.inode = Some(e.inode);
                }
                node.cache_tag = tagged.contains(path);
                node
            })
            .collect(),
    )
}

#[derive(Clone, Debug, Default)]
pub struct MemStore {
    pub home: BTreeMap<Path, Entry>,
    /// Folders in Home that hold a valid `CACHEDIR.TAG`.
    pub tagged: BTreeSet<Path>,
    /// The backup: what is live.
    pub current: Option<Tree>,
    /// The tree being built, or the one that was replaced.
    pub incoming: Option<Tree>,
    pub trash: Vec<(Path, Entry)>,
    /// Files that cannot be read.
    pub unreadable: BTreeSet<Path>,
    /// Bytes the location can still take in copies, if limited.
    pub location_room: Option<u64>,
    pub home_room: Option<u64>,
    /// The drive goes away after this many effects: every later one fails.
    pub fail_after: Option<usize>,
    pub effects: usize,
}

impl MemStore {
    pub fn new(home: BTreeMap<Path, Entry>) -> Self {
        Self {
            home,
            ..Self::default()
        }
    }

    fn tick(&mut self) -> Result<(), Fault> {
        self.effects = self.effects.saturating_add(1);
        match self.fail_after {
            Some(n) if self.effects > n => Err(Fault::LocationRemoved),
            _ => Ok(()),
        }
    }

    fn spend(room: &mut Option<u64>, bytes: u64, fault: Fault) -> Result<(), Fault> {
        if let Some(left) = room {
            *left = left.checked_sub(bytes).ok_or(fault)?;
        }
        Ok(())
    }

    /// The backup's files, for a restore's plan.
    pub fn backup_listing(&self) -> Listing {
        self.current.as_ref().map_or_else(Listing::default, |t| {
            let stamps = t
                .manifest
                .as_deref()
                .and_then(|text| manifest::parse(text.as_bytes()).ok())
                .map(|m| m.files)
                .unwrap_or_default();
            listing(&t.entries, &BTreeSet::new()).with_stamps(&stamps)
        })
    }
}

impl Walk for MemStore {
    fn home(&self) -> Result<Listing, Fault> {
        Ok(listing(&self.home, &self.tagged))
    }
    fn last(&self) -> Result<Listing, Fault> {
        Ok(self.backup_listing())
    }
}

impl Store for MemStore {
    fn backup(&mut self, command: &BackupCommand) -> Result<(), Fault> {
        self.tick()?;
        match command {
            BackupCommand::Prepare => self.incoming = Some(Tree::default()),
            BackupCommand::Step(step) => {
                let (path, entry) = match step {
                    BackupStep::MakeFolder { path, mode } => (
                        path,
                        Entry {
                            mode: *mode,
                            ..Entry::folder()
                        },
                    ),
                    BackupStep::StoreLink { path, target } => (
                        path,
                        Entry {
                            content: Content::Link(target.clone()),
                            mode: 0o777,
                            mtime: 0,
                            ctime: 0,
                            inode: 0,
                        },
                    ),
                    BackupStep::Link { path, .. } => {
                        let old = self
                            .current
                            .as_ref()
                            .and_then(|t| t.entries.get(path))
                            .cloned()
                            .ok_or(Fault::WriteFailed)?;
                        (path, old)
                    }
                    BackupStep::Copy {
                        path, mode, mtime, ..
                    } => {
                        if self.unreadable.contains(path) {
                            return Err(Fault::Unreadable(path.clone()));
                        }
                        let src = self.home.get(path).ok_or(Fault::Unreadable(path.clone()))?;
                        Self::spend(&mut self.location_room, size_of(src), Fault::LocationFull)?;
                        let mut copy = src.clone();
                        copy.mode = *mode;
                        copy.mtime = mtime.millis();
                        (path, copy)
                    }
                };
                let tree = self.incoming.as_mut().ok_or(Fault::WriteFailed)?;
                tree.entries.insert(path.clone(), entry);
            }
            BackupCommand::WriteManifest { text } => {
                self.incoming.as_mut().ok_or(Fault::WriteFailed)?.manifest = Some(text.clone());
            }
            BackupCommand::Commit => {
                let new = self.incoming.take().ok_or(Fault::WriteFailed)?;
                self.incoming = self.current.replace(new);
            }
            BackupCommand::RemoveOld | BackupCommand::Discard => self.incoming = None,
        }
        Ok(())
    }

    fn restore(&mut self, step: &RestoreStep) -> Result<(), Fault> {
        let from = |s: &MemStore, p: &Path| -> Result<Entry, Fault> {
            s.current
                .as_ref()
                .and_then(|t| t.entries.get(p))
                .cloned()
                .ok_or(Fault::Unreadable(p.clone()))
        };
        match step {
            RestoreStep::Skip { .. } => {}
            RestoreStep::MoveToTrash { path } => {
                let gone: Vec<Path> = self
                    .home
                    .keys()
                    .filter(|k| k.starts_with(path))
                    .cloned()
                    .collect();
                for k in gone {
                    if let Some(e) = self.home.remove(&k) {
                        self.trash.push((k, e));
                    }
                }
            }
            RestoreStep::MakeFolder { path, mode } => {
                if self.home.contains_key(path) {
                    return Err(Fault::WriteFailed);
                }
                self.home.insert(
                    path.clone(),
                    Entry {
                        mode: *mode,
                        ..Entry::folder()
                    },
                );
            }
            RestoreStep::AddLink { path, target } => {
                if self.home.contains_key(path) {
                    return Err(Fault::WriteFailed);
                }
                self.home.insert(
                    path.clone(),
                    Entry {
                        content: Content::Link(target.clone()),
                        mode: 0o777,
                        mtime: 0,
                        ctime: 0,
                        inode: 0,
                    },
                );
            }
            RestoreStep::Add {
                path, mode, mtime, ..
            } => {
                if self.home.contains_key(path) {
                    return Err(Fault::WriteFailed);
                }
                let mut e = from(self, path)?;
                Self::spend(&mut self.home_room, size_of(&e), Fault::HomeFull)?;
                e.mode = *mode;
                e.mtime = Mtime::new(mtime.millis()).millis();
                self.home.insert(path.clone(), e);
            }
        }
        Ok(())
    }
}

/// The size of a file entry, for tests.
pub fn bytes(e: &Entry) -> Size {
    Size::new(size_of(e))
}
