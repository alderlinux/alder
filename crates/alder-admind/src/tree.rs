use std::collections::HashMap;
use std::io::Read;
use std::os::fd::{AsFd, OwnedFd};
use std::path::Path;

use alder_admin::{EtcPath, Granted, Meta, Stat, TempId, Tree, TreeError, WriteFile};
use rustix::fs::{
    AtFlags, FileType, Gid, Mode, OFlags, ResolveFlags, Uid, XattrFlags, fchmod, fchown, fgetxattr,
    fsetxattr, fstat, fsync, mkdirat, openat, openat2, renameat, unlinkat,
};
use rustix::io::Errno;

/// The only attribute copied: the SELinux label.
const LABEL: &str = "security.selinux";

/// Every path is resolved from the one directory fd, never leaving it and never through a link.
fn resolve() -> ResolveFlags {
    ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_MAGICLINKS
}

struct Temp {
    folder: Vec<String>,
    name: String,
    dir: OwnedFd,
    file: OwnedFd,
}

/// The tree below `/etc` (or a fixture directory), opened once.
pub struct RealTree {
    root: OwnedFd,
    temps: HashMap<u64, Temp>,
    next: u64,
}

/// A link met (`ELOOP` from `RESOLVE_NO_SYMLINKS`) is [`TreeError::Link`]; anything else is a
/// failure, and the errno is logged because the caller only learns "failed".
fn link_or_failed(step: &'static str) -> impl Fn(Errno) -> TreeError {
    move |e| {
        if e == Errno::LOOP {
            TreeError::Link
        } else {
            tracing::warn!("tree: {step}: {e}");
            TreeError::Failed
        }
    }
}

/// Logs a failure at `step` and passes the errno on.
fn seen(step: &str, e: Errno) -> Errno {
    if e != Errno::NOENT && e != Errno::LOOP {
        tracing::warn!("tree: {step}: {e}");
    }
    e
}

fn failed(step: &str, e: impl std::fmt::Display) -> TreeError {
    tracing::warn!("tree: {step}: {e}");
    TreeError::Failed
}

impl RealTree {
    /// Opens `root`, which is `/etc` on a real system.
    pub fn open(root: &Path) -> Result<Self, std::io::Error> {
        let fd = rustix::fs::open(
            root,
            OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
        )?;
        Ok(Self {
            root: fd,
            temps: HashMap::new(),
            next: 0,
        })
    }

    fn relative(parts: &[String]) -> String {
        if parts.is_empty() {
            ".".to_owned()
        } else {
            parts.join("/")
        }
    }

    fn open_at(&self, parts: &[String], flags: OFlags, mode: Mode) -> Result<OwnedFd, Errno> {
        openat2(
            &self.root,
            Self::relative(parts).as_str(),
            flags | OFlags::CLOEXEC,
            mode,
            resolve(),
        )
    }

    fn open_folder(&self, parts: &[String]) -> Result<OwnedFd, Errno> {
        self.open_at(parts, OFlags::RDONLY | OFlags::DIRECTORY, Mode::empty())
    }

    /// The regular file at `parts`, opened for reading, or what is there instead.
    fn open_regular(&self, parts: &[String]) -> Result<Option<OwnedFd>, Errno> {
        let probe = self
            .open_at(parts, OFlags::PATH, Mode::empty())
            .map_err(|e| seen("open probe", e))?;
        let st = fstat(&probe).map_err(|e| seen("stat probe", e))?;
        if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile {
            return Ok(None);
        }
        // Opened again, now that it is known to be a regular file (no device or pipe is opened).
        let file = self
            .open_at(
                parts,
                OFlags::RDONLY | OFlags::NONBLOCK | OFlags::NOCTTY,
                Mode::empty(),
            )
            .map_err(|e| seen("open file", e))?;
        let again = fstat(&file).map_err(|e| seen("stat file", e))?;
        if FileType::from_raw_mode(again.st_mode) != FileType::RegularFile
            || again.st_ino != st.st_ino
            || again.st_dev != st.st_dev
        {
            return Ok(None);
        }
        Ok(Some(file))
    }
}

fn label_of(fd: &OwnedFd) -> Option<Vec<u8>> {
    let mut buf = vec![0u8; 512];
    match fgetxattr(fd, LABEL, &mut buf) {
        Ok(n) => {
            buf.truncate(n);
            Some(buf)
        }
        Err(_) => None,
    }
}

impl Tree for RealTree {
    fn stat(&mut self, _g: &Granted<WriteFile>, path: &EtcPath) -> Result<Stat, TreeError> {
        let parts = path.components();
        let mut missing = 0usize;
        for i in 1..parts.len() {
            if missing > 0 {
                missing = missing.saturating_add(1);
                continue;
            }
            match self.open_folder(parts.get(..i).unwrap_or(&[])) {
                Ok(_) => {}
                Err(e) if e == Errno::NOENT => missing = 1,
                Err(e) if e == Errno::NOTDIR => return Ok(Stat::NotAFile),
                Err(e) => return Err(link_or_failed("check folder")(e)),
            }
        }
        if missing > 0 {
            return Ok(Stat::Missing {
                missing_folders: missing,
            });
        }
        match self.open_regular(parts) {
            Ok(Some(file)) => {
                let st = fstat(&file).map_err(link_or_failed("site1"))?;
                Ok(Stat::File(Meta {
                    uid: st.st_uid,
                    gid: st.st_gid,
                    mode: st.st_mode & 0o7777,
                    label: label_of(&file),
                }))
            }
            Ok(None) => Ok(Stat::NotAFile),
            Err(e) if e == Errno::NOENT => Ok(Stat::Missing { missing_folders: 0 }),
            Err(e) if e == Errno::NOTDIR => Ok(Stat::NotAFile),
            Err(e) => Err(link_or_failed("open file")(e)),
        }
    }

    fn read(
        &mut self,
        _g: &Granted<WriteFile>,
        path: &EtcPath,
        max: usize,
    ) -> Result<Vec<u8>, TreeError> {
        let file = self
            .open_regular(path.components())
            .map_err(link_or_failed("site2"))?
            .ok_or(TreeError::Failed)?;
        let mut out = Vec::new();
        std::fs::File::from(file)
            .take((max as u64).saturating_add(1))
            .read_to_end(&mut out)
            .map_err(|_e| TreeError::Failed)?;
        Ok(out)
    }

    fn make_folder(&mut self, _g: &Granted<WriteFile>, path: &EtcPath) -> Result<(), TreeError> {
        let parts = path.components();
        let (_, folders) = parts.split_last().ok_or(TreeError::Failed)?;
        let (name, above) = folders.split_last().ok_or(TreeError::Failed)?;
        let parent = self.open_folder(above).map_err(link_or_failed("site3"))?;
        mkdirat(&parent, name.as_str(), Mode::from_raw_mode(0o755))
            .map_err(|e| failed("make folder", e))
    }

    fn create_temp(
        &mut self,
        _g: &Granted<WriteFile>,
        path: &EtcPath,
        meta: &Meta,
    ) -> Result<TempId, TreeError> {
        let parts = path.components();
        let (_, folder) = parts.split_last().ok_or(TreeError::Failed)?;
        let dir = self.open_folder(folder).map_err(link_or_failed("site4"))?;
        self.next = self.next.saturating_add(1);
        let name = format!(".alder-admin.{}.{}.tmp", std::process::id(), self.next);
        let file = openat(
            &dir,
            name.as_str(),
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::from_raw_mode(0o600),
        )
        .map_err(|e| failed("create temp", e))?;
        let made = (|| -> Result<(), (&'static str, Errno)> {
            fchown(
                &file,
                Some(Uid::from_raw(meta.uid)),
                Some(Gid::from_raw(meta.gid)),
            )
            .map_err(|e| ("set owner", e))?;
            if let Some(label) = &meta.label {
                fsetxattr(&file, LABEL, label, XattrFlags::empty())
                    .map_err(|e| ("set label", e))?;
            }
            fchmod(&file, Mode::from_raw_mode(meta.mode & 0o7777)).map_err(|e| ("set mode", e))
        })();
        if let Err((step, e)) = made {
            unlinkat(&dir, name.as_str(), AtFlags::empty()).unwrap_or_default();
            return Err(failed(step, e));
        }
        self.temps.insert(
            self.next,
            Temp {
                folder: folder.to_vec(),
                name,
                dir,
                file,
            },
        );
        Ok(TempId(self.next))
    }

    fn write_temp(
        &mut self,
        _g: &Granted<WriteFile>,
        temp: TempId,
        bytes: &[u8],
    ) -> Result<(), TreeError> {
        let t = self.temps.get(&temp.0).ok_or(TreeError::Failed)?;
        let mut rest = bytes;
        while !rest.is_empty() {
            let n = rustix::io::write(t.file.as_fd(), rest).map_err(|e| failed("write", e))?;
            if n == 0 {
                return Err(TreeError::Failed);
            }
            rest = rest.get(n..).unwrap_or(&[]);
        }
        Ok(())
    }

    fn sync_temp(&mut self, _g: &Granted<WriteFile>, temp: TempId) -> Result<(), TreeError> {
        let t = self.temps.get(&temp.0).ok_or(TreeError::Failed)?;
        fsync(&t.file).map_err(|e| failed("sync file", e))
    }

    fn rename_temp(
        &mut self,
        _g: &Granted<WriteFile>,
        temp: TempId,
        path: &EtcPath,
    ) -> Result<(), TreeError> {
        let t = self.temps.get(&temp.0).ok_or(TreeError::Failed)?;
        let (name, folder) = path.components().split_last().ok_or(TreeError::Failed)?;
        if folder != t.folder.as_slice() {
            return Err(TreeError::Failed);
        }
        renameat(&t.dir, t.name.as_str(), &t.dir, name.as_str())
            .map_err(|e| failed("rename", e))?;
        self.temps.remove(&temp.0);
        Ok(())
    }

    fn sync_folder(&mut self, _g: &Granted<WriteFile>, path: &EtcPath) -> Result<(), TreeError> {
        let (_, folder) = path.components().split_last().ok_or(TreeError::Failed)?;
        let dir = self.open_folder(folder).map_err(link_or_failed("site5"))?;
        fsync(&dir).map_err(|e| failed("sync folder", e))
    }

    fn discard_temp(&mut self, _g: &Granted<WriteFile>, temp: TempId) -> Result<(), TreeError> {
        let t = self.temps.remove(&temp.0).ok_or(TreeError::Failed)?;
        unlinkat(&t.dir, t.name.as_str(), AtFlags::empty()).map_err(|e| failed("discard", e))
    }
}
