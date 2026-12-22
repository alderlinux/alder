//! An archive as a read-only folder (#825): the contract the Files archive page (`15j`)
//! builds against.
//!
//! [`Archives::open`] reads and unpacks the archive once, through [`Tree`] and a [`Codec`], and
//! returns an [`Opened`]: what the page needs without extracting anything. Listing, the
//! "needs a password" lock, opening one entry into a temporary folder and the space an
//! extraction needs are all questions of the [`Opened`], answered from memory; nothing in
//! it writes into the archive, and the only write is [`Opened::open_entry`]'s, under a folder
//! the caller names.
//!
//! The paths the page may show are the ones [`confine`] lets through: an entry whose path is
//! absolute, leaves the folder, is a link or lies under one is not listed and is counted
//! ([`ArchiveInfo::skipped`]), so the band can say so (F11, applied to reading; F18).

use crate::archive::{ArchiveError, BOUND, Codec, Format, Member, Refused, confine};
use crate::{EntryKind, FsError, Mtime, Name, Path, Size, Tree, WriteMode};

/// What the band says about an archive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchiveInfo {
    pub format: Format,
    /// Files and folders that can be listed.
    pub entries: usize,
    /// The archive file's size.
    pub packed: Size,
    /// The bytes of all the files in it, unpacked.
    pub unpacked: Size,
    /// Some entry needs a password.
    pub needs_password: bool,
    /// Entries not listed, because extracting them would be refused, with why (F11).
    pub skipped: Vec<Refused>,
}

/// One entry of a folder inside an archive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchiveEntry {
    pub name: Name,
    pub kind: EntryKind,
    pub size: Size,
    pub mtime: Mtime,
    /// It needs a password: the page shows a lock and says so before it is opened.
    pub needs_password: bool,
}

#[derive(Clone, Debug)]
struct Item {
    path: Vec<Name>,
    folder: bool,
    size: Size,
    mtime: Mtime,
    locked: bool,
    member: Option<usize>,
}

/// The entry point: opening an archive with a codec.
#[derive(Clone, Copy, Debug)]
pub struct Archives<C: Codec> {
    codec: C,
}

impl<C: Codec> Archives<C> {
    pub fn new(codec: C) -> Archives<C> {
        Archives { codec }
    }

    /// Reads the archive at `path`. [`ArchiveError::NotAnArchive`] if its name is not a
    /// known format or the bytes are not one, [`ArchiveError::Damaged`], [`ArchiveError::TooLarge`]
    /// over [`BOUND`]. Nothing is written.
    pub fn open<F: Tree>(&self, fs: &F, path: &Path) -> Result<Opened, ArchiveError> {
        let format = path
            .name()
            .and_then(|n| Format::of(n.as_str()))
            .ok_or(ArchiveError::NotAnArchive)?;
        let entry = fs.stat(path)?;
        if entry.size.bytes() > BOUND {
            return Err(ArchiveError::TooLarge);
        }
        let bytes = fs.read(path)?;
        let packed = Size::new(u64::try_from(bytes.len()).unwrap_or(u64::MAX));
        let members = self.codec.unpack(format, &bytes)?;
        drop(bytes);
        Ok(Opened::new(format, packed, members))
    }
}

/// An archive that has been read: browsed in memory, read only.
#[derive(Clone, Debug)]
pub struct Opened {
    info: ArchiveInfo,
    items: Vec<Item>,
    members: Vec<Member>,
}

impl Opened {
    fn new(format: Format, packed: Size, members: Vec<Member>) -> Opened {
        let (planned, skipped) = confine(&members);
        let mut items = Vec::with_capacity(planned.len());
        let mut unpacked: u64 = 0;
        let mut locked_any = false;
        for p in &planned {
            let member = p.member.and_then(|i| members.get(i));
            let size = if p.folder {
                0
            } else {
                member.map_or(0, |m| u64::try_from(m.data.len()).unwrap_or(u64::MAX))
            };
            unpacked = unpacked.saturating_add(size);
            items.push(Item {
                path: p.path.clone(),
                folder: p.folder,
                size: Size::new(size),
                mtime: member.map_or(Mtime::new(0), |m| m.mtime),
                locked: false,
                member: p.member,
            });
        }
        // Encrypted members are refused by `confine` (their bytes are not readable), but the
        // page lists them with a lock, so they are put back as locked items.
        for refusal in &skipped {
            if refusal.why == crate::archive::Refusal::NeedsPassword {
                locked_any = true;
            }
        }
        let mut locked_items = Vec::new();
        for (index, m) in members.iter().enumerate() {
            if let (true, Some(path)) = (m.needs_password, safe_names(&m.path)) {
                locked_items.push(Item {
                    path,
                    folder: m.kind == crate::archive::MemberKind::Folder,
                    size: Size::new(0),
                    mtime: m.mtime,
                    locked: true,
                    member: Some(index),
                });
            }
        }
        // A locked member the plan refused is listed (with its lock) and is not "skipped".
        let skipped: Vec<Refused> = skipped
            .into_iter()
            .filter(|r| r.why != crate::archive::Refusal::NeedsPassword)
            .collect();
        let links: Vec<Vec<Name>> = skipped
            .iter()
            .filter(|r| r.why == crate::archive::Refusal::Link)
            .filter_map(|r| safe_names(&r.path))
            .collect();
        for item in locked_items {
            // Not under a file or a refused link: there would be no way to reach it.
            let unreachable = (1..item.path.len()).any(|n| {
                let prefix = item.path.get(..n).unwrap_or_default();
                links.iter().any(|l| l.as_slice() == prefix)
                    || items
                        .iter()
                        .any(|i| !i.folder && i.path.as_slice() == prefix)
            });
            if unreachable {
                continue;
            }
            // Its folders are listed too, so the lock can be reached.
            for n in 1..item.path.len() {
                let prefix = item.path.get(..n).map(<[Name]>::to_vec).unwrap_or_default();
                if !items.iter().any(|i| i.path == prefix) {
                    items.push(Item {
                        path: prefix,
                        folder: true,
                        size: Size::new(0),
                        mtime: Mtime::new(0),
                        locked: false,
                        member: None,
                    });
                }
            }
            if !items.iter().any(|i| i.path == item.path) {
                items.push(item);
            }
        }
        items.sort_by(|a, b| a.path.cmp(&b.path));
        let info = ArchiveInfo {
            format,
            entries: items.len(),
            packed,
            unpacked: Size::new(unpacked),
            needs_password: locked_any,
            skipped,
        };
        Opened {
            info,
            items,
            members,
        }
    }

    pub fn info(&self) -> &ArchiveInfo {
        &self.info
    }

    /// The bytes extracting everything needs: the footer's "Extracting needs 142 MB".
    pub fn space_needed(&self) -> Size {
        self.info.unpacked
    }

    /// The entries directly inside the folder `inside` of the archive (`Path::root()` is the
    /// archive's top), ordered by name like [`Tree::list`], folders and files alike.
    /// [`ArchiveError::Fs`] with [`FsError::NotFound`] if there is no such folder.
    pub fn list(&self, inside: &Path) -> Result<Vec<ArchiveEntry>, ArchiveError> {
        let base = inside.names();
        if !base.is_empty()
            && !self
                .items
                .iter()
                .any(|i| i.folder && i.path.as_slice() == base)
        {
            return Err(ArchiveError::Fs(FsError::NotFound(inside.clone())));
        }
        let mut out: Vec<ArchiveEntry> = Vec::new();
        for item in &self.items {
            let direct =
                item.path.len() == base.len().saturating_add(1) && item.path.starts_with(base);
            if let (true, Some(name)) = (direct, item.path.last()) {
                out.push(ArchiveEntry {
                    name: name.clone(),
                    kind: if item.folder {
                        EntryKind::Folder
                    } else {
                        EntryKind::File
                    },
                    size: item.size,
                    mtime: item.mtime,
                    needs_password: item.locked,
                });
            }
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }

    /// Extracts one file to a new file under `temp` (a folder that exists) and returns its
    /// path. Never outside `temp`: the name is the entry's last name, a valid [`Name`]. A
    /// locked entry is refused with [`ArchiveError::Fs`]`(`[`FsError::PermissionDenied`]`)`
    /// before anything is written; a folder is [`FsError::NotAFile`]. Changes to the file are
    /// never written back: nothing here can write into an archive.
    pub fn open_entry<F: Tree>(
        &self,
        fs: &mut F,
        entry: &Path,
        temp: &Path,
    ) -> Result<Path, ArchiveError> {
        let item = self
            .items
            .iter()
            .find(|i| i.path.as_slice() == entry.names())
            .ok_or_else(|| ArchiveError::Fs(FsError::NotFound(entry.clone())))?;
        if item.folder {
            return Err(ArchiveError::Fs(FsError::NotAFile(entry.clone())));
        }
        if item.locked {
            return Err(ArchiveError::Fs(FsError::PermissionDenied(entry.clone())));
        }
        let name = item.path.last().ok_or(ArchiveError::Fs(FsError::IsRoot))?;
        let data = item
            .member
            .and_then(|i| self.members.get(i))
            .map(|m| m.data.as_slice())
            .unwrap_or_default();
        let target = temp.join(name);
        fs.write(&target, data, WriteMode::CreateNew)?;
        Ok(target)
    }
}

/// The relative names of a member path, if it is plain (no `..`, not absolute, valid names).
fn safe_names(path: &str) -> Option<Vec<Name>> {
    if path.starts_with('/') || path.starts_with('\\') {
        return None;
    }
    let mut out = Vec::new();
    for s in path
        .split(['/', '\\'])
        .filter(|s| !s.is_empty() && *s != ".")
    {
        if s == ".." {
            return None;
        }
        out.push(Name::new(s).ok()?);
    }
    (!out.is_empty()).then_some(out)
}
