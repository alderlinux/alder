//! Copying one file: a temporary name, a sync, the mode and time, then a rename.

use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

use alder_backup::run::Fault;

/// Which side of a copy failed.
#[expect(dead_code, reason = "the error says which side failed, for the log")]
pub(crate) enum Side {
    Source(io::Error),
    Destination(io::Error),
}

pub(crate) fn copy_file(src: &Path, dst: &Path, mode: u32, mtime_ms: u64) -> Result<(), Side> {
    let mut input = fs::File::open(src).map_err(Side::Source)?;
    let mut tmp = dst.as_os_str().to_owned();
    tmp.push(".alder-tmp");
    let tmp = std::path::PathBuf::from(tmp);
    let mut out = fs::File::create(&tmp).map_err(Side::Destination)?;
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = input.read(&mut buf).map_err(Side::Source)?;
        if n == 0 {
            break;
        }
        out.write_all(buf.get(..n).unwrap_or_default())
            .map_err(Side::Destination)?;
    }
    out.sync_all().map_err(Side::Destination)?;
    out.set_permissions(fs::Permissions::from_mode(mode))
        .map_err(Side::Destination)?;
    out.set_modified(UNIX_EPOCH + Duration::from_millis(mtime_ms))
        .map_err(Side::Destination)?;
    drop(out);
    fs::rename(&tmp, dst).map_err(Side::Destination)
}

/// What a failed write means for the run.
pub(crate) fn write_fault(e: &io::Error, full: Fault, gone: Fault) -> Fault {
    match e.raw_os_error() {
        Some(28 | 122) => full,
        Some(5 | 6 | 19 | 108 | 107) => gone,
        _ => Fault::WriteFailed,
    }
}
