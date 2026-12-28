//! Distrobox's container-side scripts, bundled unmodified at a pinned
//! version (GPL-3.0-only, see data/distrobox/NOTICE.md) and copied to a
//! stable, versioned directory that groves mount from. A grove keeps the
//! version it was created with until it is reset.

use crate::engine::error::EngineError;
use crate::engine::paths::Paths;
use groves_core::spec::{DISTROBOX_VERSION, GROVES_INIT_VERSION};
use std::ffi::OsStr;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// Default installed location of the static `groves-init` binary on Alder Linux.
pub const SYSTEM_GROVES_INIT: &str = "/usr/libexec/alder/groves-init";
/// Optional environment override pointing to a `groves-init` binary (or `"0"`/`""` to disable).
pub const ENV_GROVES_INIT: &str = "ALDER_GROVES_INIT";

const INIT: &[u8] = include_bytes!("../../../data/distrobox/1.8.2.6/distrobox-init");
const EXPORT: &[u8] = include_bytes!("../../../data/distrobox/1.8.2.6/distrobox-export");
const HOST_EXEC: &[u8] = include_bytes!("../../../data/distrobox/1.8.2.6/distrobox-host-exec");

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

/// Where Podman mounts the versioned `groves-init` binary from, as the *host* sees it.
/// Writes nothing.
#[must_use]
pub fn init_binary_host_path(paths: &Paths) -> PathBuf {
    paths
        .host_data_dir
        .join("init")
        .join(GROVES_INIT_VERSION)
        .join("groves-init")
}

fn resolve_init_source(env_override: Option<&OsStr>, system_path: &Path) -> Option<PathBuf> {
    if let Some(raw) = env_override {
        let text = raw.to_string_lossy();
        if text.is_empty() || matches!(text.as_ref(), "0" | "off" | "false") {
            return None;
        }
        let candidate = PathBuf::from(raw);
        return candidate.is_file().then_some(candidate);
    }
    system_path.is_file().then(|| system_path.to_path_buf())
}

fn install_init_binary_from(
    paths: &Paths,
    source: Option<&Path>,
) -> Result<Option<PathBuf>, EngineError> {
    let Some(src) = source else {
        return Ok(None);
    };
    let bytes =
        std::fs::read(src).map_err(|e| EngineError::io(format!("reading {}", src.display()), e))?;
    let dir = paths.data_dir.join("init").join(GROVES_INIT_VERSION);
    std::fs::create_dir_all(&dir)
        .map_err(|e| EngineError::io(format!("creating {}", dir.display()), e))?;
    write_if_different(&dir.join("groves-init"), &bytes)?;
    Ok(Some(init_binary_host_path(paths)))
}

/// Install the versioned `groves-init` binary into `$XDG_DATA_HOME/groves/init/<version>/groves-init`
/// from `ALDER_GROVES_INIT` or `/usr/libexec/alder/groves-init`.
///
/// Returns `Ok(None)` when no `groves-init` binary is present on this host (or when
/// explicitly disabled via `ALDER_GROVES_INIT=0`), so callers fall back cleanly to
/// Distrobox scripts.
///
/// # Errors
///
/// [`EngineError::Io`] when the binary exists but cannot be read or installed.
pub fn install_init_binary(paths: &Paths) -> Result<Option<PathBuf>, EngineError> {
    let env_val = std::env::var_os(ENV_GROVES_INIT);
    let source = resolve_init_source(env_val.as_deref(), Path::new(SYSTEM_GROVES_INIT));
    install_init_binary_from(paths, source.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_init_source_respects_env_override_and_disable() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let sys = tmp.path().join("sys-init");
        let custom = tmp.path().join("custom-init");
        std::fs::write(&sys, b"sys").expect("sys");
        std::fs::write(&custom, b"custom").expect("custom");

        assert_eq!(resolve_init_source(None, &sys), Some(sys.clone()));
        assert_eq!(
            resolve_init_source(Some(custom.as_os_str()), &sys),
            Some(custom)
        );
        assert_eq!(resolve_init_source(Some(OsStr::new("0")), &sys), None);
        assert_eq!(resolve_init_source(Some(OsStr::new("")), &sys), None);
        assert_eq!(resolve_init_source(None, &tmp.path().join("missing")), None);
    }

    #[test]
    fn install_init_binary_copies_versioned_executable_and_falls_back_when_absent() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let paths = Paths {
            data_dir: tmp.path().join("data"),
            host_data_dir: tmp.path().join("host-data"),
            config_dir: tmp.path().join("config"),
            home: tmp.path().join("home"),
        };

        assert_eq!(install_init_binary_from(&paths, None).expect("none"), None);

        let src = tmp.path().join("groves-init");
        std::fs::write(&src, b"\x7fELFmock-binary").expect("src");
        let installed = install_init_binary_from(&paths, Some(&src))
            .expect("install")
            .expect("host path");
        assert_eq!(
            installed,
            paths
                .host_data_dir
                .join("init")
                .join(GROVES_INIT_VERSION)
                .join("groves-init")
        );

        let on_disk = paths
            .data_dir
            .join("init")
            .join(GROVES_INIT_VERSION)
            .join("groves-init");
        assert_eq!(
            std::fs::read(&on_disk).expect("read"),
            b"\x7fELFmock-binary"
        );
        let mode = std::fs::metadata(&on_disk)
            .expect("meta")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o755);

        // Idempotent second call.
        assert_eq!(
            install_init_binary_from(&paths, Some(&src)).expect("second"),
            Some(installed)
        );
    }
}
