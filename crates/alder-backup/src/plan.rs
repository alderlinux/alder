//! The two plans: what a backup run would do, and what a restore would do. Pure and total: two
//! listings and the rules in, steps out; no filesystem, clock or environment.

use alder_fileops::{Mtime, Path, Size};

use crate::exclude::{Exclusions, Facts, excluded};
use crate::listing::{Listing, Node, NodeKind};
use crate::restore::{Choice, Difference, RestorePreview};
use crate::types::Counts;
use alder_fileops::EntryKind;

/// One effect of a backup run. Every path is relative to Home and names the same place in the
/// source (Home) and in the new tree (`.incoming/Home`). A run reads Home and writes only the new tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BackupStep {
    MakeFolder {
        path: Path,
        mode: u32,
    },
    /// Hard-link the file from the last backup: its size, mtime, ctime, inode and mode are unchanged.
    Link {
        path: Path,
        size: Size,
        ctime: Option<u64>,
        inode: Option<u64>,
    },
    /// Copy the file (temporary name, mode and time, rename), then flush before commit.
    Copy {
        path: Path,
        size: Size,
        mtime: Mtime,
        ctime: Option<u64>,
        inode: Option<u64>,
        mode: u32,
    },
    /// Store a symbolic link as it is; never follow it.
    StoreLink {
        path: Path,
        target: String,
    },
}

impl BackupStep {
    pub fn path(&self) -> &Path {
        match self {
            BackupStep::MakeFolder { path, .. }
            | BackupStep::Link { path, .. }
            | BackupStep::Copy { path, .. }
            | BackupStep::StoreLink { path, .. } => path,
        }
    }
}

/// What a backup run will do, in an order where a folder comes before what is in it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BackupPlan {
    pub steps: Vec<BackupStep>,
    /// Files and bytes left out by the rules.
    pub left_out: Counts,
    /// Sockets, pipes and devices: not backed up.
    pub special: Vec<Path>,
}

fn add(c: &mut Counts, size: Size) {
    c.files = c.files.saturating_add(1);
    c.bytes = c.bytes.checked_add(size).unwrap_or(Size::new(u64::MAX));
}

impl BackupPlan {
    /// The files the run copies, and the files it links.
    pub fn expected(&self) -> (Counts, Counts) {
        let (mut copied, mut linked) = (Counts::default(), Counts::default());
        for s in &self.steps {
            match s {
                BackupStep::Copy { size, .. } => add(&mut copied, *size),
                BackupStep::Link { size, .. } => add(&mut linked, *size),
                BackupStep::MakeFolder { .. } | BackupStep::StoreLink { .. } => {}
            }
        }
        (copied, linked)
    }

    /// The bytes the location must have room for: what is copied, not what is linked.
    pub fn bytes_to_copy(&self) -> Size {
        self.expected().0.bytes
    }
}

fn entry_kind(kind: &NodeKind) -> EntryKind {
    match kind {
        NodeKind::Folder => EntryKind::Folder,
        NodeKind::Link(_) => EntryKind::Link,
        NodeKind::File | NodeKind::Special => EntryKind::File,
    }
}

/// Plans a backup of `home` against `last`, the listing of the previous backup's `Home/` (empty
/// for a first run). Left-out entries and special files have no step (HB1); a file whose size,
/// time and mode match the last backup's is linked, not copied (HB6); anything else is copied.
pub fn backup(home: &Listing, last: &Listing, exclusions: &Exclusions) -> BackupPlan {
    let mut plan = BackupPlan::default();
    let mut tagged: Vec<&Path> = Vec::new();
    for node in home.nodes() {
        let in_tagged_cache = tagged.iter().any(|t| node.path.starts_with(t));
        if node.cache_tag && node.kind == NodeKind::Folder {
            tagged.push(&node.path);
        }
        let facts = Facts {
            kind: entry_kind(&node.kind),
            in_tagged_cache: in_tagged_cache || (node.cache_tag && node.kind == NodeKind::Folder),
        };
        if excluded(exclusions, &node.path, &facts).is_some() {
            if node.kind == NodeKind::File {
                add(&mut plan.left_out, node.size);
            }
            continue;
        }
        let path = node.path.clone();
        match &node.kind {
            NodeKind::Special => plan.special.push(path),
            NodeKind::Folder => plan.steps.push(BackupStep::MakeFolder {
                path,
                mode: node.mode,
            }),
            NodeKind::Link(target) => plan.steps.push(BackupStep::StoreLink {
                path,
                target: target.clone(),
            }),
            NodeKind::File => plan.steps.push(if unchanged(node, last.get(&node.path)) {
                BackupStep::Link {
                    path,
                    size: node.size,
                    ctime: node.ctime,
                    inode: node.inode,
                }
            } else {
                BackupStep::Copy {
                    path,
                    size: node.size,
                    mtime: node.mtime,
                    ctime: node.ctime,
                    inode: node.inode,
                    mode: node.mode,
                }
            }),
        }
    }
    plan
}

fn unchanged(now: &Node, before: Option<&Node>) -> bool {
    before.is_some_and(|b| {
        b.kind == NodeKind::File
            && b.size == now.size
            && b.mtime == now.mtime
            && b.mode == now.mode
            && b.ctime.is_some()
            && b.inode.is_some()
            && b.ctime == now.ctime
            && b.inode == now.inode
    })
}

/// How an entry of a backup compares with the entry at the same path in Home.
pub fn difference(backup: &Node, home: Option<&Node>) -> Difference {
    let Some(h) = home else {
        return Difference::New;
    };
    let same = match (&backup.kind, &h.kind) {
        (NodeKind::Folder, NodeKind::Folder) => true,
        (NodeKind::Link(a), NodeKind::Link(b)) => a == b,
        (NodeKind::File, NodeKind::File) => backup.size == h.size && backup.mtime == h.mtime,
        _ => false,
    };
    if same {
        Difference::Identical
    } else {
        Difference::Differs
    }
}

/// Why a file is not added by a restore.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkipWhy {
    Identical,
    /// It differs and the choice was to keep the file here.
    Kept,
}

/// One effect of a restore. There is no step that removes anything.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RestoreStep {
    MakeFolder {
        path: Path,
        mode: u32,
    },
    /// Copy the file from the backup (a new file, or one just moved to the Trash).
    Add {
        path: Path,
        size: Size,
        mtime: Mtime,
        mode: u32,
    },
    AddLink {
        path: Path,
        target: String,
    },
    /// Nothing is written.
    Skip {
        path: Path,
        /// The size, for a file; `None` for anything else.
        size: Option<Size>,
        why: SkipWhy,
    },
    /// Move what is in Home at `path` to the Trash. Always directly before the `Add`,
    /// `AddLink` or `MakeFolder` that takes its place.
    MoveToTrash {
        path: Path,
    },
}

impl RestoreStep {
    pub fn path(&self) -> &Path {
        match self {
            RestoreStep::MakeFolder { path, .. }
            | RestoreStep::Add { path, .. }
            | RestoreStep::AddLink { path, .. }
            | RestoreStep::Skip { path, .. }
            | RestoreStep::MoveToTrash { path } => path,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RestorePlan {
    pub steps: Vec<RestoreStep>,
}

/// A restore that differs somewhere needs the dialog's answer first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NeedsChoice;

impl std::fmt::Display for NeedsChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("files differ: a choice is required")
    }
}

impl std::error::Error for NeedsChoice {}

/// What a restore would do, in counts. The grove lists are the caller's to fill in.
pub fn preview(backup: &Listing, home: &Listing) -> RestorePreview {
    let mut p = RestorePreview::default();
    let mut blocked: Option<&Path> = None;
    for node in backup.nodes() {
        if blocked.is_some_and(|b| node.path.starts_with(b)) || node.kind == NodeKind::Special {
            continue;
        }
        let d = difference(node, home.get(&node.path));
        let counts = match d {
            Difference::New => &mut p.new,
            Difference::Identical => &mut p.identical,
            Difference::Differs => &mut p.differs,
        };
        if node.kind != NodeKind::Folder {
            add(counts, node.size);
        } else if d == Difference::Differs {
            blocked = Some(&node.path);
            add(counts, Size::new(0));
        }
    }
    p
}

/// Plans a restore of `backup` into `home`. With files that differ and no choice it is
/// refused with [`NeedsChoice`]. A path in Home is written only under `UseBackup`, directly after
/// moving what is there to the Trash (HB2); nothing is removed.
pub fn restore(
    backup: &Listing,
    home: &Listing,
    choice: Option<Choice>,
) -> Result<RestorePlan, NeedsChoice> {
    let mut steps = Vec::new();
    let mut kept: Option<&Path> = None;
    for node in backup.nodes() {
        if node.kind == NodeKind::Special {
            continue;
        }
        if kept.is_some_and(|k| node.path.starts_with(k)) {
            steps.push(RestoreStep::Skip {
                path: node.path.clone(),
                size: file_size(node),
                why: SkipWhy::Kept,
            });
            continue;
        }
        let path = node.path.clone();
        match difference(node, home.get(&node.path)) {
            Difference::Identical => steps.push(RestoreStep::Skip {
                path,
                size: file_size(node),
                why: SkipWhy::Identical,
            }),
            Difference::New => steps.push(write(node)),
            Difference::Differs => match choice {
                None => return Err(NeedsChoice),
                Some(c) if c.uses_backup() => {
                    steps.push(RestoreStep::MoveToTrash { path });
                    steps.push(write(node));
                }
                Some(_) => {
                    kept = Some(&node.path);
                    steps.push(RestoreStep::Skip {
                        path,
                        size: file_size(node),
                        why: SkipWhy::Kept,
                    });
                }
            },
        }
    }
    Ok(RestorePlan { steps })
}

fn write(node: &Node) -> RestoreStep {
    let path = node.path.clone();
    match &node.kind {
        NodeKind::Folder | NodeKind::Special => RestoreStep::MakeFolder {
            path,
            mode: node.mode,
        },
        NodeKind::Link(target) => RestoreStep::AddLink {
            path,
            target: target.clone(),
        },
        NodeKind::File => RestoreStep::Add {
            path,
            size: node.size,
            mtime: node.mtime,
            mode: node.mode,
        },
    }
}

fn file_size(node: &Node) -> Option<Size> {
    (node.kind == NodeKind::File).then_some(node.size)
}
