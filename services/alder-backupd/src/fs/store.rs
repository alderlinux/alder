//! [`FsStore`]: a run carried out on real directories.

use std::cell::RefCell;
use std::fs;
use std::io;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path as StdPath, PathBuf};

use alder_backup::exclude::Exclusions;
use alder_backup::layout::{CURRENT, HOME, INCOMING, MANIFEST};
use alder_backup::listing::{Listing, NodeKind};
use alder_backup::manifest;
use alder_backup::plan::{BackupStep, RestoreStep};
use alder_backup::run::{BackupCommand, Fault};
use alder_backup::store::{Store, Walk};
use alder_fileops::Path;
use rustix::fs::{CWD, RenameFlags, renameat_with, syncfs};

use super::copy::{Side, copy_file, write_fault};
use super::lock::{DestinationLock, LockError};
use super::trash::move_to_trash;
use super::walk::walk;

/// Home, and one computer's folder on a location (`<location>/Alder Backup/<computer>`).
pub struct FsStore {
    home: PathBuf,
    backup: PathBuf,
    trash: PathBuf,
    exclusions: Exclusions,
    /// Folder modes to set once the folder is full: a read-only folder cannot be filled.
    modes: Vec<(PathBuf, u32)>,
    skipped: RefCell<Vec<String>>,
    /// Exclusive destination lock held for the full backup/restore lifecycle (FH3).
    lock: Option<DestinationLock>,
}

fn join(base: &StdPath, path: &Path) -> PathBuf {
    path.names()
        .iter()
        .fold(base.to_path_buf(), |p, n| p.join(n.as_str()))
}

fn sync_dir(dir: &StdPath) -> io::Result<()> {
    fs::File::open(dir)?.sync_all()
}

fn sync_tree(dir: &StdPath) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            sync_tree(&entry.path())?;
        }
    }
    sync_dir(dir)
}

/// Flushes the filesystem holding `dir` in a single `syncfs(2)` call (falling back to walking
/// directories if `syncfs` is unsupported on the target filesystem).
fn sync_fs(dir: &StdPath) -> io::Result<()> {
    let f = fs::File::open(dir)?;
    match syncfs(&f) {
        Ok(()) => Ok(()),
        Err(rustix::io::Errno::NOSYS | rustix::io::Errno::OPNOTSUPP) => sync_tree(dir),
        Err(e) => Err(io::Error::from(e)),
    }
}

fn remove_tree(dir: &StdPath) -> io::Result<()> {
    match fs::remove_dir_all(dir) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => {
            // Folders restored read-only must be opened up to be removed.
            make_writable(dir);
            fs::remove_dir_all(dir)
        }
        _ => Ok(()),
    }
}

fn make_writable(dir: &StdPath) {
    fs::set_permissions(dir, fs::Permissions::from_mode(0o755)).unwrap_or_default();
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                make_writable(&e.path());
            }
        }
    }
}

impl FsStore {
    /// `home` is Home, `backup` the computer's folder on the location, `trash` the user's Trash
    /// folder (the one holding `files` and `info`), `exclusions` what a walk of Home does not enter.
    pub fn new(home: PathBuf, backup: PathBuf, trash: PathBuf, exclusions: Exclusions) -> Self {
        Self {
            home,
            backup,
            trash,
            exclusions,
            modes: Vec::new(),
            skipped: RefCell::new(Vec::new()),
            lock: None,
        }
    }

    /// Attaches an already-acquired exclusive destination lock to this store (FH3).
    #[must_use]
    pub fn with_lock(mut self, lock: DestinationLock) -> Self {
        self.lock = Some(lock);
        self
    }

    /// Acquires the exclusive destination lock on `<backup>/.alder-backup.lock` if not already held.
    pub fn lock(&mut self) -> Result<(), LockError> {
        if self.lock.is_none() {
            self.lock = Some(DestinationLock::acquire(&self.backup)?);
        }
        Ok(())
    }

    fn ensure_lock(&mut self) -> Result<(), Fault> {
        self.lock().map_err(|err| match err {
            LockError::Busy(_) => Fault::Busy,
            LockError::Io(e) => write_fault(&e, Fault::LocationFull, Fault::LocationRemoved),
        })
    }

    fn incoming_home(&self) -> PathBuf {
        self.backup.join(INCOMING).join(HOME)
    }

    fn current_home(&self) -> PathBuf {
        self.backup.join(CURRENT).join(HOME)
    }

    /// Names the walks could not take (not UTF-8, or a folder that could not be read).
    pub fn skipped(&self) -> Vec<String> {
        self.skipped.borrow().clone()
    }

    fn exchange(&self) -> Result<(), Fault> {
        let incoming = self.backup.join(INCOMING);
        let current = self.backup.join(CURRENT);
        let swapped = if current.exists() {
            renameat_with(CWD, &incoming, CWD, &current, RenameFlags::EXCHANGE)
                .map_err(io::Error::from)
        } else {
            fs::rename(&incoming, &current)
        };
        swapped.map_err(|e| write_fault(&e, Fault::LocationFull, Fault::LocationRemoved))?;
        // The name a person browses: it never moves, the folder it points into is what swaps.
        let stable = self.backup.join(HOME);
        if stable.symlink_metadata().is_err() {
            symlink(format!("{CURRENT}/{HOME}"), &stable).unwrap_or_default();
        }
        sync_dir(&self.backup).unwrap_or_default();
        Ok(())
    }

    fn commit(&mut self) -> Result<(), Fault> {
        self.ensure_lock()?;
        let gone = |e: io::Error| write_fault(&e, Fault::LocationFull, Fault::LocationRemoved);
        let mut modes = std::mem::take(&mut self.modes);
        modes.sort_by_key(|(p, _)| std::cmp::Reverse(p.as_os_str().len()));
        for (dir, mode) in modes {
            fs::set_permissions(&dir, fs::Permissions::from_mode(mode)).map_err(gone)?;
        }
        sync_fs(&self.backup.join(INCOMING)).map_err(gone)?;
        self.exchange()
    }
}

impl Walk for FsStore {
    fn home(&self) -> Result<Listing, Fault> {
        walk(&self.home, Some(&self.exclusions), &self.skipped)
            .ok()
            .ok_or(Fault::WriteFailed)
    }

    fn last(&self) -> Result<Listing, Fault> {
        self.last_checked(&readable)
    }
}

/// Whether this user can read `path` (`access(2)`: the real user, as a restore will be).
fn readable(path: &StdPath) -> bool {
    rustix::fs::access(path, rustix::fs::Access::READ_OK).is_ok()
}

impl FsStore {
    /// The backup's tree. A folder or file this user cannot read is [`Fault::NotReadable`], named
    /// by its path inside `Home`: a restore from a partial listing would quietly leave things out.
    /// `can_read` is a seam for tests (root reads everything).
    pub(crate) fn last_checked(
        &self,
        can_read: &dyn Fn(&StdPath) -> bool,
    ) -> Result<Listing, Fault> {
        let base = self.current_home();
        let skipped = RefCell::new(Vec::new());
        let listing = match walk(&base, None, &skipped) {
            Ok(l) => l,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Listing::default()),
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
                return Err(Fault::NotReadable(Path::root()));
            }
            Err(_) => return Err(Fault::LocationRemoved),
        };
        let inside = |p: &StdPath| {
            p.strip_prefix(&base)
                .ok()
                .and_then(|r| Path::parse(&format!("/{}", r.to_string_lossy())).ok())
        };
        if let Some(first) = skipped
            .borrow()
            .iter()
            .filter_map(|s| inside(StdPath::new(s)))
            .min()
        {
            return Err(Fault::NotReadable(first));
        }
        let blocked = listing
            .nodes()
            .iter()
            .filter(|n| matches!(n.kind, NodeKind::File | NodeKind::Folder))
            .map(|n| n.path.clone())
            .filter(|p| !can_read(&join(&base, p)))
            .min();
        match blocked {
            Some(p) => Err(Fault::NotReadable(p)),
            None => {
                let stamps = fs::read(self.backup.join(CURRENT).join(MANIFEST))
                    .ok()
                    .and_then(|bytes| manifest::parse(&bytes).ok())
                    .map(|m| m.files)
                    .unwrap_or_default();
                Ok(listing.with_stamps(&stamps))
            }
        }
    }
}

impl Store for FsStore {
    fn backup(&mut self, command: &BackupCommand) -> Result<(), Fault> {
        let dest = |e: io::Error| write_fault(&e, Fault::LocationFull, Fault::LocationRemoved);
        match command {
            BackupCommand::Prepare => {
                self.ensure_lock()?;
                self.modes.clear();
                remove_tree(&self.backup.join(INCOMING)).map_err(dest)?;
                fs::create_dir_all(self.incoming_home()).map_err(dest)
            }
            BackupCommand::Step(step) => {
                let target = join(&self.incoming_home(), step_path(step));
                match step {
                    BackupStep::MakeFolder { mode, .. } => {
                        fs::create_dir(&target).map_err(dest)?;
                        self.modes.push((target, *mode));
                        Ok(())
                    }
                    BackupStep::Link { path, .. } => {
                        fs::hard_link(join(&self.current_home(), path), &target).map_err(dest)
                    }
                    BackupStep::Copy {
                        path, mtime, mode, ..
                    } => copy_file(&join(&self.home, path), &target, *mode, mtime.millis())
                        .map_err(|side| match side {
                            Side::Source(_) => Fault::Unreadable(path.clone()),
                            Side::Destination(e) => dest(e),
                        }),
                    BackupStep::StoreLink { target: to, .. } => symlink(to, &target).map_err(dest),
                }
            }
            BackupCommand::WriteManifest { text } => {
                let file = self.backup.join(INCOMING).join(MANIFEST);
                fs::write(&file, text).map_err(dest)
            }
            BackupCommand::Commit => self.commit(),
            BackupCommand::RemoveOld | BackupCommand::Discard => {
                remove_tree(&self.backup.join(INCOMING)).map_err(dest)
            }
        }
    }

    fn restore(&mut self, step: &RestoreStep) -> Result<(), Fault> {
        self.ensure_lock()?;
        let home = |e: io::Error| write_fault(&e, Fault::HomeFull, Fault::WriteFailed);
        let target = join(&self.home, step.path());
        match step {
            RestoreStep::Skip { .. } => Ok(()),
            RestoreStep::MoveToTrash { .. } => move_to_trash(&self.trash, &target)
                .ok()
                .ok_or(Fault::WriteFailed),
            RestoreStep::MakeFolder { mode, .. } => {
                match fs::create_dir(&target) {
                    Ok(()) => self.modes.push((target, *mode)),
                    // A folder that is already there is present, not an error (#709): what
                    // it holds is for the plan to decide, and its mode is the user's.
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists && target.is_dir() => {}
                    Err(e) => return Err(home(e)),
                }
                Ok(())
            }
            RestoreStep::AddLink { target: to, .. } => symlink(to, &target).map_err(home),
            RestoreStep::Add {
                path, mtime, mode, ..
            } => copy_file(
                &join(&self.current_home(), path),
                &target,
                *mode,
                mtime.millis(),
            )
            .map_err(|side| match side {
                Side::Source(_) => Fault::Unreadable(path.clone()),
                Side::Destination(e) => home(e),
            }),
        }
    }

    fn finish(&mut self) -> Result<(), Fault> {
        let mut modes = std::mem::take(&mut self.modes);
        modes.sort_by_key(|(p, _)| std::cmp::Reverse(p.as_os_str().len()));
        for (dir, mode) in modes {
            fs::set_permissions(&dir, fs::Permissions::from_mode(mode))
                .ok()
                .ok_or(Fault::WriteFailed)?;
        }
        sync_fs(&self.home).ok().ok_or(Fault::WriteFailed)?;
        Ok(())
    }
}

fn step_path(step: &BackupStep) -> &Path {
    step.path()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn folder_step(path: &str) -> RestoreStep {
        RestoreStep::MakeFolder {
            path: Path::parse(path).unwrap(),
            mode: 0o755,
        }
    }

    proptest! {
        /// #709: making a folder that Home already has is not an error, whatever subset of the
        /// chain is there, and nothing in it is touched.
        #[test]
        fn making_a_folder_that_exists_is_not_an_error(present in 0usize..4) {
            let dir = tempfile::tempdir().unwrap();
            let home = dir.path().join("h");
            fs::create_dir_all(&home).unwrap();
            let chain = ["/a", "/a/b", "/a/b/c", "/a/b/c/d"];
            for p in &chain[..present] {
                fs::create_dir_all(join(&home, &Path::parse(p).unwrap())).unwrap();
            }
            fs::write(home.join("a/keep"), "x").ok();
            let mut store = FsStore::new(
                home.clone(), dir.path().join("pc"), dir.path().join("t"), Exclusions::defaults(),
            );
            for p in chain {
                prop_assert_eq!(store.restore(&folder_step(p)), Ok(()));
            }
            prop_assert!(home.join("a/b/c/d").is_dir());
            if present > 0 {
                prop_assert_eq!(fs::read_to_string(home.join("a/keep")).unwrap(), "x");
            }
        }
    }

    #[test]
    fn a_file_where_a_folder_goes_is_still_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("h");
        fs::create_dir_all(&home).unwrap();
        fs::write(home.join("a"), "x").unwrap();
        let mut store = FsStore::new(
            home,
            dir.path().join("pc"),
            dir.path().join("t"),
            Exclusions::defaults(),
        );
        assert_eq!(store.restore(&folder_step("/a")), Err(Fault::WriteFailed));
    }

    #[test]
    fn a_backup_with_something_unreadable_is_named_before_a_restore_writes() {
        let dir = tempfile::tempdir().unwrap();
        let backup = dir.path().join("pc");
        let home = backup.join("current").join("Home");
        fs::create_dir_all(home.join("b")).unwrap();
        fs::write(home.join("b/secret"), "x").unwrap();
        fs::write(home.join("a"), "x").unwrap();
        let store = FsStore::new(
            dir.path().join("h"),
            backup,
            dir.path().join("t"),
            Exclusions::defaults(),
        );
        assert!(store.last_checked(&|_| true).is_ok());
        let closed = |p: &StdPath| !p.ends_with("b/secret");
        assert_eq!(
            store.last_checked(&closed),
            Err(Fault::NotReadable(Path::parse("/b/secret").unwrap()))
        );
        // The first of several, in path order, so the answer does not change between runs.
        assert_eq!(
            store.last_checked(&|p| !(p.ends_with("a") || p.ends_with("b/secret"))),
            Err(Fault::NotReadable(Path::parse("/a").unwrap()))
        );
    }
}
