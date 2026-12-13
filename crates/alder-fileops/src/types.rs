//! The nominal types of file operations: names, paths, stamps, entries and the typed error.

use std::fmt;

use crate::devices::DeviceId;
use crate::servers::ConnectId;
use crate::trash::TrashPlace;

/// Identity of a job (a copy, a move, a Trash, a save). Allocated by whoever starts the job.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct JobId(u64);

impl JobId {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Identity of a filesystem entry as the filesystem knows it (an inode, in effect).
///
/// A rename keeps it; replacing an entry's bytes in place keeps it; deleting and re-creating a
/// path gives the new entry a new one. That is what lets a [`Stamp`] tell "the file I opened"
/// from "a file that now has the same name".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EntryId(u64);

impl EntryId {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// A size in bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Size(u64);

impl Size {
    pub const fn new(bytes: u64) -> Self {
        Self(bytes)
    }
    pub const fn bytes(self) -> u64 {
        self.0
    }
    pub fn checked_add(self, other: Size) -> Option<Size> {
        self.0.checked_add(other.0).map(Size)
    }
    pub fn saturating_sub(self, other: Size) -> Size {
        Size(self.0.saturating_sub(other.0))
    }
}

/// A modification time: milliseconds since the Unix epoch, as the filesystem reports it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Mtime(u64);

impl Mtime {
    pub const fn new(millis: u64) -> Self {
        Self(millis)
    }
    pub const fn millis(self) -> u64 {
        self.0
    }
    pub fn next(self) -> Mtime {
        Mtime(self.0.saturating_add(1))
    }
}

/// An opaque token for "these bytes", used to compare content cheaply. It is not a security
/// digest: equal tokens mean equal content only where the producer says so (the adapter confirms
/// with [`Tree::compare`](crate::Tree::compare)).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ContentHash(u64);

impl ContentHash {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }
    pub const fn get(self) -> u64 {
        self.0
    }

    /// The token for these bytes (FNV-1a, 64 bit).
    pub fn of<I: IntoIterator<Item = u8>>(bytes: I) -> Self {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        Self(h)
    }
}

/// What a file looked like when it was read: identity, size, modification time and, where the
/// producer computed it, a content hash.
///
/// A save (#324) carries the stamp of what it opened and is refused if the file on disk no longer
/// [`matches`](Stamp::matches) it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Stamp {
    pub id: EntryId,
    pub size: Size,
    pub mtime: Mtime,
    pub hash: Option<ContentHash>,
}

impl Stamp {
    /// Whether two stamps describe the same file in the same state. Identity, size and
    /// modification time must be equal; the hashes are compared only when both are present
    /// (a listing does not compute one).
    pub fn matches(&self, other: &Stamp) -> bool {
        let hashes_agree = match (self.hash, other.hash) {
            (Some(a), Some(b)) => a == b,
            _ => true,
        };
        self.id == other.id && self.size == other.size && self.mtime == other.mtime && hashes_agree
    }
}

/// Why a name or a path was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathError {
    Empty,
    NotAbsolute,
    EmptySegment,
    DotSegment,
    HasSeparator,
    HasNul,
}

impl fmt::Display for PathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            PathError::Empty => "empty",
            PathError::NotAbsolute => "not absolute",
            PathError::EmptySegment => "empty segment",
            PathError::DotSegment => "`.` or `..` segment",
            PathError::HasSeparator => "contains `/`",
            PathError::HasNul => "contains NUL",
        })
    }
}

impl std::error::Error for PathError {}

/// One component of a path: not empty, not `.` or `..`, no `/` and no NUL.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Name(String);

impl Name {
    pub fn new(text: &str) -> Result<Name, PathError> {
        if text.is_empty() {
            return Err(PathError::Empty);
        }
        if text == "." || text == ".." {
            return Err(PathError::DotSegment);
        }
        if text.contains('/') {
            return Err(PathError::HasSeparator);
        }
        if text.contains('\0') {
            return Err(PathError::HasNul);
        }
        Ok(Name(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// An absolute, normalised path: a list of [`Name`]s from the root. `/` is the empty list.
///
/// Ordering is component by component, so every descendant of a folder sorts directly after it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Path(Vec<Name>);

impl Path {
    pub fn root() -> Path {
        Path(Vec::new())
    }

    /// Parses `/a/b`. The text must start with `/`, and have no empty, `.` or `..` segment
    /// (a single trailing `/` is allowed). Nothing is resolved: this is text, not a lookup.
    pub fn parse(text: &str) -> Result<Path, PathError> {
        if text.is_empty() {
            return Err(PathError::Empty);
        }
        let Some(rest) = text.strip_prefix('/') else {
            return Err(PathError::NotAbsolute);
        };
        let rest = rest.strip_suffix('/').unwrap_or(rest);
        if rest.is_empty() {
            return Ok(Path::root());
        }
        let mut names = Vec::new();
        for segment in rest.split('/') {
            if segment.is_empty() {
                return Err(PathError::EmptySegment);
            }
            names.push(Name::new(segment)?);
        }
        Ok(Path(names))
    }

    pub fn is_root(&self) -> bool {
        self.0.is_empty()
    }

    pub fn join(&self, name: &Name) -> Path {
        let mut names = self.0.clone();
        names.push(name.clone());
        Path(names)
    }

    /// The folder this path is in; `None` for the root.
    pub fn parent(&self) -> Option<Path> {
        let (_, rest) = self.0.split_last()?;
        Some(Path(rest.to_vec()))
    }

    /// The last component; `None` for the root.
    pub fn name(&self) -> Option<&Name> {
        self.0.last()
    }

    pub fn names(&self) -> &[Name] {
        &self.0
    }

    /// Whether `self` is `other` or lies below it.
    pub fn starts_with(&self, other: &Path) -> bool {
        self.0.starts_with(&other.0)
    }

    /// Whether `self` lies strictly below `other`.
    pub fn is_below(&self, other: &Path) -> bool {
        self.0.len() > other.0.len() && self.starts_with(other)
    }

    /// `self` with the prefix `from` replaced by `to`; `None` if `self` is not under `from`.
    pub fn rebase(&self, from: &Path, to: &Path) -> Option<Path> {
        let tail = self.0.strip_prefix(from.0.as_slice())?;
        let mut names = to.0.clone();
        names.extend_from_slice(tail);
        Some(Path(names))
    }
}

impl fmt::Display for Path {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() {
            return f.write_str("/");
        }
        for name in &self.0 {
            write!(f, "/{name}")?;
        }
        Ok(())
    }
}

/// What kind of thing an entry is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EntryKind {
    File,
    Folder,
    /// A symbolic link. It is listed and removed as itself; it is never followed by these ports.
    Link,
}

/// What a listing or a `stat` returns: plain data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: Name,
    pub kind: EntryKind,
    pub size: Size,
    pub mtime: Mtime,
    pub stamp: Stamp,
}

/// Whether two files hold the same bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Comparison {
    Identical,
    Different,
}

/// How [`Tree::write`](crate::Tree::write) treats an existing file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteMode {
    /// Fail with [`FsError::Exists`] if anything is at the path.
    CreateNew,
    /// Create the file, or replace the bytes of the existing file (keeping its [`EntryId`]).
    Overwrite,
}

/// How [`Tree::rename`](crate::Tree::rename) treats an existing destination.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenameMode {
    /// Fail with [`FsError::Exists`] if anything is at the destination.
    NoReplace,
    /// Replace an existing destination *file* atomically. A folder at the destination is never
    /// replaced ([`FsError::NotAFile`]).
    ReplaceFile,
}

/// Identity of an item in the Trash. Stable until the item is restored or the Trash is emptied.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TrashId(u64);

impl TrashId {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// One thing in the Trash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrashItem {
    pub id: TrashId,
    /// Where it was before it was trashed: where [`Trash::restore`](crate::Trash::restore) puts it.
    pub original: Path,
    pub kind: EntryKind,
    pub size: Size,
    pub deleted: Mtime,
    /// Whose Trash it is in: this computer, a drive or a grove.
    pub place: TrashPlace,
}

/// Identity of a mounted volume.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VolumeId(u64);

impl VolumeId {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// A mounted volume.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Volume {
    pub id: VolumeId,
    pub label: Name,
    pub mount: Path,
    pub total: Size,
    pub free: Size,
    pub ejectable: bool,
}

/// Why a port call failed. The same enum for all three ports, so the job machine matches one type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FsError {
    NotFound(Path),
    Exists(Path),
    NotAFolder(Path),
    NotAFile(Path),
    NotEmpty(Path),
    /// The root has no name and cannot be stat'ed, renamed, removed or trashed.
    IsRoot,
    /// A folder cannot be renamed into itself or below itself.
    IntoItself(Path),
    PermissionDenied(Path),
    /// The volume holding the path has less free space than the write needs.
    NoSpace(Path),
    /// There is no Trash for this path (a network place, a read-only volume): the caller must
    /// ask before deleting permanently.
    NoTrash(Path),
    NotInTrash(TrashId),
    NoSuchVolume(VolumeId),
    /// The volume cannot be ejected now.
    Busy(VolumeId),
    NoSuchDevice(DeviceId),
    /// Work is in flight on the device, or something written below its mount is not yet synced.
    DeviceBusy(DeviceId),
    /// The device asks for a password; answer with `Devices::mount_with`.
    NeedsPassword(DeviceId),
    /// The password given was wrong; it asks again.
    WrongPassword(DeviceId),
    /// A phone that is locked or not set to transfer files.
    DeviceLocked(DeviceId),
    /// Not something this system does (an encrypted drive).
    NotSupportedHere(DeviceId),
    /// The connection to a network place dropped; what the app has listed is out of date.
    Disconnected(Path),
    /// No connection attempt is waiting under this id.
    NoSuchConnection(ConnectId),
    /// The operation was cut short (power, disconnection, cancellation); its effect may or may
    /// not have happened, and the caller re-reads state.
    Interrupted,
    /// Any other failure the adapter could not classify.
    Io,
}

impl fmt::Display for FsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FsError::NotFound(p) => write!(f, "{p}: not found"),
            FsError::Exists(p) => write!(f, "{p}: already exists"),
            FsError::NotAFolder(p) => write!(f, "{p}: not a folder"),
            FsError::NotAFile(p) => write!(f, "{p}: not a file"),
            FsError::NotEmpty(p) => write!(f, "{p}: folder is not empty"),
            FsError::IsRoot => f.write_str("the root has no name"),
            FsError::IntoItself(p) => write!(f, "{p}: cannot move a folder into itself"),
            FsError::PermissionDenied(p) => write!(f, "{p}: permission denied"),
            FsError::NoSpace(p) => write!(f, "{p}: not enough free space"),
            FsError::NoTrash(p) => write!(f, "{p}: there is no Trash here"),
            FsError::NotInTrash(id) => write!(f, "trash item {} not found", id.get()),
            FsError::NoSuchVolume(id) => write!(f, "volume {} not found", id.get()),
            FsError::Busy(id) => write!(f, "volume {} is busy", id.get()),
            FsError::NoSuchDevice(id) => write!(f, "device {} not found", id.get()),
            FsError::DeviceBusy(id) => write!(f, "device {} is busy", id.get()),
            FsError::NeedsPassword(id) => write!(f, "device {} needs a password", id.get()),
            FsError::WrongPassword(id) => write!(f, "device {}: wrong password", id.get()),
            FsError::DeviceLocked(id) => write!(f, "device {} is locked", id.get()),
            FsError::NotSupportedHere(id) => write!(f, "device {}: not supported here", id.get()),
            FsError::Disconnected(p) => write!(f, "{p}: the connection was lost"),
            FsError::NoSuchConnection(id) => write!(f, "connection {} not found", id.get()),
            FsError::Interrupted => f.write_str("interrupted"),
            FsError::Io => f.write_str("input/output error"),
        }
    }
}

impl std::error::Error for FsError {}
