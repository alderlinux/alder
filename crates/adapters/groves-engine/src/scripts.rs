//! Distrobox's container-side scripts, bundled unmodified at a pinned
//! version (GPL-3.0-only, see data/distrobox/NOTICE.md) and copied to a
//! stable, versioned directory that groves mount from. A grove keeps the
//! version it was created with until it is reset.

use crate::error::EngineError;
use crate::paths::Paths;
use groves_core::spec::DISTROBOX_VERSION;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

const INIT: &[u8] = include_bytes!("../../../../apps/groves/data/distrobox/1.8.2.6/distrobox-init");
const EXPORT: &[u8] =
    include_bytes!("../../../../apps/groves/data/distrobox/1.8.2.6/distrobox-export");
const HOST_EXEC: &[u8] =
    include_bytes!("../../../../apps/groves/data/distrobox/1.8.2.6/distrobox-host-exec");

fn write_if_different(path: &Path, bytes: &[u8]) -> Result<(), EngineError> {
    if std::fs::read(path).is_ok_and(|have| have == bytes) {
        return Ok(());
    }
    // Two connections in one process (the service host and the window's own) install at the same
    // time: each writes a temporary file of its own and renames it into place.
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let tmp = path.with_extension(format!(
        "{}-{}.new",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::write(&tmp, bytes)
        .map_err(|e| EngineError::io(format!("writing {}", tmp.display()), e))?;
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))
        .map_err(|e| EngineError::io("making a script executable", e))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        drop(std::fs::remove_file(&tmp));
        EngineError::io(format!("installing {}", path.display()), e)
    })
}

/// Where Podman mounts the scripts from, as the *host* sees it. Writes nothing.
#[must_use]
pub fn scripts_dir(paths: &Paths) -> PathBuf {
    paths
        .host_data_dir
        .join("distrobox")
        .join(DISTROBOX_VERSION)
}

/// Install the scripts; returns the directory as the *host* sees it (what
/// Podman bind-mounts from).
///
/// # Errors
///
/// [`EngineError::Io`] when the directory cannot be written.
pub fn install_scripts(paths: &Paths) -> Result<PathBuf, EngineError> {
    let dir = paths.data_dir.join("distrobox").join(DISTROBOX_VERSION);
    std::fs::create_dir_all(&dir)
        .map_err(|e| EngineError::io(format!("creating {}", dir.display()), e))?;
    write_if_different(&dir.join("distrobox-init"), INIT)?;
    write_if_different(&dir.join("distrobox-export"), EXPORT)?;
    write_if_different(&dir.join("distrobox-host-exec"), HOST_EXEC)?;
    Ok(scripts_dir(paths))
}
