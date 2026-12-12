//! Turning GIO's file information into the ports' plain data.

use alder_fileops::{Entry, EntryId, EntryKind, FsError, Mtime, Name, Path, Size, Stamp};

/// The attributes every query asks for.
pub const ATTRIBUTES: &str = "standard::name,standard::type,standard::size,time::modified,\
time::modified-usec,unix::inode,unix::device";

/// The GIO file for a port path.
pub fn file(path: &Path) -> gio::File {
    gio::File::for_path(std::path::Path::new(&path.to_string()))
}

/// The identity of a file: its inode, mixed with its device so two filesystems do not collide.
/// A bijection on (device, inode) pairs is not possible in 64 bits; the mix makes a collision
/// between different files practically impossible (named assumption 3).
pub fn entry_id(device: u32, inode: u64) -> EntryId {
    let mixed = inode ^ u64::from(device).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    EntryId::new(mixed)
}

/// Milliseconds since the epoch from the seconds and microseconds GIO reports.
pub fn mtime(seconds: u64, micros: u32) -> Mtime {
    Mtime::new(
        seconds
            .saturating_mul(1000)
            .saturating_add(u64::from(micros / 1000)),
    )
}

fn kind_of(info: &gio::FileInfo) -> EntryKind {
    match info.file_type() {
        gio::FileType::Directory => EntryKind::Folder,
        gio::FileType::SymbolicLink | gio::FileType::Shortcut => EntryKind::Link,
        gio::FileType::Regular
        | gio::FileType::Special
        | gio::FileType::Mountable
        | gio::FileType::Unknown => EntryKind::File,
        // A file type added by a later GIO.
        _ => EntryKind::File,
    }
}

/// The stamp of the file `info` describes (no content hash: a listing does not have one).
pub fn stamp(info: &gio::FileInfo) -> Stamp {
    let size = Size::new(u64::try_from(info.size()).unwrap_or(0));
    let modified = mtime(
        info.attribute_uint64("time::modified"),
        info.attribute_uint32("time::modified-usec"),
    );
    let id = entry_id(
        info.attribute_uint32("unix::device"),
        info.attribute_uint64("unix::inode"),
    );
    Stamp {
        id,
        size,
        mtime: modified,
        hash: None,
    }
}

/// The entry `info` describes; `None` for a name that is not valid UTF-8 or not a [`Name`].
pub fn entry(info: &gio::FileInfo) -> Option<Entry> {
    let name = Name::new(info.name().to_str()?).ok()?;
    let stamp = stamp(info);
    Some(Entry {
        name,
        kind: kind_of(info),
        size: stamp.size,
        mtime: stamp.mtime,
        stamp,
    })
}

/// A path from a std path; `None` if it is not absolute UTF-8 without dot segments.
pub fn path_of(path: &std::path::Path) -> Option<Path> {
    Path::parse(path.to_str()?).ok()
}

/// The error for something the adapter cannot represent.
pub fn unrepresentable() -> FsError {
    FsError::Io
}
