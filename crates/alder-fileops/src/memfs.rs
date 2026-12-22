//! `MemFs`: an in-memory implementation of [`Tree`], [`Trash`] and [`Volumes`].
//!
//! Built from a literal description ([`MemFs::build`]), driven through the ports, and able to
//! fail on demand, so a model's test or an app fixture is a few lines and a protocol can be cut
//! after every effect.
//!
//! Time is logical: every effect advances the filesystem's own clock by one millisecond, so a
//! write gets a modification time later than the one before, with no real clock involved.
//!
//! ```
//! use alder_fileops::{MemFs, FileSpec, Path, Tree, Trash};
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let mut fs = MemFs::build()
//!     .file("/home/me/notes.txt", FileSpec::text("hello"))
//!     .folder("/home/me/Pictures")
//!     .finish()?;
//! let item = fs.trash(&Path::parse("/home/me/notes.txt")?)?;
//! assert_eq!(fs.count()?, 1);
//! fs.restore(item.id)?;
//! assert_eq!(fs.read(&Path::parse("/home/me/notes.txt")?)?, b"hello");
//! # Ok(()) }
//! ```

use std::collections::BTreeMap;
use std::fmt;

use alder_fileops_kernel::DeletePermit;
use groves_core::kernel::GroveName;

use alder_apps::MimeType;

use crate::details::{Cancel, Details, Measured, Permissions, Properties};
use crate::trash::{ExpiryPermit, TrashPlace};
use crate::watch::{Change, Publisher, Subscription, Watch};
use crate::{
    Comparison, ContentHash, Devices, Entry, EntryId, EntryKind, FsError, Mtime, Name, Path,
    PathError, RenameMode, Size, Stamp, Trash, TrashId, TrashItem, Tree, Volume, VolumeId, Volumes,
    WriteMode,
};

mod copy;
mod devs;
mod net;

use devs::DeviceRec;
pub use devs::DeviceSpec;
use net::Net;
pub use net::ServerSpec;

#[derive(Clone, Debug)]
enum Content {
    Data(Vec<u8>),
    /// `len` bytes all equal to `fill`: a large file in a fixture that costs nothing to hold.
    Sparse {
        len: u64,
        fill: u8,
    },
}

impl Content {
    fn len(&self) -> Size {
        match self {
            Content::Data(d) => Size::new(u64::try_from(d.len()).unwrap_or(u64::MAX)),
            Content::Sparse { len, .. } => Size::new(*len),
        }
    }

    fn bytes(&self) -> Box<dyn Iterator<Item = u8> + '_> {
        match self {
            Content::Data(d) => Box::new(d.iter().copied()),
            Content::Sparse { len, fill } => {
                let fill = *fill;
                Box::new((0..*len).map(move |_| fill))
            }
        }
    }

    fn hash(&self) -> ContentHash {
        ContentHash::of(self.bytes())
    }

    fn same_bytes(&self, other: &Content) -> bool {
        if self.len() != other.len() {
            return false;
        }
        match (self, other) {
            (Content::Data(a), Content::Data(b)) => a == b,
            _ => self.bytes().eq(other.bytes()),
        }
    }

    fn to_vec(&self) -> Result<Vec<u8>, FsError> {
        match self {
            Content::Data(d) => Ok(d.clone()),
            Content::Sparse { len, fill } => {
                let n = usize::try_from(*len).ok().ok_or(FsError::Io)?;
                Ok(vec![*fill; n])
            }
        }
    }
}

/// What an entry has besides its bytes: who owns it and how, and the times a filesystem may keep.
#[derive(Clone, Debug)]
struct Meta {
    owner: String,
    group: String,
    /// The real mode bits: the adapter's octal, which never leaves this module.
    mode: u32,
    created: Option<Mtime>,
    opened: Option<Mtime>,
    /// A place nothing can be created in whatever the mode says (a phone, an archive).
    read_only: bool,
    mime: Option<MimeType>,
}

impl Meta {
    fn new(kind: EntryKind, created: Mtime) -> Meta {
        Meta {
            owner: PERSON.to_owned(),
            group: PERSON.to_owned(),
            mode: if kind == EntryKind::Folder {
                0o755
            } else {
                0o644
            },
            created: Some(created),
            opened: None,
            read_only: false,
            mime: None,
        }
    }
}

/// The person asking, as far as ownership goes.
const PERSON: &str = "me";

#[derive(Clone, Debug)]
struct Node {
    id: EntryId,
    kind: EntryKind,
    content: Content,
    mtime: Mtime,
    meta: Meta,
}

impl Node {
    fn size(&self) -> Size {
        match self.kind {
            EntryKind::File => self.content.len(),
            EntryKind::Folder | EntryKind::Link => Size::new(0),
        }
    }

    fn stamp(&self, with_hash: bool) -> Stamp {
        let hash = match (self.kind, with_hash) {
            (EntryKind::File, true) => Some(self.content.hash()),
            _ => None,
        };
        Stamp {
            id: self.id,
            size: self.size(),
            mtime: self.mtime,
            hash,
        }
    }

    fn entry(&self, name: Name) -> Entry {
        Entry {
            name,
            kind: self.kind,
            size: self.size(),
            mtime: self.mtime,
            stamp: self.stamp(false),
        }
    }
}

#[derive(Clone, Debug)]
struct VolumeRec {
    id: VolumeId,
    label: Name,
    mount: Path,
    total: Size,
    ejectable: bool,
    has_trash: bool,
    busy: bool,
}

#[derive(Clone, Debug)]
struct TrashRec {
    original: Path,
    place: TrashPlace,
    deleted: Mtime,
    /// The trashed subtree, paths relative to `original` (the first is `original` itself).
    nodes: Vec<(Path, Node)>,
}

#[derive(Clone, Debug)]
enum Fault {
    None,
    /// The next effect after `after` applied ones fails once with `error`, applying nothing.
    Once {
        after: u32,
        error: FsError,
    },
    /// Every effect after `after` applied ones fails with `Interrupted`, applying nothing.
    Cut {
        after: u32,
    },
}

/// The in-memory filesystem. See the [module](self) documentation.
#[derive(Clone, Debug)]
pub struct MemFs {
    nodes: BTreeMap<Path, Node>,
    volumes: Vec<VolumeRec>,
    trash: BTreeMap<TrashId, TrashRec>,
    next_entry: u64,
    next_trash: u64,
    next_volume: u64,
    clock: Mtime,
    applied: u32,
    fault: Fault,
    watchers: Vec<(Path, Publisher)>,
    /// The folder holding every grove's home (`~/Groves`), if the fixture has groves.
    groves: Option<Path>,
    devices: Vec<DeviceRec>,
    next_device: u64,
    device_feeds: Vec<crate::events::Sender<crate::DeviceEvent>>,
    /// Paths below a device's mount written and not yet synced.
    unsynced: std::collections::BTreeSet<Path>,
    /// Files and folders created below a device's mount that a power cut would lose: they stay
    /// until `sync` names them (which also makes their containing folders durable).
    volatile: std::collections::BTreeSet<Path>,
    net: Net,
    /// The most bytes any copy held at once (see [`MemFs::largest_copy_chunk`]).
    largest_chunk: u64,
}

impl Default for MemFs {
    fn default() -> Self {
        MemFs {
            nodes: BTreeMap::new(),
            volumes: Vec::new(),
            trash: BTreeMap::new(),
            next_entry: 1,
            next_trash: 1,
            next_volume: 1,
            clock: Mtime::new(1_000),
            applied: 0,
            fault: Fault::None,
            watchers: Vec::new(),
            groves: None,
            devices: Vec::new(),
            next_device: 1,
            device_feeds: Vec::new(),
            unsynced: std::collections::BTreeSet::new(),
            volatile: std::collections::BTreeSet::new(),
            net: Net::default(),
            largest_chunk: 0,
        }
    }
}

impl MemFs {
    /// An empty filesystem: just the root.
    pub fn new() -> MemFs {
        MemFs::default()
    }

    /// Starts a literal description.
    pub fn build() -> MemFsBuilder {
        MemFsBuilder {
            fs: MemFs::new(),
            error: None,
        }
    }

    /// How many effects (writes, renames, removals, trashings, restorations, folder creations,
    /// syncs, ejections) have been applied. A call that failed applied nothing and is not
    /// counted.
    pub fn effects_applied(&self) -> u32 {
        self.applied
    }

    /// The filesystem's logical clock: the time the next effect will carry, less one.
    pub fn clock(&self) -> Mtime {
        self.clock
    }

    /// The exact mode bits of the entry at `path` (permissions and set-id bits), for tests that
    /// state what a write keeps. `None` if nothing is there.
    pub fn mode_of(&self, path: &Path) -> Option<u32> {
        self.nodes.get(path).map(|n| n.meta.mode)
    }

    pub fn set_clock(&mut self, now: Mtime) {
        self.clock = now;
    }

    /// Makes the first effect after `after` applied ones fail once with `error`, applying
    /// nothing; later effects succeed. `fail_after(0, ..)` fails the very next effect.
    pub fn fail_after(&mut self, after: u32, error: FsError) {
        self.fault = Fault::Once { after, error };
    }

    /// Cuts the filesystem off after `after` applied effects, as a power cut or a pulled cable
    /// would: that effect and every later one fails with [`FsError::Interrupted`] and applies
    /// nothing. Reads keep working, which is what "start again and look" needs.
    pub fn cut_after(&mut self, after: u32) {
        self.fault = Fault::Cut { after };
    }

    /// Removes any injected failure (the "reboot").
    pub fn clear_fault(&mut self) {
        self.fault = Fault::None;
    }

    /// Tells every live subscription the change concerns; forgets the dropped ones.
    fn announce(&mut self, change: Change) {
        self.watchers
            .retain(|(place, publisher)| !change.concerns(place) || publisher.send(change.clone()));
    }

    /// Runs one effect as "another program": it cannot be failed or counted by the injected
    /// faults, and it announces its changes like any other.
    fn as_another_program<R>(&mut self, f: impl FnOnce(&mut MemFs) -> R) -> R {
        let fault = std::mem::replace(&mut self.fault, Fault::None);
        let applied = self.applied;
        let result = f(self);
        self.fault = fault;
        self.applied = applied;
        result
    }

    /// Another program writes `data` to `path` (creating or replacing the file), as a user
    /// editing it elsewhere would. Announces [`Change::Appeared`] or [`Change::Changed`].
    pub fn outside_write(&mut self, path: &Path, data: &[u8]) -> Result<Stamp, FsError> {
        self.as_another_program(|fs| fs.write(path, data, WriteMode::Overwrite))
    }

    /// Another program removes a file or an empty folder.
    pub fn outside_remove(&mut self, path: &Path) -> Result<(), FsError> {
        self.as_another_program(|fs| fs.remove(path))
    }

    /// Another program renames `from` to `to`, replacing a file there.
    pub fn outside_rename(&mut self, from: &Path, to: &Path) -> Result<Stamp, FsError> {
        self.as_another_program(|fs| fs.rename(from, to, RenameMode::ReplaceFile))
    }

    fn fresh_id(&mut self) -> Result<EntryId, FsError> {
        let id = self.next_entry;
        self.next_entry = id.checked_add(1).ok_or(FsError::Io)?;
        Ok(EntryId::new(id))
    }

    /// Called after validation and before an effect is applied.
    fn begin_effect(&mut self) -> Result<(), FsError> {
        let fail = match &self.fault {
            Fault::None => None,
            Fault::Once { after, error } if *after == self.applied => Some(error.clone()),
            Fault::Once { .. } => None,
            Fault::Cut { after } if self.applied >= *after => Some(FsError::Interrupted),
            Fault::Cut { .. } => None,
        };
        if let Some(error) = fail {
            if matches!(self.fault, Fault::Once { .. }) {
                self.fault = Fault::None;
            }
            return Err(error);
        }
        self.applied = self.applied.saturating_add(1);
        self.clock = self.clock.next();
        Ok(())
    }

    fn is_folder(&self, path: &Path) -> bool {
        path.is_root()
            || self
                .nodes
                .get(path)
                .is_some_and(|n| n.kind == EntryKind::Folder)
    }

    /// The parent of `path` must be an existing folder.
    fn check_parent(&self, path: &Path) -> Result<(), FsError> {
        let Some(parent) = path.parent() else {
            return Err(FsError::IsRoot);
        };
        if self.is_folder(&parent) {
            Ok(())
        } else if self.nodes.contains_key(&parent) {
            Err(FsError::NotAFolder(parent))
        } else {
            Err(FsError::NotFound(parent))
        }
    }

    fn node(&self, path: &Path) -> Result<&Node, FsError> {
        self.nodes
            .get(path)
            .ok_or_else(|| FsError::NotFound(path.clone()))
    }

    fn file(&self, path: &Path) -> Result<&Node, FsError> {
        let node = self.node(path)?;
        if node.kind == EntryKind::File {
            Ok(node)
        } else {
            Err(FsError::NotAFile(path.clone()))
        }
    }

    /// `path` and everything below it, in path order.
    fn subtree(&self, path: &Path) -> Vec<(Path, Node)> {
        self.nodes
            .range(path.clone()..)
            .take_while(|(p, _)| p.starts_with(path))
            .map(|(p, n)| (p.clone(), n.clone()))
            .collect()
    }

    fn has_children(&self, path: &Path) -> bool {
        self.nodes
            .range(path.clone()..)
            .nth(1)
            .is_some_and(|(p, _)| p.is_below(path))
    }

    /// Whose Trash an item that was at `path` goes to: the drive holding it, else the grove
    /// whose home is above it, else this computer.
    fn trash_place(&self, path: &Path) -> TrashPlace {
        if let Some(label) = self.volume_rec(path).map(|v| v.label.clone()) {
            return TrashPlace::Drive(label);
        }
        if let Some(root) = &self.groves
            && path.is_below(root)
            && let Some(name) = path.names().get(root.names().len())
            && let Ok(grove) = GroveName::parse(name.as_str())
        {
            return TrashPlace::Grove(grove);
        }
        TrashPlace::Computer
    }

    fn volume_rec(&self, path: &Path) -> Option<&VolumeRec> {
        self.volumes
            .iter()
            .filter(|v| path.starts_with(&v.mount))
            .max_by_key(|v| v.mount.names().len())
    }

    fn used_under(&self, mount: &Path) -> Size {
        self.nodes
            .range(mount.clone()..)
            .take_while(|(p, _)| p.starts_with(mount))
            .fold(Size::new(0), |acc, (_, n)| {
                acc.checked_add(n.size()).unwrap_or(Size::new(u64::MAX))
            })
    }

    fn volume_view(&self, rec: &VolumeRec) -> Volume {
        Volume {
            id: rec.id,
            label: rec.label.clone(),
            mount: rec.mount.clone(),
            total: rec.total,
            free: rec.total.saturating_sub(self.used_under(&rec.mount)),
            ejectable: rec.ejectable,
        }
    }

    fn name_of(path: &Path) -> Result<Name, FsError> {
        path.name().cloned().ok_or(FsError::IsRoot)
    }
}

impl Tree for MemFs {
    fn list(&self, dir: &Path) -> Result<Vec<Entry>, FsError> {
        self.guard(dir)?;
        if !self.is_folder(dir) {
            return Err(if self.nodes.contains_key(dir) {
                FsError::NotAFolder(dir.clone())
            } else {
                FsError::NotFound(dir.clone())
            });
        }
        let depth = dir.names().len().saturating_add(1);
        let mut out = Vec::new();
        for (path, node) in self
            .nodes
            .range(dir.clone()..)
            .take_while(|(p, _)| p.starts_with(dir))
        {
            if path.names().len() == depth {
                out.push(node.entry(Self::name_of(path)?));
            }
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }

    fn stat(&self, path: &Path) -> Result<Entry, FsError> {
        self.guard(path)?;
        let name = Self::name_of(path)?;
        Ok(self.node(path)?.entry(name))
    }

    fn read(&self, path: &Path) -> Result<Vec<u8>, FsError> {
        self.guard(path)?;
        self.file(path)?.content.to_vec()
    }

    fn create_folder(&mut self, path: &Path) -> Result<Entry, FsError> {
        self.guard(path)?;
        self.check_parent(path)?;
        if self.nodes.contains_key(path) {
            return Err(FsError::Exists(path.clone()));
        }
        let name = Self::name_of(path)?;
        let id = self.fresh_id()?;
        self.begin_effect()?;
        let node = Node {
            id,
            kind: EntryKind::Folder,
            content: Content::Data(Vec::new()),
            mtime: self.clock,
            meta: Meta::new(EntryKind::Folder, self.clock),
        };
        let entry = node.entry(name);
        self.nodes.insert(path.clone(), node);
        self.note_volatile(path);
        self.announce(Change::Appeared {
            path: path.clone(),
            stamp: entry.stamp,
        });
        Ok(entry)
    }

    fn write(&mut self, path: &Path, data: &[u8], mode: WriteMode) -> Result<Stamp, FsError> {
        self.guard(path)?;
        self.check_parent(path)?;
        let new_len = Size::new(u64::try_from(data.len()).ok().ok_or(FsError::Io)?);
        let (old_len, existing) = match self.nodes.get(path) {
            None => (Size::new(0), None),
            Some(_) if mode == WriteMode::CreateNew => {
                return Err(FsError::Exists(path.clone()));
            }
            Some(n) if n.kind == EntryKind::File => (n.size(), Some(n.id)),
            Some(_) => return Err(FsError::NotAFile(path.clone())),
        };
        if let Some(vol) = self.volume_rec(path) {
            let free = self.volume_view(vol).free;
            if free < new_len.saturating_sub(old_len) {
                return Err(FsError::NoSpace(path.clone()));
            }
        }
        let id = match existing {
            Some(id) => id,
            None => self.fresh_id()?,
        };
        self.begin_effect()?;
        // Rewriting a file keeps who owns it and how; only a new file gets the defaults.
        let meta = self
            .nodes
            .get(path)
            .map(|n| n.meta.clone())
            .unwrap_or_else(|| Meta::new(EntryKind::File, self.clock));
        let node = Node {
            id,
            kind: EntryKind::File,
            content: Content::Data(data.to_vec()),
            mtime: self.clock,
            meta,
        };
        let stamp = node.stamp(true);
        self.nodes.insert(path.clone(), node);
        self.note_unsynced(path);
        if existing.is_none() {
            self.note_volatile(path);
        }
        let path = path.clone();
        self.announce(if existing.is_some() {
            Change::Changed { path, stamp }
        } else {
            Change::Appeared { path, stamp }
        });
        Ok(stamp)
    }

    fn create_like(&mut self, path: &Path, data: &[u8], like: &Path) -> Result<Stamp, FsError> {
        self.guard(path)?;
        self.guard(like)?;
        let model = self.file(like)?.meta.clone();
        // The file is made private and given the model's mode in one effect: there is no
        // state in which it holds bytes and is wider than the model.
        let stamp = self.write(path, data, WriteMode::CreateNew)?;
        if let Some(node) = self.nodes.get_mut(path) {
            node.meta.mode = model.mode;
            node.meta.group = model.group;
            node.meta.mime = model.mime;
        }
        Ok(stamp)
    }

    fn copy(
        &mut self,
        from: &Path,
        to: &Path,
        replace: bool,
        progress: &mut dyn FnMut(Size) -> bool,
    ) -> Result<Stamp, FsError> {
        self.copy_streaming(from, to, replace, progress)
    }

    fn sync(&mut self, path: &Path) -> Result<(), FsError> {
        self.guard(path)?;
        if !path.is_root() {
            self.node(path)?;
        }
        self.begin_effect()?;
        self.unsynced.remove(path);
        // The file and the folders that hold it: what `fsync` of both makes durable.
        self.volatile.remove(path);
        let mut up = path.parent();
        while let Some(dir) = up {
            self.volatile.remove(&dir);
            up = dir.parent();
        }
        Ok(())
    }

    fn rename(&mut self, from: &Path, to: &Path, mode: RenameMode) -> Result<Stamp, FsError> {
        self.guard(from)?;
        self.guard(to)?;
        if from.is_root() || to.is_root() {
            return Err(FsError::IsRoot);
        }
        let source = self.node(from)?.clone();
        if from == to {
            return Ok(source.stamp(false));
        }
        if source.kind == EntryKind::Folder && to.starts_with(from) {
            return Err(FsError::IntoItself(from.clone()));
        }
        self.check_parent(to)?;
        if let Some(target) = self.nodes.get(to) {
            match mode {
                RenameMode::NoReplace => return Err(FsError::Exists(to.clone())),
                RenameMode::ReplaceFile => {
                    if source.kind == EntryKind::Folder {
                        return Err(FsError::Exists(to.clone()));
                    }
                    if target.kind == EntryKind::Folder {
                        return Err(FsError::NotAFile(to.clone()));
                    }
                }
            }
        }
        self.begin_effect()?;
        let moved = self.subtree(from);
        for (path, _) in &moved {
            self.nodes.remove(path);
        }
        self.nodes.remove(to);
        for (path, node) in moved {
            if let Some(dest) = path.rebase(from, to) {
                self.nodes.insert(dest, node);
            }
        }
        // An unsynced write moves with its file; one that was replaced is gone.
        self.unsynced.retain(|p| !p.starts_with(to));
        let carried: Vec<Path> = self
            .unsynced
            .iter()
            .filter(|p| p.starts_with(from))
            .cloned()
            .collect();
        for path in carried {
            self.unsynced.remove(&path);
            if let Some(dest) = path.rebase(from, to) {
                self.note_unsynced(&dest);
            }
        }
        self.announce(Change::Renamed {
            from: from.clone(),
            to: to.clone(),
        });
        Ok(source.stamp(false))
    }

    fn remove(&mut self, path: &Path) -> Result<(), FsError> {
        self.guard(path)?;
        if path.is_root() {
            return Err(FsError::IsRoot);
        }
        let node = self.node(path)?;
        if node.kind == EntryKind::Folder && self.has_children(path) {
            return Err(FsError::NotEmpty(path.clone()));
        }
        self.begin_effect()?;
        self.nodes.remove(path);
        self.unsynced.remove(path);
        self.announce(Change::Gone { path: path.clone() });
        Ok(())
    }

    fn compare(&self, a: &Path, b: &Path) -> Result<Comparison, FsError> {
        self.guard(a)?;
        self.guard(b)?;
        let left = self.file(a)?;
        let right = self.file(b)?;
        Ok(if left.content.same_bytes(&right.content) {
            Comparison::Identical
        } else {
            Comparison::Different
        })
    }
}

impl Trash for MemFs {
    fn trash(&mut self, path: &Path) -> Result<TrashItem, FsError> {
        if path.is_root() {
            return Err(FsError::IsRoot);
        }
        let node = self.node(path)?.clone();
        if self.volume_rec(path).is_some_and(|v| !v.has_trash) {
            return Err(FsError::NoTrash(path.clone()));
        }
        let place = self.trash_place(path);
        let id = TrashId::new(self.next_trash);
        let next = self.next_trash.checked_add(1).ok_or(FsError::Io)?;
        self.begin_effect()?;
        self.next_trash = next;
        let nodes = self.subtree(path);
        for (p, _) in &nodes {
            self.nodes.remove(p);
        }
        self.announce(Change::Gone { path: path.clone() });
        let item = TrashItem {
            id,
            original: path.clone(),
            kind: node.kind,
            size: node.size(),
            deleted: self.clock,
            place: place.clone(),
        };
        self.trash.insert(
            id,
            TrashRec {
                original: path.clone(),
                place,
                deleted: self.clock,
                nodes,
            },
        );
        Ok(item)
    }

    fn restore(&mut self, id: TrashId) -> Result<Path, FsError> {
        let rec = self.trash.get(&id).ok_or(FsError::NotInTrash(id))?;
        let original = rec.original.clone();
        self.check_parent(&original)?;
        if self.nodes.contains_key(&original) {
            return Err(FsError::Exists(original));
        }
        self.begin_effect()?;
        if let Some(rec) = self.trash.remove(&id) {
            for (path, node) in rec.nodes {
                self.nodes.insert(path, node);
            }
        }
        if let Some(node) = self.nodes.get(&original) {
            let stamp = node.stamp(false);
            self.announce(Change::Appeared {
                path: original.clone(),
                stamp,
            });
        }
        Ok(original)
    }

    fn items(&self) -> Result<Vec<TrashItem>, FsError> {
        Ok(self
            .trash
            .iter()
            .filter_map(|(id, rec)| {
                let (_, root) = rec.nodes.first()?;
                Some(TrashItem {
                    id: *id,
                    original: rec.original.clone(),
                    kind: root.kind,
                    size: root.size(),
                    deleted: rec.deleted,
                    place: rec.place.clone(),
                })
            })
            .collect())
    }

    fn count(&self) -> Result<usize, FsError> {
        Ok(self.trash.len())
    }

    fn restore_to(&mut self, id: TrashId, folder: &Path) -> Result<Path, FsError> {
        let rec = self.trash.get(&id).ok_or(FsError::NotInTrash(id))?;
        let original = rec.original.clone();
        let name = Self::name_of(&original)?;
        let target = folder.join(&name);
        self.check_parent(&target)?;
        if self.nodes.contains_key(&target) {
            return Err(FsError::Exists(target));
        }
        self.begin_effect()?;
        if let Some(rec) = self.trash.remove(&id) {
            for (path, node) in rec.nodes {
                if let Some(moved) = path.rebase(&original, &target) {
                    self.nodes.insert(moved, node);
                }
            }
        }
        if let Some(node) = self.nodes.get(&target) {
            let stamp = node.stamp(false);
            self.announce(Change::Appeared {
                path: target.clone(),
                stamp,
            });
        }
        Ok(target)
    }

    fn purge(&mut self, id: TrashId, _permit: DeletePermit) -> Result<(), FsError> {
        if !self.trash.contains_key(&id) {
            return Err(FsError::NotInTrash(id));
        }
        self.begin_effect()?;
        self.trash.remove(&id);
        Ok(())
    }

    fn empty(&mut self, _permit: DeletePermit) -> Result<(), FsError> {
        let ids: Vec<TrashId> = self.trash.keys().copied().collect();
        for id in ids {
            self.begin_effect()?;
            self.trash.remove(&id);
        }
        Ok(())
    }

    fn purge_expired(&mut self, permit: ExpiryPermit) -> Result<(), FsError> {
        let id = permit.id();
        if !self.trash.contains_key(&id) {
            return Err(FsError::NotInTrash(id));
        }
        self.begin_effect()?;
        self.trash.remove(&id);
        Ok(())
    }
}

/// The type a fixture file has by its extension, when the builder does not say.
fn guess_mime(name: &Name, kind: EntryKind) -> Option<MimeType> {
    let text = match kind {
        EntryKind::Folder => "inode/directory",
        EntryKind::Link => "inode/symlink",
        EntryKind::File => match name.as_str().rsplit_once('.').map(|(_, e)| e) {
            Some("txt") => "text/plain",
            Some("md") => "text/markdown",
            Some("rs") => "text/rust",
            Some("png") => "image/png",
            Some("jpg" | "jpeg") => "image/jpeg",
            Some("pdf") => "application/pdf",
            _ => "application/octet-stream",
        },
    };
    MimeType::parse(text).ok()
}

impl Properties for MemFs {
    fn details(&self, path: &Path) -> Result<Details, FsError> {
        let name = Self::name_of(path)?;
        let node = self.node(path)?;
        let is_folder = node.kind == EntryKind::Folder;
        let items = is_folder.then(|| {
            let n = self
                .nodes
                .keys()
                .filter(|p| p.parent().as_ref() == Some(path))
                .count();
            u64::try_from(n).unwrap_or(u64::MAX)
        });
        Ok(Details {
            mime: node
                .meta
                .mime
                .clone()
                .or_else(|| guess_mime(&name, node.kind))
                .ok_or(FsError::Io)?,
            size: node.size(),
            items,
            modified: Some(node.mtime),
            created: node.meta.created,
            opened: node.meta.opened,
            owner: node.meta.owner.clone(),
            group: node.meta.group.clone(),
            owned_by_me: node.meta.owner == PERSON,
            permissions: Permissions::from_mode(node.meta.mode, is_folder),
        })
    }

    fn set_permissions(&mut self, path: &Path, permissions: &Permissions) -> Result<(), FsError> {
        Self::name_of(path)?;
        let node = self.node(path)?;
        if node.meta.owner != PERSON {
            return Err(FsError::PermissionDenied(path.clone()));
        }
        let is_folder = node.kind == EntryKind::Folder;
        let mode = permissions.apply_to(node.meta.mode, is_folder);
        if mode == node.meta.mode {
            return Ok(());
        }
        self.begin_effect()?;
        if let Some(node) = self.nodes.get_mut(path) {
            node.meta.mode = mode;
        }
        Ok(())
    }

    fn can_write(&self, folder: &Path) -> Result<bool, FsError> {
        if !self.is_folder(folder) {
            return Err(if self.nodes.contains_key(folder) {
                FsError::NotAFolder(folder.clone())
            } else {
                FsError::NotFound(folder.clone())
            });
        }
        let Some(node) = self.nodes.get(folder) else {
            // The root: always a folder, writable unless a fixture says otherwise.
            return Ok(true);
        };
        let class = if node.meta.owner == PERSON { 6 } else { 0 };
        let allowed = (node.meta.mode >> class) & 0o2 != 0;
        Ok(allowed && !node.meta.read_only)
    }

    fn measure(
        &self,
        folder: &Path,
        cancel: &Cancel,
        progress: &mut dyn FnMut(Measured),
    ) -> Result<Measured, FsError> {
        if !self.is_folder(folder) {
            return Err(if self.nodes.contains_key(folder) {
                FsError::NotAFolder(folder.clone())
            } else {
                FsError::NotFound(folder.clone())
            });
        }
        let mut total = Measured::default();
        for (_, node) in self
            .nodes
            .range(folder.clone()..)
            .take_while(|(p, _)| p.starts_with(folder))
            .filter(|(p, _)| p.is_below(folder))
        {
            if cancel.is_cancelled() {
                return Err(FsError::Interrupted);
            }
            total.items = total.items.saturating_add(1);
            total.bytes = total
                .bytes
                .checked_add(node.size())
                .unwrap_or(Size::new(u64::MAX));
            progress(total);
        }
        if total.items == 0 {
            progress(total);
        }
        Ok(total)
    }
}

impl Volumes for MemFs {
    fn volumes(&self) -> Result<Vec<Volume>, FsError> {
        let mut out: Vec<Volume> = self.volumes.iter().map(|v| self.volume_view(v)).collect();
        out.sort_by_key(|v| v.id);
        Ok(out)
    }

    fn eject(&mut self, id: VolumeId) -> Result<(), FsError> {
        if let Some(device) = self.device_of_volume(id) {
            return Devices::eject(self, device).map_err(|e| {
                if matches!(e, FsError::DeviceBusy(_)) {
                    FsError::Busy(id)
                } else {
                    e
                }
            });
        }
        let rec = self
            .volumes
            .iter()
            .find(|v| v.id == id)
            .ok_or(FsError::NoSuchVolume(id))?;
        if !rec.ejectable {
            return Err(FsError::PermissionDenied(rec.mount.clone()));
        }
        if rec.busy {
            return Err(FsError::Busy(id));
        }
        let mount = rec.mount.clone();
        self.begin_effect()?;
        let gone: Vec<Path> = self
            .nodes
            .keys()
            .filter(|p| p.is_below(&mount))
            .cloned()
            .collect();
        for path in gone {
            self.nodes.remove(&path);
        }
        self.trash.retain(|_, t| !t.original.is_below(&mount));
        self.volumes.retain(|v| v.id != id);
        self.announce(Change::PlaceGone { place: mount });
        Ok(())
    }
}

/// A file in a literal description: its content and modification time.
#[derive(Clone, Debug)]
pub struct FileSpec {
    content: Content,
    mtime: Mtime,
}

impl FileSpec {
    pub fn text(text: &str) -> FileSpec {
        FileSpec::bytes(text.as_bytes().to_vec())
    }

    pub fn bytes(bytes: Vec<u8>) -> FileSpec {
        FileSpec {
            content: Content::Data(bytes),
            mtime: Mtime::new(0),
        }
    }

    /// A file of `size` bytes without holding them (all zero when read). Two sized files with
    /// the same size are identical.
    pub fn sized(size: Size) -> FileSpec {
        FileSpec {
            content: Content::Sparse {
                len: size.bytes(),
                fill: 0,
            },
            mtime: Mtime::new(0),
        }
    }

    pub fn modified(mut self, mtime: Mtime) -> FileSpec {
        self.mtime = mtime;
        self
    }
}

/// A volume in a literal description.
#[derive(Clone, Debug)]
pub struct VolumeSpec {
    label: String,
    total: Size,
    ejectable: bool,
    has_trash: bool,
    busy: bool,
}

impl VolumeSpec {
    pub fn new(label: &str, total: Size) -> VolumeSpec {
        VolumeSpec {
            label: label.to_owned(),
            total,
            ejectable: false,
            has_trash: true,
            busy: false,
        }
    }

    pub fn ejectable(mut self) -> VolumeSpec {
        self.ejectable = true;
        self
    }

    /// Nothing on this volume can be trashed ([`FsError::NoTrash`]).
    pub fn without_trash(mut self) -> VolumeSpec {
        self.has_trash = false;
        self
    }

    /// Ejecting fails with [`FsError::Busy`].
    pub fn busy(mut self) -> VolumeSpec {
        self.busy = true;
        self
    }
}

/// Why a description could not be built.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BuildError {
    BadPath(PathError),
    /// A parent is a file, or the path is already something else.
    Conflict(Path),
    /// A setting names an entry that no earlier line described.
    Missing(Path),
    /// Too many entries for the identity counter.
    Exhausted,
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BuildError::BadPath(e) => write!(f, "bad path: {e}"),
            BuildError::Conflict(p) => write!(f, "{p}: conflicts with an earlier entry"),
            BuildError::Missing(p) => write!(f, "{p}: no such entry to set"),
            BuildError::Exhausted => f.write_str("too many entries"),
        }
    }
}

impl std::error::Error for BuildError {}

impl From<FsError> for BuildError {
    /// The only way a description can fail to allocate is by running out of identities.
    fn from(_: FsError) -> Self {
        BuildError::Exhausted
    }
}

/// The literal description of a [`MemFs`]. The first mistake is kept and reported by
/// [`finish`](MemFsBuilder::finish), so a fixture reads as one expression.
#[derive(Clone, Debug)]
pub struct MemFsBuilder {
    fs: MemFs,
    error: Option<BuildError>,
}

impl MemFsBuilder {
    fn step(mut self, f: impl FnOnce(&mut MemFs) -> Result<(), BuildError>) -> Self {
        if self.error.is_none()
            && let Err(e) = f(&mut self.fs)
        {
            self.error = Some(e);
        }
        self
    }

    fn ensure_folder(fs: &mut MemFs, path: &Path) -> Result<(), BuildError> {
        if fs.is_folder(path) {
            return Ok(());
        }
        if fs.nodes.contains_key(path) {
            return Err(BuildError::Conflict(path.clone()));
        }
        if let Some(parent) = path.parent() {
            Self::ensure_folder(fs, &parent)?;
        }
        let id = fs.fresh_id()?;
        fs.nodes.insert(
            path.clone(),
            Node {
                id,
                kind: EntryKind::Folder,
                content: Content::Data(Vec::new()),
                mtime: Mtime::new(0),
                meta: Meta::new(EntryKind::Folder, Mtime::new(0)),
            },
        );
        Ok(())
    }

    /// Puts a file at `path`; its folder exists.
    fn put_file(fs: &mut MemFs, path: &Path, spec: FileSpec) -> Result<(), BuildError> {
        Self::insert_leaf(fs, path, EntryKind::File, spec)
    }

    fn insert_leaf(
        fs: &mut MemFs,
        path: &Path,
        kind: EntryKind,
        spec: FileSpec,
    ) -> Result<(), BuildError> {
        if let Some(parent) = path.parent() {
            Self::ensure_folder(fs, &parent)?;
        }
        if path.is_root() || fs.nodes.contains_key(path) {
            return Err(BuildError::Conflict(path.clone()));
        }
        let id = fs.fresh_id()?;
        fs.nodes.insert(
            path.clone(),
            Node {
                id,
                kind,
                content: spec.content,
                mtime: spec.mtime,
                meta: Meta::new(kind, spec.mtime),
            },
        );
        Ok(())
    }

    fn parse(text: &str) -> Result<Path, BuildError> {
        Path::parse(text).map_err(BuildError::BadPath)
    }

    /// A folder, and any missing folders above it.
    pub fn folder(self, path: &str) -> Self {
        self.step(|fs| Self::ensure_folder(fs, &Self::parse(path)?))
    }

    /// A file, and any missing folders above it.
    pub fn file(self, path: &str, spec: FileSpec) -> Self {
        self.step(|fs| Self::insert_leaf(fs, &Self::parse(path)?, EntryKind::File, spec))
    }

    /// A symbolic link entry pointing at `target` (the ports never follow it), and any missing
    /// folders above it. [`link`](MemFsBuilder::link) makes one with an empty target.
    pub fn link_to(self, path: &str, target: &str) -> Self {
        self.step(|fs| {
            Self::insert_leaf(
                fs,
                &Self::parse(path)?,
                EntryKind::Link,
                FileSpec::text(target),
            )
        })
    }

    /// A symbolic link entry (the ports never follow it), and any missing folders above it.
    pub fn link(self, path: &str) -> Self {
        self.step(|fs| {
            Self::insert_leaf(
                fs,
                &Self::parse(path)?,
                EntryKind::Link,
                FileSpec::bytes(Vec::new()),
            )
        })
    }

    /// A mounted volume; its mount folder is created.
    pub fn volume(self, mount: &str, spec: VolumeSpec) -> Self {
        self.step(|fs| {
            let mount = Self::parse(mount)?;
            let label = Name::new(&spec.label).map_err(BuildError::BadPath)?;
            Self::ensure_folder(fs, &mount)?;
            let id = VolumeId::new(fs.next_volume);
            fs.next_volume = fs.next_volume.checked_add(1).ok_or(BuildError::Exhausted)?;
            fs.volumes.push(VolumeRec {
                id,
                label,
                mount,
                total: spec.total,
                ejectable: spec.ejectable,
                has_trash: spec.has_trash,
                busy: spec.busy,
            });
            Ok(())
        })
    }

    /// A file already in the Trash, which was at `original` before. Its folder is not created.
    pub fn trashed(self, original: &str, spec: FileSpec) -> Self {
        self.step(|fs| {
            let original = Self::parse(original)?;
            let id = fs.fresh_id()?;
            let trash_id = TrashId::new(fs.next_trash);
            fs.next_trash = fs.next_trash.checked_add(1).ok_or(BuildError::Exhausted)?;
            let node = Node {
                id,
                kind: EntryKind::File,
                content: spec.content,
                mtime: spec.mtime,
                meta: Meta::new(EntryKind::File, spec.mtime),
            };
            fs.trash.insert(
                trash_id,
                TrashRec {
                    place: fs.trash_place(&original),
                    original: original.clone(),
                    deleted: fs.clock,
                    nodes: vec![(original, node)],
                },
            );
            Ok(())
        })
    }

    /// The folder that holds every grove's home (`~/Groves`): an item trashed from
    /// `<folder>/<name>/...` is in grove `<name>`'s Trash. Set it before `trashed`.
    pub fn groves(self, folder: &str) -> Self {
        self.step(|fs| {
            fs.groves = Some(Self::parse(folder)?);
            Ok(())
        })
    }

    /// Gives the entry at `path` an owner and a group (the person asking is `me`). The entry
    /// must exist: call this after the entry is described.
    pub fn owned_by(self, path: &str, owner: &str, group: &str) -> Self {
        self.meta(path, |m| {
            m.owner = owner.to_owned();
            m.group = group.to_owned();
        })
    }

    /// Gives the entry at `path` permissions, as words.
    pub fn permissions(self, path: &str, permissions: Permissions) -> Self {
        self.step(|fs| {
            let path = Self::parse(path)?;
            let node = fs.nodes.get_mut(&path).ok_or(BuildError::Missing(path))?;
            let is_folder = node.kind == EntryKind::Folder;
            node.meta.mode = permissions.apply_to(node.meta.mode, is_folder);
            Ok(())
        })
    }

    /// Gives the entry at `path` this exact mode (permission and set-id bits).
    pub fn mode(self, path: &str, mode: u32) -> Self {
        self.meta(path, |m| m.mode = mode & crate::details::MODE_MASK)
    }

    /// Makes a folder a place nothing can be created in, as a phone or an archive is.
    pub fn read_only(self, path: &str) -> Self {
        self.meta(path, |m| m.read_only = true)
    }

    /// Sets the times a filesystem may keep; `None` is "this filesystem does not have it".
    pub fn times(self, path: &str, created: Option<Mtime>, opened: Option<Mtime>) -> Self {
        self.meta(path, |m| {
            m.created = created;
            m.opened = opened;
        })
    }

    /// Sets the type of the entry at `path` (otherwise guessed from its extension).
    pub fn mime(self, path: &str, mime: MimeType) -> Self {
        self.meta(path, |m| m.mime = Some(mime))
    }

    fn meta(self, path: &str, f: impl FnOnce(&mut Meta)) -> Self {
        self.step(|fs| {
            let path = Self::parse(path)?;
            let node = fs.nodes.get_mut(&path).ok_or(BuildError::Missing(path))?;
            f(&mut node.meta);
            Ok(())
        })
    }

    /// Sets the logical clock (default 1000 ms).
    pub fn clock(self, now: Mtime) -> Self {
        self.step(|fs| {
            fs.clock = now;
            Ok(())
        })
    }

    pub fn finish(self) -> Result<MemFs, BuildError> {
        match self.error {
            Some(e) => Err(e),
            None => Ok(self.fs),
        }
    }
}

impl Watch for MemFs {
    fn watch(&mut self, place: &Path) -> Result<Subscription, FsError> {
        if !place.is_root() {
            self.node(place)?;
        }
        let (publisher, subscription) = Subscription::channel();
        self.watchers.push((place.clone(), publisher));
        Ok(subscription)
    }
}
