//! Asking a location: can it hold a backup, how much room has it, and which backups are on it.

use std::fs;
use std::io;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path as StdPath, PathBuf};

use alder_backup::layout::{CURRENT, MANIFEST, ROOT};
use alder_backup::manifest;
use alder_backup::run::Fault;
use alder_backup::{BackupId, Found, Reason, Suitability};
use alder_fileops::{Name, Size};
use rustix::fs::{CWD, RenameFlags, renameat_with, statvfs};

fn nearest_existing(path: &StdPath) -> PathBuf {
    let mut p = path.to_path_buf();
    while !p.exists() {
        if !p.pop() {
            break;
        }
    }
    fs::canonicalize(&p).unwrap_or(p)
}

fn run_probe(dir: &StdPath) -> io::Result<Suitability> {
    let un = |r| Ok(Suitability::Unsuitable(r));
    let a = dir.join("probe-a");
    fs::write(&a, b"a")?;
    if symlink("probe-a", dir.join("probe-link")).is_err()
        || fs::hard_link(&a, dir.join("probe-hard")).is_err()
    {
        return un(Reason::CannotHoldLinks);
    }
    fs::set_permissions(&a, fs::Permissions::from_mode(0o640))?;
    if fs::metadata(&a)?.mode() & 0o777 != 0o640 {
        return un(Reason::CannotHoldPermissions);
    }
    // Two names that differ only by case must stay two files.
    let upper = dir.join("PROBE-A");
    match fs::File::create_new(&upper) {
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return un(Reason::CaseInsensitive),
        Err(e) => return Err(e),
    }
    if fs::read(&a)? != b"a" {
        return un(Reason::CaseInsensitive);
    }
    let (x, y) = (dir.join("swap-x"), dir.join("swap-y"));
    fs::create_dir(&x)?;
    fs::create_dir(&y)?;
    if renameat_with(CWD, &x, CWD, &y, RenameFlags::EXCHANGE).is_err() {
        return un(Reason::CannotSwapFolders);
    }
    Ok(Suitability::Suitable)
}

/// Whether `folder` (a place on the location, which need not exist yet) can hold a faithful copy
/// of Home. The probe creates a link, a hard link, a permission bit, two names that differ only by
/// case and a folder swap in a scratch folder of its own and removes it again; what the
/// filesystem is called is never consulted. A folder inside `home` is refused before anything is
/// written.
pub fn probe(folder: &StdPath, home: &StdPath) -> Result<Suitability, Fault> {
    if nearest_existing(folder).starts_with(nearest_existing(home)) {
        return Ok(Suitability::Unsuitable(Reason::InsideHome));
    }
    let scratch = folder.join(ROOT).join(".alder-probe");
    let made = fs::create_dir_all(&scratch);
    let result = match made {
        Ok(()) => run_probe(&scratch),
        Err(e) => Err(e),
    };
    fs::remove_dir_all(&scratch).unwrap_or_default();
    match result {
        Ok(s) => Ok(s),
        Err(e) if matches!(e.raw_os_error(), Some(30 | 13 | 1)) => {
            Ok(Suitability::Unsuitable(Reason::ReadOnly))
        }
        Err(e) if e.raw_os_error() == Some(28) => Err(Fault::LocationFull),
        Err(_) => Err(Fault::LocationRemoved),
    }
}

/// Free bytes on the filesystem holding `folder` (or its nearest existing parent): a run is
/// refused when it copies more than this.
pub fn free_space(folder: &StdPath) -> Result<Size, Fault> {
    let st = statvfs(nearest_existing(folder))
        .ok()
        .ok_or(Fault::LocationRemoved)?;
    Ok(Size::new(st.f_bavail.saturating_mul(st.f_frsize)))
}

/// The id of the backup kept in `dir`: the same every time, for every process, so a person (or a
/// service that restarted) can name a backup again. FNV-1a of the path, kept under 2^53 so that no
/// JSON reader rounds it.
fn id_of(dir: &StdPath) -> BackupId {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in dir.as_os_str().as_encoded_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    BackupId::new(h & ((1 << 53) - 1))
}

/// The backups at `folder`: one for each computer's folder that holds a manifest, newest first.
/// The id comes from where the backup is kept, not from its place in this list.
pub fn find(folder: &StdPath) -> Vec<(Found, PathBuf)> {
    let Ok(rd) = fs::read_dir(folder.join(ROOT)) else {
        return Vec::new();
    };
    let mut found: Vec<(Found, PathBuf)> = rd
        .flatten()
        .filter_map(|e| {
            let dir = e.path();
            let bytes = fs::read(dir.join(CURRENT).join(MANIFEST)).ok()?;
            let m = manifest::parse(&bytes).ok()?;
            let size = m
                .outcome
                .copied
                .bytes
                .checked_add(m.outcome.unchanged.bytes)
                .unwrap_or(Size::new(u64::MAX));
            let computer = Name::new(e.file_name().to_str()?).ok()?;
            let groves = m.groves.iter().map(|g| g.name.clone()).collect();
            let found = Found {
                id: BackupId::new(0),
                computer,
                at: m.created,
                size,
                groves,
            };
            Some((found, dir))
        })
        .collect();
    found.sort_by(|a, b| b.0.at.cmp(&a.0.at).then(a.0.computer.cmp(&b.0.computer)));
    for (f, dir) in &mut found {
        f.id = id_of(dir);
    }
    found
}
