//! The freedesktop Trash, for the files a restore replaces: `files/` and `info/` in the user's
//! Trash, on the same filesystem as Home.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

fn encode(path: &str) -> String {
    let mut out = String::new();
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// `YYYY-MM-DDThh:mm:ss` in UTC for seconds since the epoch.
pub(crate) fn date(secs: u64) -> String {
    let days = i64::try_from(secs / 86_400).unwrap_or(0);
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// Moves `path` into the Trash at `trash` (the folder that holds `files` and `info`).
pub(crate) fn move_to_trash(trash: &Path, path: &Path) -> std::io::Result<()> {
    let files = trash.join("files");
    let info = trash.join("info");
    fs::create_dir_all(&files)?;
    fs::create_dir_all(&info)?;
    let base = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "item".to_owned());
    let mut name = base.clone();
    let mut n = 1u32;
    let pick = |name: &str| -> (PathBuf, PathBuf) {
        (files.join(name), info.join(format!("{name}.trashinfo")))
    };
    while {
        let (f, i) = pick(&name);
        f.symlink_metadata().is_ok() || i.exists()
    } {
        n = n.saturating_add(1);
        name = format!("{base}.{n}");
    }
    let (target, info_file) = pick(&name);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let mut f = fs::File::create_new(&info_file)?;
    write!(
        f,
        "[Trash Info]\nPath={}\nDeletionDate={}\n",
        encode(&path.to_string_lossy()),
        date(now)
    )?;
    f.sync_all()?;
    if let Err(e) = fs::rename(path, &target) {
        fs::remove_file(&info_file).unwrap_or_default();
        return Err(e);
    }
    Ok(())
}
