//! [`Tree`] over GIO.

use std::io::Read;

use alder_fileops::{
    COPY_CHUNK, Comparison, ContentHash, Entry, EntryKind, FsError, Path, RenameMode, Size, Stamp,
    Tree, WriteMode,
};
use gio::prelude::*;

use crate::convert::{self, ATTRIBUTES};
use crate::error::map;

/// The adapter. Cheap to create; holds only the cancel switch.
#[derive(Debug, Default)]
pub struct GioFs {
    cancellable: gio::Cancellable,
    home_trash: Option<std::path::PathBuf>,
    groves: Option<std::path::PathBuf>,
    lost: crate::servers::LostPlaces,
    /// Folders already swept of dead writers' staged copies by this adapter.
    swept: std::collections::BTreeSet<Path>,
}

impl GioFs {
    /// Removes the staged copies in `dir` that a killed or crashed copy left, and only those:
    /// a file whose whole name is one [`alder_fileops::StageId`] writes, whose writer ran on this
    /// boot in this PID namespace and is gone now, and that is the person's own plain file or
    /// link. Anything else (a similar name, a running writer, another boot or machine) stays.
    /// Returns how many were removed. [`copy`](Tree::copy) does this once per folder.
    pub fn sweep_staged(&mut self, dir: &Path) -> usize {
        match (crate::staged::me(), self.guard(dir)) {
            (Some(here), Ok(())) => crate::staged::sweep(
                std::path::Path::new(&dir.to_string()),
                &here,
                crate::details::my_uid(),
            ),
            _ => 0,
        }
    }

    pub fn new() -> GioFs {
        GioFs::default()
    }

    /// An adapter whose home Trash is `dir` (with `files/` and `info/` inside) instead of
    /// `$XDG_DATA_HOME/Trash`. Files on the same filesystem as `dir` are trashed into it; others
    /// go where `g_file_trash` puts them (the `.Trash-$uid` of their filesystem). Tests use it
    /// to keep a run away from the user's Trash.
    pub fn with_home_trash(dir: std::path::PathBuf) -> GioFs {
        GioFs {
            cancellable: gio::Cancellable::new(),
            home_trash: Some(dir),
            groves: None,
            lost: crate::servers::LostPlaces::default(),
            swept: std::collections::BTreeSet::new(),
        }
    }

    /// An adapter that reads grove Trashes under `root` (`<root>/<name>/.local/share/Trash`)
    /// instead of `~/Groves`. Tests use it.
    #[must_use]
    pub fn with_groves_root(mut self, root: std::path::PathBuf) -> GioFs {
        self.groves = Some(root);
        self
    }

    /// The places whose connection dropped, shared with [`crate::GioServers`]: every call below
    /// one answers [`FsError::Disconnected`].
    pub fn lost_places(&self) -> crate::servers::LostPlaces {
        self.lost.clone()
    }

    pub(crate) fn guard(&self, path: &Path) -> Result<(), FsError> {
        match self.lost.under(path) {
            Some(place) => Err(FsError::Disconnected(place)),
            None => Ok(()),
        }
    }

    /// The folder that holds every grove's home.
    pub(crate) fn groves_root(&self) -> std::path::PathBuf {
        self.groves
            .clone()
            .unwrap_or_else(|| glib::home_dir().join("Groves"))
    }

    pub(crate) fn home_trash(&self) -> std::path::PathBuf {
        self.home_trash
            .clone()
            .unwrap_or_else(|| glib::user_data_dir().join("Trash"))
    }

    /// Makes the call in flight, and every later one, fail with [`FsError::Interrupted`] until
    /// [`reset`](GioFs::reset). Safe to call from another thread through a [`Canceller`].
    pub fn cancel(&self) {
        self.cancellable.cancel();
    }

    /// A handle that cancels from another thread.
    pub fn canceller(&self) -> Canceller {
        Canceller(self.cancellable.clone())
    }

    /// Clears a cancellation.
    pub fn reset(&mut self) {
        self.cancellable = gio::Cancellable::new();
    }

    pub(crate) fn cancellable_is_cancelled(&self) -> bool {
        self.cancellable.is_cancelled()
    }

    pub(crate) fn token(&self) -> Option<&gio::Cancellable> {
        Some(&self.cancellable)
    }

    fn query(&self, path: &Path) -> Result<gio::FileInfo, FsError> {
        convert::file(path)
            .query_info(
                ATTRIBUTES,
                gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS,
                self.token(),
            )
            .map_err(|e| map(&e, path))
    }

    /// The folder `path` goes in, which must exist and be a folder.
    fn parent_folder(&self, path: &Path) -> Result<(), FsError> {
        let Some(parent) = path.parent() else {
            return Err(FsError::IsRoot);
        };
        if parent.is_root() {
            return Ok(());
        }
        let info = self.query(&parent)?;
        // The type, not the entry: the root of a mounted share is named "/", which is no entry.
        if info.file_type() == gio::FileType::Directory {
            Ok(())
        } else {
            Err(FsError::NotAFolder(parent))
        }
    }

    fn exists(&self, path: &Path) -> Result<Option<Entry>, FsError> {
        match self.query(path) {
            Ok(info) => Ok(convert::entry(&info)),
            Err(FsError::NotFound(_)) => Ok(None),
            Err(FsError::NotAFolder(_)) => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn free_space(&self, path: &Path) -> Option<u64> {
        let info = convert::file(path)
            .query_filesystem_info("filesystem::free", self.token())
            .ok()?;
        info.has_attribute("filesystem::free")
            .then(|| info.attribute_uint64("filesystem::free"))
    }

    fn write_all(&self, out: &gio::OutputStream, data: &[u8], path: &Path) -> Result<(), FsError> {
        let (written, error) = out
            .write_all(data, self.token())
            .map_err(|e| map(&e, path))?;
        if let Some(e) = error {
            return Err(map(&e, path));
        }
        if written != data.len() {
            return Err(FsError::Io);
        }
        out.flush(self.token()).map_err(|e| map(&e, path))
    }
}

/// Cancels the calls of one [`GioFs`] from another thread.
#[derive(Clone, Debug)]
pub struct Canceller(gio::Cancellable);

impl Canceller {
    pub fn cancel(&self) {
        self.0.cancel();
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        self.0.is_cancelled()
    }
}

impl Tree for GioFs {
    fn list(&self, dir: &Path) -> Result<Vec<Entry>, FsError> {
        self.guard(dir)?;
        let info = if dir.is_root() {
            None
        } else {
            Some(self.query(dir)?)
        };
        // The type, not the entry: the root of a mounted share is named "/", which is no entry.
        if let Some(info) = info
            && info.file_type() != gio::FileType::Directory
        {
            return Err(FsError::NotAFolder(dir.clone()));
        }
        let enumerator = convert::file(dir)
            .enumerate_children(
                ATTRIBUTES,
                gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS,
                self.token(),
            )
            .map_err(|e| map(&e, dir))?;
        let mut entries = Vec::new();
        for info in enumerator {
            let info = info.map_err(|e| map(&e, dir))?;
            if let Some(entry) = convert::entry(&info) {
                entries.push(entry);
            }
        }
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(entries)
    }

    fn stat(&self, path: &Path) -> Result<Entry, FsError> {
        self.guard(path)?;
        if path.is_root() {
            return Err(FsError::IsRoot);
        }
        let info = self.query(path)?;
        convert::entry(&info).ok_or_else(convert::unrepresentable)
    }

    fn read(&self, path: &Path) -> Result<Vec<u8>, FsError> {
        self.guard(path)?;
        if self.stat(path)?.kind != EntryKind::File {
            return Err(FsError::NotAFile(path.clone()));
        }
        let (bytes, _etag) = convert::file(path)
            .load_contents(self.token())
            .map_err(|e| map(&e, path))?;
        Ok(bytes.to_vec())
    }

    fn create_folder(&mut self, path: &Path) -> Result<Entry, FsError> {
        self.guard(path)?;
        if path.is_root() {
            return Err(FsError::IsRoot);
        }
        self.parent_folder(path)?;
        convert::file(path)
            .make_directory(self.token())
            .map_err(|e| map(&e, path))?;
        self.stat(path)
    }

    fn write(&mut self, path: &Path, data: &[u8], mode: WriteMode) -> Result<Stamp, FsError> {
        self.guard(path)?;
        if path.is_root() {
            return Err(FsError::IsRoot);
        }
        self.parent_folder(path)?;
        let existing = self.exists(path)?;
        let file = convert::file(path);
        match (existing, mode) {
            (Some(_), WriteMode::CreateNew) => return Err(FsError::Exists(path.clone())),
            (Some(entry), WriteMode::Overwrite) => {
                if entry.kind != EntryKind::File {
                    return Err(FsError::NotAFile(path.clone()));
                }
                // Refuse before truncating if the growth cannot fit (named assumption 7).
                let growth = u64::try_from(data.len())
                    .unwrap_or(u64::MAX)
                    .saturating_sub(entry.size.bytes());
                if let Some(free) = self.free_space(path)
                    && growth > free
                {
                    return Err(FsError::NoSpace(path.clone()));
                }
                let io = file
                    .open_readwrite(self.token())
                    .map_err(|e| map(&e, path))?;
                io.truncate(0, self.token()).map_err(|e| map(&e, path))?;
                self.write_all(&io.output_stream(), data, path)?;
                io.close(self.token()).map_err(|e| map(&e, path))?;
            }
            (None, WriteMode::CreateNew | WriteMode::Overwrite) => {
                let out = file
                    .create(gio::FileCreateFlags::NONE, self.token())
                    .map_err(|e| map(&e, path))?;
                let written = self
                    .write_all(out.upcast_ref(), data, path)
                    .and_then(|()| out.close(self.token()).map_err(|e| map(&e, path)));
                if let Err(e) = written {
                    // A partial new file is not left behind.
                    if let Err(_cleanup) = file.delete(gio::Cancellable::NONE) {}
                    return Err(e);
                }
            }
        }
        let mut stamp = self.stat(path)?.stamp;
        stamp.hash = Some(ContentHash::of(data.iter().copied()));
        Ok(stamp)
    }

    fn create_like(&mut self, path: &Path, data: &[u8], like: &Path) -> Result<Stamp, FsError> {
        self.guard(path)?;
        self.guard(like)?;
        if path.is_root() {
            return Err(FsError::IsRoot);
        }
        if self.cancellable_is_cancelled() {
            return Err(FsError::Interrupted);
        }
        self.parent_folder(path)?;
        let model = self.stat(like)?;
        if model.kind != EntryKind::File {
            return Err(FsError::NotAFile(like.clone()));
        }
        if self.exists(path)?.is_some() {
            return Err(FsError::Exists(path.clone()));
        }
        let target = std::path::PathBuf::from(path.to_string());
        let made = make_like(&target, data, &std::path::PathBuf::from(like.to_string()));
        if let Err(e) = made {
            // A partial new file is not left behind, but a file that was already there is not ours.
            let taken =
                matches!(&e, Made::Io(io) if io.kind() == std::io::ErrorKind::AlreadyExists);
            if !taken && let Err(_cleanup) = std::fs::remove_file(&target) {}
            return Err(match e {
                Made::Wider => FsError::PermissionDenied(path.clone()),
                Made::Cancelled => FsError::Interrupted,
                Made::Io(e) => match e.kind() {
                    std::io::ErrorKind::StorageFull => FsError::NoSpace(path.clone()),
                    std::io::ErrorKind::AlreadyExists => FsError::Exists(path.clone()),
                    _ => io_error(&e, path),
                },
            });
        }
        let mut stamp = self.stat(path)?.stamp;
        stamp.hash = Some(ContentHash::of(data.iter().copied()));
        Ok(stamp)
    }

    fn copy(
        &mut self,
        from: &Path,
        to: &Path,
        replace: bool,
        progress: &mut dyn FnMut(Size) -> bool,
    ) -> Result<Stamp, FsError> {
        self.guard(from)?;
        self.guard(to)?;
        if from.is_root() || to.is_root() {
            return Err(FsError::IsRoot);
        }
        let source = self.stat(from)?;
        if source.kind == EntryKind::Folder {
            return Err(FsError::NotAFile(from.clone()));
        }
        self.parent_folder(to)?;
        if from == to {
            return Err(FsError::Exists(to.clone()));
        }
        match self.exists(to)? {
            None => {}
            Some(_) if !replace => return Err(FsError::Exists(to.clone())),
            Some(there) if there.kind == EntryKind::Folder => {
                return Err(FsError::NotAFile(to.clone()));
            }
            Some(_) => {}
        }
        // The whole new file is staged beside the old one, so it must fit beside it.
        if let Some(free) = self.free_space(to)
            && source.size.bytes() > free
        {
            return Err(FsError::NoSpace(to.clone()));
        }
        let (Some(parent), Some(name)) = (to.parent(), to.name()) else {
            return Err(FsError::IsRoot);
        };
        let origin = std::path::PathBuf::from(from.to_string());
        if self.swept.insert(parent.clone()) {
            self.sweep_staged(&parent);
        }
        let here = crate::staged::me();
        let mut staged = None;
        for attempt in 0..16u32 {
            // Without `/proc` the name carries no identity and is never swept.
            let text = match &here {
                Some(id) => id.name(name.as_str(), attempt),
                None => format!(".{name}.alder-copy-{attempt}"),
            };
            let Ok(stage_name) = alder_fileops::Name::new(&text) else {
                return Err(FsError::Io);
            };
            let stage = parent.join(&stage_name);
            let real = std::path::PathBuf::from(stage.to_string());
            let canceller = self.canceller();
            let cancelled = move || canceller.is_cancelled();
            match copy_to_stage(&origin, &real, progress, &cancelled) {
                Ok(()) => {
                    staged = Some(stage);
                    break;
                }
                Err(Made::Io(e)) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    // A leftover of an earlier cut: it is not ours to remove.
                }
                Err(e) => {
                    if let Err(_cleanup) = std::fs::remove_file(&real) {}
                    return Err(match e {
                        Made::Wider => FsError::PermissionDenied(to.clone()),
                        Made::Cancelled => FsError::Interrupted,
                        Made::Io(e) => match e.kind() {
                            std::io::ErrorKind::StorageFull => FsError::NoSpace(to.clone()),
                            _ => io_error(&e, from),
                        },
                    });
                }
            }
        }
        let Some(stage) = staged else {
            return Err(FsError::Exists(to.clone()));
        };
        let mode = if replace {
            RenameMode::ReplaceFile
        } else {
            RenameMode::NoReplace
        };
        let done = self
            .sync(&stage)
            .and_then(|()| self.rename(&stage, to, mode));
        match done {
            Ok(stamp) => Ok(stamp),
            Err(e) => {
                if e != FsError::Interrupted
                    && let Err(_cleanup) = std::fs::remove_file(stage.to_string())
                {}
                Err(e)
            }
        }
    }

    fn sync(&mut self, path: &Path) -> Result<(), FsError> {
        self.guard(path)?;
        self.stat(path)?;
        let target = std::path::PathBuf::from(path.to_string());
        // The file (or folder) itself, then the folder that holds it: a new name is durable
        // only once its folder is (#849).
        let flush = |what: &std::path::Path| {
            match std::fs::File::open(what).and_then(|f| f.sync_all()) {
                Ok(()) => Ok(()),
                // A place without a flush call (a network share through gvfs-fuse): what was
                // written there is acknowledged by the server when the write returns.
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::Unsupported | std::io::ErrorKind::InvalidInput
                    ) =>
                {
                    Ok(())
                }
                Err(e) => Err(io_error(&e, path)),
            }
        };
        // A link has no data of its own to flush (opening it would follow it, perhaps to
        // nothing): only the folder that holds its name.
        if !std::fs::symlink_metadata(&target).is_ok_and(|m| m.file_type().is_symlink()) {
            flush(&target)?;
        }
        match target.parent() {
            Some(parent) => flush(parent),
            None => Ok(()),
        }
    }

    fn rename(&mut self, from: &Path, to: &Path, mode: RenameMode) -> Result<Stamp, FsError> {
        self.guard(from)?;
        self.guard(to)?;
        if from.is_root() || to.is_root() {
            return Err(FsError::IsRoot);
        }
        let source = self.stat(from)?;
        if from == to {
            return Ok(source.stamp);
        }
        self.parent_folder(to)?;
        if source.kind == EntryKind::Folder && to.starts_with(from) {
            return Err(FsError::IntoItself(to.clone()));
        }
        if mode == RenameMode::NoReplace {
            if self.cancellable_is_cancelled() {
                return Err(FsError::Interrupted);
            }
            if convert::file(from).is_native() && convert::file(to).is_native() {
                let src = std::path::PathBuf::from(from.to_string());
                let dst = std::path::PathBuf::from(to.to_string());
                match rustix::fs::renameat_with(
                    rustix::fs::CWD,
                    &src,
                    rustix::fs::CWD,
                    &dst,
                    rustix::fs::RenameFlags::NOREPLACE,
                ) {
                    Ok(()) => return Ok(self.stat(to)?.stamp),
                    Err(rustix::io::Errno::EXIST) => return Err(FsError::Exists(to.clone())),
                    Err(rustix::io::Errno::NOENT) => return Err(FsError::NotFound(from.clone())),
                    Err(rustix::io::Errno::NOTDIR) => {
                        return Err(FsError::NotAFolder(to.parent().unwrap_or_else(Path::root)));
                    }
                    Err(
                        rustix::io::Errno::ACCESS
                        | rustix::io::Errno::PERM
                        | rustix::io::Errno::ROFS,
                    ) => return Err(FsError::PermissionDenied(to.clone())),
                    Err(rustix::io::Errno::NOSPC) => return Err(FsError::NoSpace(to.clone())),
                    // Cross-device or filesystems without RENAME_NOREPLACE (e.g. GVFS FUSE):
                    // fall back to GIO below.
                    Err(
                        rustix::io::Errno::XDEV
                        | rustix::io::Errno::NOSYS
                        | rustix::io::Errno::OPNOTSUPP
                        | rustix::io::Errno::INVAL,
                    ) => {}
                    Err(e) => return Err(io_error(&std::io::Error::from(e), to)),
                }
            }
        }
        let mut flags =
            gio::FileCopyFlags::NOFOLLOW_SYMLINKS | gio::FileCopyFlags::NO_FALLBACK_FOR_MOVE;
        if let Some(there) = self.exists(to)? {
            match mode {
                RenameMode::NoReplace => return Err(FsError::Exists(to.clone())),
                RenameMode::ReplaceFile => {
                    if source.kind == EntryKind::Folder {
                        return Err(FsError::Exists(to.clone()));
                    }
                    if there.kind == EntryKind::Folder {
                        return Err(FsError::NotAFile(to.clone()));
                    }
                    flags |= gio::FileCopyFlags::OVERWRITE;
                }
            }
        }
        convert::file(from)
            .move_(
                &convert::file(to),
                flags,
                self.token(),
                None::<&mut dyn FnMut(i64, i64)>,
            )
            .map_err(|e| map(&e, to))?;
        Ok(self.stat(to)?.stamp)
    }

    fn remove(&mut self, path: &Path) -> Result<(), FsError> {
        self.guard(path)?;
        if path.is_root() {
            return Err(FsError::IsRoot);
        }
        self.stat(path)?;
        convert::file(path)
            .delete(self.token())
            .map_err(|e| map(&e, path))
    }

    fn compare(&self, a: &Path, b: &Path) -> Result<Comparison, FsError> {
        self.guard(a)?;
        self.guard(b)?;
        let (left, right) = (self.stat(a)?, self.stat(b)?);
        for (entry, path) in [(&left, a), (&right, b)] {
            if entry.kind != EntryKind::File {
                return Err(FsError::NotAFile(path.clone()));
            }
        }
        if left.size != right.size {
            return Ok(Comparison::Different);
        }
        let open = |path: &Path| {
            convert::file(path)
                .read(self.token())
                .map(|stream| stream.into_read())
                .map_err(|e| map(&e, path))
        };
        let (mut x, mut y) = (open(a)?, open(b)?);
        let (mut bx, mut by) = (vec![0u8; 64 * 1024], vec![0u8; 64 * 1024]);
        loop {
            let nx = fill(&mut x, &mut bx).map_err(|e| io_error(&e, a))?;
            let ny = fill(&mut y, &mut by).map_err(|e| io_error(&e, b))?;
            if nx != ny || bx.get(..nx) != by.get(..ny) {
                return Ok(Comparison::Different);
            }
            if nx == 0 {
                return Ok(Comparison::Identical);
            }
        }
    }
}

/// Reads until `buf` is full or the stream ends; returns how many bytes.
fn fill(reader: &mut impl Read, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut filled = 0;
    while let Some(rest) = buf.get_mut(filled..) {
        if rest.is_empty() {
            break;
        }
        let n = reader.read(rest)?;
        if n == 0 {
            break;
        }
        filled = filled.saturating_add(n);
    }
    Ok(filled)
}

fn io_error(error: &std::io::Error, path: &Path) -> FsError {
    match error.kind() {
        std::io::ErrorKind::NotFound => FsError::NotFound(path.clone()),
        std::io::ErrorKind::PermissionDenied => FsError::PermissionDenied(path.clone()),
        std::io::ErrorKind::Interrupted => FsError::Interrupted,
        _ => FsError::Io,
    }
}

enum Made {
    /// The volume has no permission bits and gave a file wider than the one it replaces.
    Wider,
    /// The caller (or the adapter's cancel switch) stopped the copy.
    Cancelled,
    Io(std::io::Error),
}

impl From<std::io::Error> for Made {
    fn from(e: std::io::Error) -> Made {
        Made::Io(e)
    }
}

/// Creates `target` private, gives it `like`'s group and extended attributes, then its access
/// bits, and returns it with the full mode to restore once the bytes are in. Nothing has been
/// written when this returns: the file is never wider than `like`.
fn open_like(
    target: &std::path::Path,
    like: &std::path::Path,
) -> Result<(std::fs::File, u32), Made> {
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};

    let model = std::fs::symlink_metadata(like)?;
    let wanted = model.permissions().mode() & 0o7777;
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(target)?;
    // The group first: giving a file away clears its set-id bits, so the mode comes last. A
    // group the person is not in is refused by the system and the file keeps the folder's.
    if let Err(_not_ours) = std::os::unix::fs::fchown(&file, None, Some(model.gid())) {}
    copy_attributes(like, target);
    let current = file.metadata()?.permissions().mode() & 0o7777;
    if current != wanted {
        let set = file.set_permissions(std::fs::Permissions::from_mode(wanted & 0o777));
        let now = file.metadata()?.permissions().mode() & 0o7777;
        match set {
            Ok(()) => {}
            // A volume with no permission bits: acceptable only if it is no wider.
            Err(_) if now & !wanted & 0o777 == 0 => {}
            Err(e) => return Err(Made::Io(e)),
        }
        if now & !wanted & 0o777 != 0 {
            return Err(Made::Wider);
        }
    }
    Ok((file, wanted))
}

/// A write by an ordinary user clears the set-id bits; they widen nobody's access, so they come
/// back once the bytes are in (the access bits were right before the first byte).
fn restore_mode(file: &std::fs::File, wanted: u32) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    if wanted & 0o7000 != 0 && file.metadata()?.permissions().mode() & 0o7777 != wanted {
        file.set_permissions(std::fs::Permissions::from_mode(wanted))?;
    }
    Ok(())
}

/// Creates `target` like `like`, then writes `data`.
fn make_like(target: &std::path::Path, data: &[u8], like: &std::path::Path) -> Result<(), Made> {
    use std::io::Write;
    let (mut file, wanted) = open_like(target, like)?;
    file.write_all(data)?;
    file.flush()?;
    restore_mode(&file, wanted)?;
    Ok(())
}

/// Copies the file or link `from` to the new name `stage`, in chunks of [`COPY_CHUNK`], keeping
/// its mode, group, extended attributes and modification time. `progress` gets the bytes so far
/// after each chunk; `false` stops. A link is made again as a link.
fn copy_to_stage(
    from: &std::path::Path,
    stage: &std::path::Path,
    progress: &mut dyn FnMut(Size) -> bool,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), Made> {
    use std::io::{Read, Write};
    let model = std::fs::symlink_metadata(from)?;
    if model.file_type().is_symlink() {
        std::os::unix::fs::symlink(std::fs::read_link(from)?, stage)?;
        let mtime = model.modified()?;
        let since = mtime
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        // A link's own time, where the system can set it (utimensat without following).
        if let Err(_unsupported) = gio::File::for_path(stage).set_attribute_uint64(
            "time::modified",
            since,
            gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS,
            gio::Cancellable::NONE,
        ) {}
        return if progress(Size::new(0)) {
            Ok(())
        } else {
            Err(Made::Cancelled)
        };
    }
    let mut source = std::fs::File::open(from)?;
    let (mut out, wanted) = open_like(stage, from)?;
    let mut buffer = vec![0u8; usize::try_from(COPY_CHUNK).unwrap_or(1 << 20)];
    let mut copied: u64 = 0;
    loop {
        if cancelled() {
            return Err(Made::Cancelled);
        }
        let n = source.read(&mut buffer)?;
        let Some(chunk) = buffer.get(..n).filter(|c| !c.is_empty()) else {
            break;
        };
        out.write_all(chunk)?;
        copied = copied.saturating_add(u64::try_from(n).unwrap_or(0));
        if !progress(Size::new(copied)) {
            return Err(Made::Cancelled);
        }
    }
    if copied == 0 && !progress(Size::new(0)) {
        return Err(Made::Cancelled);
    }
    out.flush()?;
    restore_mode(&out, wanted)?;
    out.set_modified(model.modified()?)?;
    Ok(())
}

/// Copies the extended attributes of `from` to `to`, as far as the person may set them.
fn copy_attributes(from: &std::path::Path, to: &std::path::Path) {
    let source = gio::File::for_path(from);
    let Ok(info) = source.query_info(
        "xattr::*,xattr-sys::*",
        gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS,
        gio::Cancellable::NONE,
    ) else {
        return;
    };
    let dest = gio::File::for_path(to);
    for name in info.list_attributes(None) {
        let Some(value) = info.attribute_string(&name) else {
            continue;
        };
        // A label or attribute the system refuses to carry over is dropped.
        if let Err(_refused) = dest.set_attribute_string(
            &name,
            &value,
            gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS,
            gio::Cancellable::NONE,
        ) {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::MetadataExt;
    use std::sync::{Arc, Barrier};

    fn port_path(p: &std::path::Path) -> Path {
        Path::parse(p.to_str().expect("utf-8 temp path")).expect("valid port path")
    }

    #[test]
    fn fh1_local_noreplace_atomic_never_overwrites_existing_target() {
        let dir = tempfile::tempdir().expect("tempdir");
        let src_real = dir.path().join("src.txt");
        let dst_real = dir.path().join("dst.txt");
        std::fs::write(&src_real, b"new-bytes").expect("write src");
        std::fs::write(&dst_real, b"original-bytes").expect("write dst");
        let original_ino = std::fs::metadata(&dst_real).expect("stat dst").ino();

        let src = port_path(&src_real);
        let dst = port_path(&dst_real);
        let mut fs = GioFs::new();

        // Existing target is refused atomically with Exists and stays byte- and inode-identical.
        assert_eq!(
            fs.rename(&src, &dst, RenameMode::NoReplace),
            Err(FsError::Exists(dst.clone()))
        );
        assert_eq!(
            std::fs::read(&dst_real).expect("read dst"),
            b"original-bytes"
        );
        assert_eq!(
            std::fs::metadata(&dst_real).expect("stat dst").ino(),
            original_ino
        );
        assert_eq!(std::fs::read(&src_real).expect("read src"), b"new-bytes");

        // Moving onto a fresh target succeeds.
        let fresh_real = dir.path().join("fresh.txt");
        let fresh = port_path(&fresh_real);
        assert!(fs.rename(&src, &fresh, RenameMode::NoReplace).is_ok());
        assert_eq!(
            std::fs::read(&fresh_real).expect("read fresh"),
            b"new-bytes"
        );
        assert!(!src_real.exists());

        // Concurrent race: a contender creating `dst` while `NoReplace` runs can never have its
        // target silently overwritten.
        for round in 0..64u32 {
            let race_src = dir.path().join(format!("race-src-{round}"));
            let race_dst = dir.path().join(format!("race-dst-{round}"));
            std::fs::write(&race_src, b"mover").expect("write race src");
            let barrier = Arc::new(Barrier::new(2));
            let b2 = Arc::clone(&barrier);
            let dst_for_thread = race_dst.clone();
            let handle = std::thread::spawn(move || {
                b2.wait();
                let _ = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&dst_for_thread)
                    .and_then(|mut f| std::io::Write::write_all(&mut f, b"contender"));
            });
            let src_p = port_path(&race_src);
            let dst_p = port_path(&race_dst);
            barrier.wait();
            let outcome = fs.rename(&src_p, &dst_p, RenameMode::NoReplace);
            handle.join().expect("contender thread");
            match outcome {
                Ok(_) => {
                    assert_eq!(std::fs::read(&race_dst).expect("read dst"), b"mover");
                    assert!(!race_src.exists());
                }
                Err(FsError::Exists(_)) => {
                    assert_eq!(std::fs::read(&race_dst).expect("read dst"), b"contender");
                    assert_eq!(std::fs::read(&race_src).expect("read src"), b"mover");
                }
                Err(other) => panic!("unexpected rename error on round {round}: {other:?}"),
            }
        }
    }
}
