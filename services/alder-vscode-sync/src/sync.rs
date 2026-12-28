//! Filesystem staging, safe `.tar.gz` extraction, atomic directory exchange, and sync workflow.

use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use flate2::read::GzDecoder;
use rustix::fs::{CWD, FlockOperation, RenameFlags, flock, renameat_with};
use tar::{Archive, EntryType};

use crate::core::{
    SkipReason, SyncError, UpdateDecision, compare_commit, confine_link_target,
    confine_relative_path, parse_metadata, render_desktop_entry, render_url_handler_desktop_entry,
    validate_download_url, verify_sha256_reader,
};

static STAGE_SEQ: AtomicU64 = AtomicU64::new(0);

/// User-space paths owned by `alder-vscode-sync`.
#[derive(Clone, Debug)]
pub struct SyncPaths {
    /// `${XDG_DATA_HOME:-$HOME/.local/share}`.
    pub data_home: PathBuf,
    /// `$HOME/.local/bin`.
    pub bin_dir: PathBuf,
}

impl SyncPaths {
    /// Resolves paths from `HOME` and optional `XDG_DATA_HOME`.
    pub fn from_env() -> Result<Self, SyncError> {
        let home = std::env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .ok_or_else(|| SyncError::MissingPaths("HOME is not set".into()))?;
        let data_home = std::env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join(".local/share"));
        let bin_dir = home.join(".local/bin");
        Ok(Self { data_home, bin_dir })
    }

    /// `~/.local/share/vscode`
    #[must_use]
    pub fn install_dir(&self) -> PathBuf {
        self.data_home.join("vscode")
    }

    /// `~/.local/share/vscode/.alder-commit`
    #[must_use]
    pub fn commit_file(&self) -> PathBuf {
        self.install_dir().join(".alder-commit")
    }

    /// `~/.local/share/applications`
    #[must_use]
    pub fn applications_dir(&self) -> PathBuf {
        self.data_home.join("applications")
    }

    /// `~/.local/share/applications/code.desktop`
    #[must_use]
    pub fn desktop_file(&self) -> PathBuf {
        self.applications_dir().join("code.desktop")
    }

    /// `~/.local/share/applications/code-url-handler.desktop`
    #[must_use]
    pub fn url_handler_desktop_file(&self) -> PathBuf {
        self.applications_dir().join("code-url-handler.desktop")
    }

    /// `~/.local/bin/code`
    #[must_use]
    pub fn bin_symlink(&self) -> PathBuf {
        self.bin_dir.join("code")
    }

    /// `~/.local/share/.alder-vscode-sync.lock`
    #[must_use]
    pub fn lock_file(&self) -> PathBuf {
        self.data_home.join(".alder-vscode-sync.lock")
    }
}

/// Network transport abstraction so the sync pipeline can be tested without network I/O.
pub trait Fetcher {
    /// Fetches Microsoft's release metadata JSON from `url`.
    fn fetch_metadata(&self, url: &str) -> Result<String, SyncError>;
    /// Downloads the release `.tar.gz` archive from `url` to `dest`.
    fn download_archive(&self, url: &str, dest: &Path) -> Result<(), SyncError>;
}

/// Result of one sync attempt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyncOutcome {
    /// Skipped by Alder's download rules.
    Skipped(SkipReason),
    /// Existing install already matches Microsoft's latest stable commit.
    UpToDate {
        /// Installed commit hash.
        commit: String,
    },
    /// First-time install completed.
    Installed {
        /// Installed commit hash.
        commit: String,
        /// Human-readable version.
        product_version: String,
    },
    /// Existing install atomically updated to a newer commit.
    Updated {
        /// Prior commit hash.
        from: String,
        /// New commit hash.
        to: String,
        /// Human-readable version.
        product_version: String,
    },
    /// A newer release is available, but VS Code is running; swap deferred to next tick.
    DeferredRunning {
        /// Commit waiting for the next idle tick.
        target_commit: String,
    },
}

/// Deletes the sibling staging directory on drop so failed or deferred runs leave no debris.
struct StageGuard {
    dir: PathBuf,
}

impl StageGuard {
    fn create(data_home: &Path) -> Result<Self, SyncError> {
        fs::create_dir_all(data_home)?;
        let seq = STAGE_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = data_home.join(format!(".vscode-stage-{}-{seq}", std::process::id()));
        if dir.exists() {
            fs::remove_dir_all(&dir)?;
        }
        fs::create_dir(&dir)?;
        Ok(Self { dir })
    }

    fn path(&self) -> &Path {
        &self.dir
    }
}

impl Drop for StageGuard {
    fn drop(&mut self) {
        if self.dir.exists()
            && let Err(err) = fs::remove_dir_all(&self.dir)
        {
            tracing::warn!(path = %self.dir.display(), %err, "failed to clean up staging directory");
        }
    }
}

/// Runs the full install/update pipeline with injectable download rules, fetcher, and running check.
pub fn sync_with(
    paths: &SyncPaths,
    metadata_url: &str,
    download_rules: Result<(), SkipReason>,
    fetcher: &dyn Fetcher,
    is_running: &dyn Fn(&Path) -> bool,
) -> Result<SyncOutcome, SyncError> {
    if let Err(reason) = download_rules {
        return Ok(SyncOutcome::Skipped(reason));
    }

    fs::create_dir_all(&paths.data_home)?;
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(paths.lock_file())?;
    flock(&lock, FlockOperation::LockExclusive).map_err(io::Error::from)?;

    validate_download_url(metadata_url)?;
    let metadata_json = fetcher.fetch_metadata(metadata_url)?;
    let release = parse_metadata(&metadata_json)?;

    let install_dir = paths.install_dir();
    let has_binary = install_dir.join("bin/code").is_file();
    let installed_commit = if has_binary {
        fs::read_to_string(paths.commit_file()).ok()
    } else {
        None
    };

    let decision = compare_commit(installed_commit.as_deref(), &release.version);
    if matches!(decision, UpdateDecision::UpToDate) {
        // Ensure desktop entries and user symlink stay present even if removed manually.
        write_desktop_and_symlink(paths)?;
        return Ok(SyncOutcome::UpToDate {
            commit: release.version,
        });
    }

    if install_dir.exists() && is_running(&install_dir) {
        return Ok(SyncOutcome::DeferredRunning {
            target_commit: release.version,
        });
    }

    let stage = StageGuard::create(&paths.data_home)?;
    let archive_path = stage.path().join("vscode.tar.gz");
    fetcher.download_archive(&release.url, &archive_path)?;

    // Claim VS1 (verify_before_swap): never extract or swap unless SHA-256 matches metadata.
    let archive_file = File::open(&archive_path)?;
    verify_sha256_reader(archive_file, &release.sha256)?;

    let unpack_dir = stage.path().join("unpack");
    fs::create_dir(&unpack_dir)?;
    let staged_tree = extract_tar_gz_confined(&archive_path, &unpack_dir)?;

    fs::write(
        staged_tree.join(".alder-commit"),
        format!("{}\n", release.version),
    )?;

    // Re-check right before the atomic swap in case VS Code launched while downloading.
    if install_dir.exists() && is_running(&install_dir) {
        return Ok(SyncOutcome::DeferredRunning {
            target_commit: release.version,
        });
    }

    // Claim VS2 (atomic_swap_preserves_state): exchange atomically on the same filesystem.
    swap_directory_atomic(&staged_tree, &install_dir)?;
    write_desktop_and_symlink(paths)?;

    match decision {
        UpdateDecision::Install => Ok(SyncOutcome::Installed {
            commit: release.version,
            product_version: release.product_version,
        }),
        UpdateDecision::Update { from, to } => Ok(SyncOutcome::Updated {
            from,
            to,
            product_version: release.product_version,
        }),
        UpdateDecision::UpToDate => Ok(SyncOutcome::UpToDate {
            commit: release.version,
        }),
    }
}

/// Safely extracts a `.tar.gz` archive into `dest_dir` with strict path and link confinement.
///
/// If the archive wraps its contents in a single top-level directory (as Microsoft's `VSCode-linux-*`
/// tarballs do), returns the path to that inner directory; otherwise returns `dest_dir`.
/// Verifies that `bin/code` exists inside the returned tree root.
pub fn extract_tar_gz_confined(archive_path: &Path, dest_dir: &Path) -> Result<PathBuf, SyncError> {
    let file = File::open(archive_path)?;
    let gz = GzDecoder::new(file);
    let mut archive = Archive::new(gz);

    let entries = archive.entries()?;
    for entry_res in entries {
        let mut entry = entry_res?;
        let raw_path = entry.path()?.into_owned();
        let Some(rel_path) = confine_relative_path(&raw_path)? else {
            continue;
        };
        let entry_type = entry.header().entry_type();
        let mode = entry.header().mode().unwrap_or(0o644);
        let full_path = dest_dir.join(&rel_path);

        ensure_no_symlink_ancestors(dest_dir, &rel_path)?;

        match entry_type {
            EntryType::Directory => {
                if full_path.symlink_metadata().is_ok_and(|m| m.is_symlink()) {
                    return Err(SyncError::UnsafeArchivePath(rel_path.display().to_string()));
                }
                fs::create_dir_all(&full_path)?;
                let dir_mode = (mode & 0o777) | 0o700;
                fs::set_permissions(&full_path, fs::Permissions::from_mode(dir_mode))?;
            }
            EntryType::Regular | EntryType::Continuous => {
                if let Some(parent) = full_path.parent() {
                    fs::create_dir_all(parent)?;
                }
                if full_path.symlink_metadata().is_ok_and(|m| m.is_symlink()) {
                    return Err(SyncError::UnsafeArchivePath(rel_path.display().to_string()));
                }
                let mut out = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(mode & 0o777)
                    .open(&full_path)?;
                io::copy(&mut entry, &mut out)?;
                // Preserve exact mode bits from the archive (umask may have masked execute bits).
                let file_mode = (mode & 0o777) | 0o600;
                fs::set_permissions(&full_path, fs::Permissions::from_mode(file_mode))?;
            }
            EntryType::Symlink => {
                let target = entry
                    .link_name()?
                    .ok_or_else(|| SyncError::UnsafeArchiveLink {
                        entry: rel_path.display().to_string(),
                        target: String::new(),
                    })?
                    .into_owned();
                let _resolved = confine_link_target(&rel_path, &target)?;
                if let Some(parent) = full_path.parent() {
                    fs::create_dir_all(parent)?;
                }
                if full_path.symlink_metadata().is_ok() {
                    return Err(SyncError::UnsafeArchivePath(rel_path.display().to_string()));
                }
                symlink(&target, &full_path)?;
            }
            EntryType::Link => {
                let target = entry
                    .link_name()?
                    .ok_or_else(|| SyncError::UnsafeArchiveLink {
                        entry: rel_path.display().to_string(),
                        target: String::new(),
                    })?
                    .into_owned();
                let clean_target = confine_relative_path(&target)?.ok_or_else(|| {
                    SyncError::UnsafeArchiveLink {
                        entry: rel_path.display().to_string(),
                        target: target.display().to_string(),
                    }
                })?;
                ensure_no_symlink_ancestors(dest_dir, &clean_target)?;
                let target_full = dest_dir.join(&clean_target);
                let meta =
                    target_full
                        .symlink_metadata()
                        .map_err(|_| SyncError::UnsafeArchiveLink {
                            entry: rel_path.display().to_string(),
                            target: target.display().to_string(),
                        })?;
                if !meta.is_file() {
                    return Err(SyncError::UnsafeArchiveLink {
                        entry: rel_path.display().to_string(),
                        target: target.display().to_string(),
                    });
                }
                if let Some(parent) = full_path.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::hard_link(&target_full, &full_path)?;
            }
            EntryType::GNULongName
            | EntryType::GNULongLink
            | EntryType::XHeader
            | EntryType::XGlobalHeader => {}
            _ => {
                return Err(SyncError::UnsupportedArchiveEntry {
                    entry: rel_path.display().to_string(),
                });
            }
        }
    }

    let tree_root = unwrap_single_top_dir(dest_dir)?;
    verify_extracted_binary(&tree_root)?;
    Ok(tree_root)
}

/// Ensures no existing ancestor of `rel_path` under `root` is a symlink.
fn ensure_no_symlink_ancestors(root: &Path, rel_path: &Path) -> Result<(), SyncError> {
    let mut current = root.to_path_buf();
    if let Some(parent) = rel_path.parent() {
        for comp in parent.components() {
            current.push(comp);
            if let Ok(meta) = current.symlink_metadata()
                && !meta.is_dir()
            {
                return Err(SyncError::UnsafeArchivePath(rel_path.display().to_string()));
            }
        }
    }
    Ok(())
}

/// Unwraps a single top-level directory (such as `VSCode-linux-x64/`) when present.
fn unwrap_single_top_dir(dest_dir: &Path) -> Result<PathBuf, SyncError> {
    let mut top = Vec::new();
    for entry in fs::read_dir(dest_dir)? {
        top.push(entry?.path());
    }
    if top.len() == 1 && top[0].symlink_metadata()?.is_dir() {
        Ok(top.swap_remove(0))
    } else {
        Ok(dest_dir.to_path_buf())
    }
}

/// Verifies that `bin/code` exists and resolves strictly inside `tree_root` as a regular file.
fn verify_extracted_binary(tree_root: &Path) -> Result<(), SyncError> {
    let candidate = tree_root.join("bin/code");
    let canonical_root = fs::canonicalize(tree_root)?;
    let canonical_bin = fs::canonicalize(&candidate)
        .map_err(|_| SyncError::MissingBinary(candidate.display().to_string()))?;
    if !canonical_bin.starts_with(&canonical_root) {
        return Err(SyncError::UnsafeArchiveLink {
            entry: "bin/code".into(),
            target: canonical_bin.display().to_string(),
        });
    }
    if !canonical_bin.is_file() {
        return Err(SyncError::MissingBinary(candidate.display().to_string()));
    }
    Ok(())
}

/// Atomically installs or replaces `install_dir` with `stage_tree` on the same filesystem.
///
/// Uses `renameat2(RENAME_EXCHANGE)` when `install_dir` already exists so there is never an
/// instant without a complete VS Code tree at `install_dir` (and the prior tree moves into
/// `stage_tree` for cleanup). Falls back to `RENAME_NOREPLACE` on first install.
pub fn swap_directory_atomic(stage_tree: &Path, install_dir: &Path) -> Result<(), SyncError> {
    if install_dir.exists() {
        renameat_with(CWD, stage_tree, CWD, install_dir, RenameFlags::EXCHANGE)
            .map_err(io::Error::from)?;
    } else {
        match renameat_with(CWD, stage_tree, CWD, install_dir, RenameFlags::NOREPLACE) {
            Ok(()) => {}
            Err(err) if err == rustix::io::Errno::EXIST => {
                renameat_with(CWD, stage_tree, CWD, install_dir, RenameFlags::EXCHANGE)
                    .map_err(io::Error::from)?;
            }
            Err(err) => return Err(io::Error::from(err).into()),
        }
    }
    Ok(())
}

/// Writes `code.desktop`, `code-url-handler.desktop`, and `~/.local/bin/code` symlink atomically.
pub fn write_desktop_and_symlink(paths: &SyncPaths) -> Result<(), SyncError> {
    let install_dir = paths.install_dir();
    let apps_dir = paths.applications_dir();
    fs::create_dir_all(&apps_dir)?;
    atomic_write_file(&paths.desktop_file(), &render_desktop_entry(&install_dir))?;
    atomic_write_file(
        &paths.url_handler_desktop_file(),
        &render_url_handler_desktop_entry(&install_dir),
    )?;

    fs::create_dir_all(&paths.bin_dir)?;
    let target = install_dir.join("bin/code");
    let link_path = paths.bin_symlink();
    let tmp_link = paths
        .bin_dir
        .join(format!(".code.tmp-{}", std::process::id()));
    let _ = fs::remove_file(&tmp_link);
    symlink(&target, &tmp_link)?;
    if let Err(err) = fs::rename(&tmp_link, &link_path) {
        let _ = fs::remove_file(&tmp_link);
        return Err(err.into());
    }
    Ok(())
}

fn atomic_write_file(path: &Path, contents: &str) -> Result<(), SyncError> {
    let Some(parent) = path.parent() else {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "path has no parent").into());
    };
    let name = path
        .file_name()
        .map_or_else(|| "tmp".to_owned(), |n| n.to_string_lossy().into_owned());
    let tmp = parent.join(format!(".{name}.tmp-{}", std::process::id()));
    fs::write(&tmp, contents)?;
    if let Err(err) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(err.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{format_sha256_hex, sha256_bytes};
    use flate2::Compression;
    use flate2::write::GzEncoder;
    use tar::{Builder, Header};
    use tempfile::TempDir;

    const METADATA_URL: &str =
        "https://update.code.visualstudio.com/api/update/linux-x64/stable/latest";
    const DOWNLOAD_URL: &str =
        "https://vscode.download.prss.microsoft.com/dbazure/download/stable/abc/code.tar.gz";

    struct FakeFetcher {
        metadata_json: String,
        archive_bytes: Vec<u8>,
        fail_download: Option<String>,
    }

    impl Fetcher for FakeFetcher {
        fn fetch_metadata(&self, _url: &str) -> Result<String, SyncError> {
            Ok(self.metadata_json.clone())
        }

        fn download_archive(&self, _url: &str, dest: &Path) -> Result<(), SyncError> {
            if let Some(msg) = &self.fail_download {
                // Simulate a partial write before failing.
                let _ = fs::write(dest, b"partial-interrupted-bytes");
                return Err(SyncError::DownloadFailed(msg.clone()));
            }
            fs::write(dest, &self.archive_bytes)?;
            Ok(())
        }
    }

    struct TarEntry<'a> {
        path: &'a str,
        kind: EntryType,
        data: &'a [u8],
        link: Option<&'a str>,
        mode: u32,
    }

    fn build_tar_gz(entries: &[TarEntry<'_>]) -> Vec<u8> {
        let mut gz = GzEncoder::new(Vec::new(), Compression::fast());
        {
            let mut builder = Builder::new(&mut gz);
            for entry in entries {
                let mut header = Header::new_gnu();
                header.set_entry_type(entry.kind);
                header.set_mode(entry.mode);
                header.set_size(if entry.kind == EntryType::Regular {
                    entry.data.len() as u64
                } else {
                    0
                });
                header.set_cksum();
                if let Some(target) = entry.link {
                    builder
                        .append_link(&mut header, entry.path, target)
                        .expect("append link");
                } else {
                    builder
                        .append_data(&mut header, entry.path, entry.data)
                        .expect("append data");
                }
            }
            builder.finish().expect("finish tar");
        }
        gz.finish().expect("finish gz")
    }

    fn valid_vscode_tarball(marker: &str) -> Vec<u8> {
        let script = format!("#!/bin/sh\necho {marker}\n");
        build_tar_gz(&[
            TarEntry {
                path: "VSCode-linux-x64/",
                kind: EntryType::Directory,
                data: b"",
                link: None,
                mode: 0o755,
            },
            TarEntry {
                path: "VSCode-linux-x64/bin/",
                kind: EntryType::Directory,
                data: b"",
                link: None,
                mode: 0o755,
            },
            TarEntry {
                path: "VSCode-linux-x64/bin/code",
                kind: EntryType::Regular,
                data: script.as_bytes(),
                link: None,
                mode: 0o755,
            },
            TarEntry {
                path: "VSCode-linux-x64/marker.txt",
                kind: EntryType::Regular,
                data: marker.as_bytes(),
                link: None,
                mode: 0o644,
            },
        ])
    }

    fn metadata_for(commit: &str, version: &str, sha256_hex: &str) -> String {
        serde_json::json!({
            "url": DOWNLOAD_URL,
            "version": commit,
            "productVersion": version,
            "sha256hash": sha256_hex
        })
        .to_string()
    }

    fn test_paths(root: &TempDir) -> SyncPaths {
        SyncPaths {
            data_home: root.path().join(".local/share"),
            bin_dir: root.path().join(".local/bin"),
        }
    }

    fn install_fixture(paths: &SyncPaths, commit: &str, marker: &str) {
        let archive = valid_vscode_tarball(marker);
        let digest = format_sha256_hex(&sha256_bytes(&archive));
        let fetcher = FakeFetcher {
            metadata_json: metadata_for(commit, "1.98.0", &digest),
            archive_bytes: archive,
            fail_download: None,
        };
        let outcome =
            sync_with(paths, METADATA_URL, Ok(()), &fetcher, &|_| false).expect("initial install");
        assert!(matches!(outcome, SyncOutcome::Installed { .. }));
    }

    fn assert_no_stage_dirs(data_home: &Path) {
        for entry in fs::read_dir(data_home).expect("read data_home") {
            let name = entry.expect("entry").file_name();
            let s = name.to_string_lossy();
            assert!(
                !s.starts_with(".vscode-stage-"),
                "leftover staging directory: {s}"
            );
        }
    }

    /// VS1: A corrupted archive whose SHA-256 does not match Microsoft's metadata must be rejected
    /// before extraction or swap, leaving the prior install untouched.
    #[test]
    fn vscode_verify_before_swap_rejects_corrupted_archive() {
        let root = TempDir::new().expect("tempdir");
        let paths = test_paths(&root);
        let old_commit = "1111111111111111111111111111111111111111";
        let new_commit = "2222222222222222222222222222222222222222";
        install_fixture(&paths, old_commit, "old-version");

        let good_new = valid_vscode_tarball("new-version");
        let expected_hex = format_sha256_hex(&sha256_bytes(&good_new));
        let mut corrupted = good_new;
        corrupted[10] ^= 0xff;

        let fetcher = FakeFetcher {
            metadata_json: metadata_for(new_commit, "1.99.0", &expected_hex),
            archive_bytes: corrupted,
            fail_download: None,
        };
        let err = sync_with(&paths, METADATA_URL, Ok(()), &fetcher, &|_| false)
            .expect_err("corrupted archive must fail");
        assert!(matches!(err, SyncError::ChecksumMismatch { .. }));

        assert_eq!(
            fs::read_to_string(paths.install_dir().join("marker.txt")).expect("marker"),
            "old-version"
        );
        assert_eq!(
            fs::read_to_string(paths.commit_file())
                .expect("commit")
                .trim(),
            old_commit
        );
        assert_no_stage_dirs(&paths.data_home);
    }

    /// VS2: An interrupted download leaves existing `~/.local/share/vscode`, `~/.config/Code`,
    /// and `~/.vscode` untouched, and leaves no staging directory behind.
    #[test]
    fn vscode_atomic_swap_preserves_state_on_interrupted_download() {
        let root = TempDir::new().expect("tempdir");
        let paths = test_paths(&root);
        let old_commit = "1111111111111111111111111111111111111111";
        let new_commit = "2222222222222222222222222222222222222222";
        install_fixture(&paths, old_commit, "old-version");

        let config_file = root.path().join(".config/Code/User/settings.json");
        let ext_file = root.path().join(".vscode/extensions/extensions.json");
        fs::create_dir_all(config_file.parent().expect("parent")).expect("mkdir");
        fs::create_dir_all(ext_file.parent().expect("parent")).expect("mkdir");
        fs::write(&config_file, r#"{"editor.fontSize":14}"#).expect("write settings");
        fs::write(
            &ext_file,
            r#"[{"id":"ms-vscode-remote.remote-containers"}]"#,
        )
        .expect("write ext");

        let valid_hex = format_sha256_hex(&sha256_bytes(b"anything"));
        let fetcher = FakeFetcher {
            metadata_json: metadata_for(new_commit, "1.99.0", &valid_hex),
            archive_bytes: Vec::new(),
            fail_download: Some("connection reset".into()),
        };
        let err = sync_with(&paths, METADATA_URL, Ok(()), &fetcher, &|_| false)
            .expect_err("download failure must error");
        assert!(matches!(err, SyncError::DownloadFailed(_)));

        assert_eq!(
            fs::read_to_string(paths.install_dir().join("marker.txt")).expect("marker"),
            "old-version"
        );
        assert_eq!(
            fs::read_to_string(&config_file).expect("settings"),
            r#"{"editor.fontSize":14}"#
        );
        assert_eq!(
            fs::read_to_string(&ext_file).expect("ext"),
            r#"[{"id":"ms-vscode-remote.remote-containers"}]"#
        );
        assert_no_stage_dirs(&paths.data_home);
    }

    /// VS2: Extraction failure (truncated gzip or missing `bin/code`) leaves prior install untouched.
    #[test]
    fn vscode_atomic_swap_preserves_state_on_extraction_failure() {
        let root = TempDir::new().expect("tempdir");
        let paths = test_paths(&root);
        let old_commit = "1111111111111111111111111111111111111111";
        let new_commit = "2222222222222222222222222222222222222222";
        install_fixture(&paths, old_commit, "old-version");

        // Case A: Truncated / invalid gzip whose SHA-256 matches metadata.
        let bad_gzip = b"not-a-valid-gzip-stream".to_vec();
        let bad_gzip_hex = format_sha256_hex(&sha256_bytes(&bad_gzip));
        let fetcher = FakeFetcher {
            metadata_json: metadata_for(new_commit, "1.99.0", &bad_gzip_hex),
            archive_bytes: bad_gzip,
            fail_download: None,
        };
        assert!(sync_with(&paths, METADATA_URL, Ok(()), &fetcher, &|_| false).is_err());
        assert_eq!(
            fs::read_to_string(paths.install_dir().join("marker.txt")).expect("marker"),
            "old-version"
        );
        assert_no_stage_dirs(&paths.data_home);

        // Case B: Valid tar.gz, matching SHA-256, but missing bin/code.
        let no_bin = build_tar_gz(&[TarEntry {
            path: "VSCode-linux-x64/README.txt",
            kind: EntryType::Regular,
            data: b"hi",
            link: None,
            mode: 0o644,
        }]);
        let no_bin_hex = format_sha256_hex(&sha256_bytes(&no_bin));
        let fetcher = FakeFetcher {
            metadata_json: metadata_for(new_commit, "1.99.0", &no_bin_hex),
            archive_bytes: no_bin,
            fail_download: None,
        };
        let err = sync_with(&paths, METADATA_URL, Ok(()), &fetcher, &|_| false)
            .expect_err("missing bin/code must fail");
        assert!(matches!(err, SyncError::MissingBinary(_)));
        assert_eq!(
            fs::read_to_string(paths.install_dir().join("marker.txt")).expect("marker"),
            "old-version"
        );
        assert_no_stage_dirs(&paths.data_home);
    }

    /// VS2: Malicious symlink escaping staging root is rejected without modifying existing install.
    #[test]
    fn vscode_atomic_swap_preserves_state_on_symlink_escape() {
        let root = TempDir::new().expect("tempdir");
        let paths = test_paths(&root);
        let old_commit = "1111111111111111111111111111111111111111";
        let new_commit = "2222222222222222222222222222222222222222";
        install_fixture(&paths, old_commit, "old-version");

        let escape_tar = build_tar_gz(&[TarEntry {
            path: "VSCode-linux-x64/bin/code",
            kind: EntryType::Symlink,
            data: b"",
            link: Some("../../../../etc/passwd"),
            mode: 0o777,
        }]);
        let escape_hex = format_sha256_hex(&sha256_bytes(&escape_tar));
        let fetcher = FakeFetcher {
            metadata_json: metadata_for(new_commit, "1.99.0", &escape_hex),
            archive_bytes: escape_tar,
            fail_download: None,
        };
        let err = sync_with(&paths, METADATA_URL, Ok(()), &fetcher, &|_| false)
            .expect_err("escaping symlink must fail");
        assert!(matches!(err, SyncError::UnsafeArchiveLink { .. }));
        assert_eq!(
            fs::read_to_string(paths.install_dir().join("marker.txt")).expect("marker"),
            "old-version"
        );
        assert_no_stage_dirs(&paths.data_home);
    }

    /// VS2: Atomic swap updates `~/.local/share/vscode`, writes `.alder-commit`, desktop files,
    /// and `~/.local/bin/code` symlink while leaving `~/.config/Code` and `~/.vscode` intact.
    #[test]
    fn vscode_atomic_swap_updates_cleanly_and_preserves_user_state() {
        let root = TempDir::new().expect("tempdir");
        let paths = test_paths(&root);
        let old_commit = "1111111111111111111111111111111111111111";
        let new_commit = "2222222222222222222222222222222222222222";
        install_fixture(&paths, old_commit, "old-version");

        let config_file = root.path().join(".config/Code/User/settings.json");
        let ext_file = root.path().join(".vscode/extensions/extensions.json");
        fs::create_dir_all(config_file.parent().expect("parent")).expect("mkdir");
        fs::create_dir_all(ext_file.parent().expect("parent")).expect("mkdir");
        fs::write(&config_file, r#"{"workbench.colorTheme":"Alder"}"#).expect("settings");
        fs::write(&ext_file, r#"[]"#).expect("ext");

        let new_archive = valid_vscode_tarball("new-version");
        let new_hex = format_sha256_hex(&sha256_bytes(&new_archive));
        let fetcher = FakeFetcher {
            metadata_json: metadata_for(new_commit, "1.99.0", &new_hex),
            archive_bytes: new_archive,
            fail_download: None,
        };
        let outcome =
            sync_with(&paths, METADATA_URL, Ok(()), &fetcher, &|_| false).expect("update");
        assert_eq!(
            outcome,
            SyncOutcome::Updated {
                from: old_commit.into(),
                to: new_commit.into(),
                product_version: "1.99.0".into(),
            }
        );
        assert_eq!(
            fs::read_to_string(paths.install_dir().join("marker.txt")).expect("marker"),
            "new-version"
        );
        assert_eq!(
            fs::read_to_string(paths.commit_file())
                .expect("commit")
                .trim(),
            new_commit
        );
        assert_eq!(
            fs::read_to_string(&config_file).expect("settings"),
            r#"{"workbench.colorTheme":"Alder"}"#
        );
        assert_eq!(fs::read_to_string(&ext_file).expect("ext"), r#"[]"#);

        // Desktop files and ~/.local/bin/code symlink exist and point to the install dir.
        let desktop = fs::read_to_string(paths.desktop_file()).expect("code.desktop");
        assert!(desktop.contains("XDG_CURRENT_DESKTOP=Alder:GNOME"));
        assert!(desktop.contains("--ozone-platform-hint=auto"));
        let handler =
            fs::read_to_string(paths.url_handler_desktop_file()).expect("code-url-handler.desktop");
        assert!(handler.contains("x-scheme-handler/vscode"));
        assert_eq!(
            fs::read_link(paths.bin_symlink()).expect("symlink"),
            paths.install_dir().join("bin/code")
        );
        assert_no_stage_dirs(&paths.data_home);

        // Second run with the same commit is an immediate no-op.
        let again = sync_with(&paths, METADATA_URL, Ok(()), &fetcher, &|_| false).expect("noop");
        assert_eq!(
            again,
            SyncOutcome::UpToDate {
                commit: new_commit.into(),
            }
        );
    }

    /// VS2: When VS Code is currently running, the directory swap is deferred cleanly.
    #[test]
    fn vscode_atomic_swap_defers_while_running() {
        let root = TempDir::new().expect("tempdir");
        let paths = test_paths(&root);
        let old_commit = "1111111111111111111111111111111111111111";
        let new_commit = "2222222222222222222222222222222222222222";
        install_fixture(&paths, old_commit, "old-version");

        let new_archive = valid_vscode_tarball("new-version");
        let new_hex = format_sha256_hex(&sha256_bytes(&new_archive));
        let fetcher = FakeFetcher {
            metadata_json: metadata_for(new_commit, "1.99.0", &new_hex),
            archive_bytes: new_archive,
            fail_download: None,
        };
        let outcome =
            sync_with(&paths, METADATA_URL, Ok(()), &fetcher, &|_| true).expect("deferred");
        assert_eq!(
            outcome,
            SyncOutcome::DeferredRunning {
                target_commit: new_commit.into(),
            }
        );
        assert_eq!(
            fs::read_to_string(paths.install_dir().join("marker.txt")).expect("marker"),
            "old-version"
        );
    }
}
