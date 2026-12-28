//! Pure decision logic for native VS Code installation and updates.
//!
//! No filesystem, network, environment, or process I/O happens here.

use std::io::Read;
use std::path::{Component, Path, PathBuf};

use serde::Deserialize;
use sha2::{Digest, Sha256};
use thiserror::Error;

/// The only hosts `alder-vscode-sync` will contact for VS Code metadata or archives.
pub const ALLOWED_HOSTS: [&str; 2] = [
    "update.code.visualstudio.com",
    "vscode.download.prss.microsoft.com",
];

/// Supported CPU architectures for Microsoft's Linux tarball builds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arch {
    /// 64-bit x86 (`linux-x64`).
    X64,
    /// 64-bit ARM (`linux-arm64`).
    Arm64,
}

impl Arch {
    /// Architecture of the running binary, if supported by Microsoft's Linux builds.
    #[must_use]
    pub const fn current() -> Option<Self> {
        #[cfg(target_arch = "x86_64")]
        {
            Some(Self::X64)
        }
        #[cfg(target_arch = "aarch64")]
        {
            Some(Self::Arm64)
        }
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        {
            None
        }
    }

    /// The Microsoft update API target identifier.
    #[must_use]
    pub const fn api_target(self) -> &'static str {
        match self {
            Self::X64 => "linux-x64",
            Self::Arm64 => "linux-arm64",
        }
    }

    /// Official Microsoft stable metadata URL for this architecture.
    #[must_use]
    pub fn metadata_url(self) -> String {
        format!(
            "https://update.code.visualstudio.com/api/update/{}/stable/latest",
            self.api_target()
        )
    }
}

/// Validated release metadata parsed from Microsoft's stable update endpoint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseMetadata {
    /// Allowlisted HTTPS URL for the `.tar.gz` archive.
    pub url: String,
    /// Commit hash identifying the build (normalized lowercase ASCII hex).
    pub version: String,
    /// Human-readable version (for example `1.99.0`).
    pub product_version: String,
    /// Expected SHA-256 digest of the `.tar.gz` archive.
    pub sha256: [u8; 32],
    /// Lowercase hex encoding of [`Self::sha256`].
    pub sha256_hex: String,
}

/// Whether an install or update is needed compared to the commit currently on disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateDecision {
    /// No installation exists yet.
    Install,
    /// Installed commit already matches the target commit.
    UpToDate,
    /// Installed commit differs from the target commit.
    Update {
        /// Commit currently installed.
        from: String,
        /// Target commit published by Microsoft.
        to: String,
    },
}

/// Why background sync was skipped under Alder's download rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkipReason {
    /// NetworkManager reports no network connection (`State < 50`).
    Offline,
    /// NetworkManager reports a metered connection (`Metered` is 1 or 3).
    Metered,
    /// On battery with charge under 40%.
    LowBattery(u8),
}

impl std::fmt::Display for SkipReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Offline => f.write_str("there is no network connection"),
            Self::Metered => f.write_str("the connection is metered"),
            Self::LowBattery(pct) => write!(f, "on battery at {pct}%"),
        }
    }
}

/// Errors produced during metadata validation, verification, extraction, or atomic swap.
#[derive(Debug, Error)]
pub enum SyncError {
    /// Running on an architecture Microsoft does not publish tarballs for.
    #[error("unsupported CPU architecture for native VS Code")]
    UnsupportedArch,
    /// Metadata JSON was malformed or missing required fields.
    #[error("invalid VS Code release metadata: {0}")]
    InvalidMetadata(String),
    /// A URL failed the HTTPS scheme or Microsoft host allowlist check.
    #[error("untrusted download URL: {0}")]
    UntrustedUrl(String),
    /// Downloaded archive digest did not match the metadata's `sha256hash` (VS1).
    #[error("archive SHA-256 mismatch: expected {expected}, got {actual}")]
    ChecksumMismatch {
        /// Digest advertised by Microsoft metadata.
        expected: String,
        /// Digest computed over the downloaded archive.
        actual: String,
    },
    /// An archive entry tried to write outside the staging root.
    #[error("unsafe archive entry path: {0}")]
    UnsafeArchivePath(String),
    /// An archive symlink or hardlink tried to point outside the staging root.
    #[error("unsafe archive link {entry} -> {target}")]
    UnsafeArchiveLink {
        /// Entry path inside the archive.
        entry: String,
        /// Disallowed target path.
        target: String,
    },
    /// Archive contained a disallowed special file (device node, FIFO, etc.).
    #[error("unsupported archive entry type: {entry}")]
    UnsupportedArchiveEntry {
        /// Entry path inside the archive.
        entry: String,
    },
    /// Extracted archive did not contain an executable `bin/code`.
    #[error("extracted archive is missing bin/code: {0}")]
    MissingBinary(String),
    /// Network download command failed.
    #[error("download failed: {0}")]
    DownloadFailed(String),
    /// Missing environment paths (such as `HOME`).
    #[error("cannot determine user directories: {0}")]
    MissingPaths(String),
    /// Filesystem or OS error.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Deserialize)]
struct RawMetadata {
    url: String,
    version: String,
    #[serde(default, rename = "productVersion")]
    product_version: Option<String>,
    #[serde(default)]
    name: Option<String>,
    sha256hash: String,
}

/// Validates that `raw` is a clean `https://` URL pointing strictly to an allowlisted Microsoft host.
pub fn validate_download_url(raw: &str) -> Result<(), SyncError> {
    if raw.is_empty()
        || raw
            .bytes()
            .any(|b| b.is_ascii_control() || b.is_ascii_whitespace() || b == b'\\')
    {
        return Err(SyncError::UntrustedUrl(raw.to_owned()));
    }
    let Some(rest) = raw.strip_prefix("https://") else {
        return Err(SyncError::UntrustedUrl(raw.to_owned()));
    };
    let Some((authority, path)) = rest.split_once('/') else {
        return Err(SyncError::UntrustedUrl(raw.to_owned()));
    };
    if authority.is_empty()
        || path.is_empty()
        || authority.contains('@')
        || authority.contains(':')
        || authority.contains('?')
        || authority.contains('#')
    {
        return Err(SyncError::UntrustedUrl(raw.to_owned()));
    }
    let host_allowed = ALLOWED_HOSTS
        .iter()
        .any(|allowed| authority.eq_ignore_ascii_case(allowed));
    if !host_allowed {
        return Err(SyncError::UntrustedUrl(raw.to_owned()));
    }
    Ok(())
}

/// Parses a 64-character hex SHA-256 digest into 32 raw bytes.
pub fn parse_sha256_hex(hex: &str) -> Result<[u8; 32], SyncError> {
    let trimmed = hex.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() != 64 {
        return Err(SyncError::InvalidMetadata(format!(
            "sha256hash must be 64 hex chars, got {}",
            bytes.len()
        )));
    }
    let mut out = [0u8; 32];
    let (pairs, _) = bytes.as_chunks::<2>();
    for (slot, pair) in out.iter_mut().zip(pairs) {
        let hi = hex_nibble(pair[0])
            .ok_or_else(|| SyncError::InvalidMetadata("non-hex character in sha256hash".into()))?;
        let lo = hex_nibble(pair[1])
            .ok_or_else(|| SyncError::InvalidMetadata("non-hex character in sha256hash".into()))?;
        *slot = (hi << 4) | lo;
    }
    Ok(out)
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Encodes a 32-byte SHA-256 digest as 64 lowercase ASCII hex characters.
#[must_use]
pub fn format_sha256_hex(digest: &[u8; 32]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64);
    for &byte in digest {
        out.push(char::from(HEX[usize::from(byte >> 4)]));
        out.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    out
}

/// Parses and validates Microsoft's VS Code update metadata JSON.
pub fn parse_metadata(json: &str) -> Result<ReleaseMetadata, SyncError> {
    let raw: RawMetadata =
        serde_json::from_str(json).map_err(|e| SyncError::InvalidMetadata(e.to_string()))?;
    validate_download_url(&raw.url)?;

    let commit = raw.version.trim();
    if !(7..=64).contains(&commit.len()) || !commit.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(SyncError::InvalidMetadata(format!(
            "invalid commit hash: {commit:?}"
        )));
    }
    let version = commit.to_ascii_lowercase();

    let sha256 = parse_sha256_hex(&raw.sha256hash)?;
    let sha256_hex = format_sha256_hex(&sha256);

    let product_version = raw
        .product_version
        .or(raw.name)
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| version.clone());
    if product_version
        .bytes()
        .any(|b| b.is_ascii_control() || b == b'\0')
    {
        return Err(SyncError::InvalidMetadata(
            "productVersion contains control characters".into(),
        ));
    }

    Ok(ReleaseMetadata {
        url: raw.url,
        version,
        product_version,
        sha256,
        sha256_hex,
    })
}

/// Compares the installed commit recorded in `.alder-commit` against the published target commit.
#[must_use]
pub fn compare_commit(installed: Option<&str>, target_commit: &str) -> UpdateDecision {
    let target = target_commit.trim().to_ascii_lowercase();
    match installed.map(str::trim).filter(|s| !s.is_empty()) {
        None => UpdateDecision::Install,
        Some(current) if current.eq_ignore_ascii_case(&target) => UpdateDecision::UpToDate,
        Some(current) => UpdateDecision::Update {
            from: current.to_ascii_lowercase(),
            to: target,
        },
    }
}

/// Computes the SHA-256 digest of a byte slice.
#[must_use]
pub fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hasher.finalize().into()
}

/// Verifies that `data` matches `expected` SHA-256 digest.
pub fn verify_sha256_bytes(data: &[u8], expected: &[u8; 32]) -> Result<(), SyncError> {
    let actual = sha256_bytes(data);
    if actual != *expected {
        return Err(SyncError::ChecksumMismatch {
            expected: format_sha256_hex(expected),
            actual: format_sha256_hex(&actual),
        });
    }
    Ok(())
}

/// Streams a reader and verifies its SHA-256 digest against `expected`.
pub fn verify_sha256_reader<R: Read>(mut reader: R, expected: &[u8; 32]) -> Result<(), SyncError> {
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let actual: [u8; 32] = hasher.finalize().into();
    if actual != *expected {
        return Err(SyncError::ChecksumMismatch {
            expected: format_sha256_hex(expected),
            actual: format_sha256_hex(&actual),
        });
    }
    Ok(())
}

/// Validates and normalizes an archive entry path so it stays strictly inside the staging root.
///
/// Returns `Ok(None)` for a bare `.` root directory entry, `Ok(Some(clean))` for a safe relative
/// path made only of normal components, and `Err(SyncError::UnsafeArchivePath)` for absolute
/// paths, `..` traversal, Windows-style prefixes, or NUL bytes.
pub fn confine_relative_path(path: &Path) -> Result<Option<PathBuf>, SyncError> {
    if path.as_os_str().as_encoded_bytes().contains(&0) {
        return Err(SyncError::UnsafeArchivePath(path.display().to_string()));
    }
    let mut clean = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::Normal(part) => {
                if part.is_empty() || part.as_encoded_bytes().contains(&0) {
                    return Err(SyncError::UnsafeArchivePath(path.display().to_string()));
                }
                clean.push(part);
            }
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(SyncError::UnsafeArchivePath(path.display().to_string()));
            }
        }
    }
    if clean.as_os_str().is_empty() {
        Ok(None)
    } else {
        Ok(Some(clean))
    }
}

/// Validates that a symlink at `entry_rel` pointing to `target` cannot escape the staging root.
///
/// Rejects empty targets, NUL bytes, absolute targets, and any relative traversal (`..`) that
/// climbs above the staging root directory.
pub fn confine_link_target(entry_rel: &Path, target: &Path) -> Result<PathBuf, SyncError> {
    let reject = || SyncError::UnsafeArchiveLink {
        entry: entry_rel.display().to_string(),
        target: target.display().to_string(),
    };
    if target.as_os_str().is_empty() || target.as_os_str().as_encoded_bytes().contains(&0) {
        return Err(reject());
    }
    let mut stack: Vec<std::ffi::OsString> = entry_rel
        .parent()
        .map(|parent| {
            parent
                .components()
                .filter_map(|c| match c {
                    Component::Normal(s) => Some(s.to_os_string()),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();

    for comp in target.components() {
        match comp {
            Component::CurDir => {}
            Component::Normal(part) => {
                if part.is_empty() || part.as_encoded_bytes().contains(&0) {
                    return Err(reject());
                }
                stack.push(part.to_os_string());
            }
            Component::ParentDir => {
                if stack.pop().is_none() {
                    return Err(reject());
                }
            }
            Component::RootDir | Component::Prefix(_) => return Err(reject()),
        }
    }
    let mut resolved = PathBuf::new();
    for seg in stack {
        resolved.push(seg);
    }
    Ok(resolved)
}

/// Evaluates Alder's background download rules (`alder-download-rules`).
///
/// Missing readings (`None`, when NetworkManager or UPower is absent) do not cause a skip.
pub fn evaluate_download_rules(
    nm_state: Option<u32>,
    nm_metered: Option<u32>,
    on_battery: Option<bool>,
    battery_pct: Option<f64>,
) -> Result<(), SkipReason> {
    if let Some(state) = nm_state
        && state < 50
    {
        return Err(SkipReason::Offline);
    }
    if matches!(nm_metered, Some(1 | 3)) {
        return Err(SkipReason::Metered);
    }
    if on_battery == Some(true)
        && let Some(pct) = battery_pct
        && pct.is_finite()
        && pct < 40.0
    {
        let rounded = pct.clamp(0.0, 100.0).trunc() as u8;
        return Err(SkipReason::LowBattery(rounded));
    }
    Ok(())
}

/// Parses `busctl get-property` output of the form `"u 70"` into a `u32`.
#[must_use]
pub fn parse_busctl_u32(output: &str) -> Option<u32> {
    output.split_whitespace().nth(1)?.parse().ok()
}

/// Parses `busctl get-property` output of the form `"b true"` into a `bool`.
#[must_use]
pub fn parse_busctl_bool(output: &str) -> Option<bool> {
    match output.split_whitespace().nth(1)? {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

/// Parses `busctl get-property` output of the form `"d 82.5"` into an `f64`.
#[must_use]
pub fn parse_busctl_f64(output: &str) -> Option<f64> {
    output.split_whitespace().nth(1)?.parse().ok()
}

/// Determines whether a running process belongs to the VS Code installation under `install_dir`.
///
/// Matches `/proc/<pid>/exe` (including `(deleted)` suffixes when replaced) or `/proc/<pid>/cmdline`
/// argument 0 pointing into `install_dir`.
#[must_use]
pub fn process_is_vscode(exe: Option<&Path>, cmdline: &[u8], install_dir: &Path) -> bool {
    if let Some(exe_path) = exe
        && path_under_install(exe_path, install_dir)
    {
        return true;
    }
    if let Some(arg0) = cmdline.split(|&b| b == 0).next()
        && !arg0.is_empty()
        && let Ok(text) = std::str::from_utf8(arg0)
        && path_under_install(Path::new(text), install_dir)
    {
        return true;
    }
    false
}

fn path_under_install(candidate: &Path, install_dir: &Path) -> bool {
    if candidate.starts_with(install_dir) {
        return true;
    }
    let Some(s) = candidate.to_str() else {
        return false;
    };
    s.strip_suffix(" (deleted)")
        .is_some_and(|trimmed| Path::new(trimmed).starts_with(install_dir))
}

/// Renders `~/.local/share/applications/code.desktop` for native user-space VS Code.
///
/// Passes `XDG_CURRENT_DESKTOP=Alder:GNOME` so Electron unlocks `gnome-keyring` via libsecret
/// and `--ozone-platform-hint=auto` for native Wayland on KWin.
#[must_use]
pub fn render_desktop_entry(install_dir: &Path) -> String {
    let icon = install_dir
        .join("resources/app/resources/linux/code.png")
        .display()
        .to_string();
    format!(
        "[Desktop Entry]\n\
         Name=Visual Studio Code\n\
         Comment=Code Editing. Redefined.\n\
         GenericName=Text Editor\n\
         Exec=env XDG_CURRENT_DESKTOP=Alder:GNOME /usr/bin/code --ozone-platform-hint=auto %F\n\
         Icon={icon}\n\
         Type=Application\n\
         StartupNotify=false\n\
         StartupWMClass=Code\n\
         Categories=TextEditor;Development;IDE;\n\
         MimeType=application/x-code-workspace;\n\
         Actions=new-empty-window;\n\
         Keywords=vscode;\n\
         \n\
         [Desktop Action new-empty-window]\n\
         Name=New Empty Window\n\
         Exec=env XDG_CURRENT_DESKTOP=Alder:GNOME /usr/bin/code --ozone-platform-hint=auto --new-window %F\n\
         Icon={icon}\n"
    )
}

/// Renders `~/.local/share/applications/code-url-handler.desktop` for `vscode://` URIs.
#[must_use]
pub fn render_url_handler_desktop_entry(install_dir: &Path) -> String {
    let icon = install_dir
        .join("resources/app/resources/linux/code.png")
        .display()
        .to_string();
    format!(
        "[Desktop Entry]\n\
         Name=Visual Studio Code - URL Handler\n\
         Comment=Code Editing. Redefined.\n\
         GenericName=Text Editor\n\
         Exec=env XDG_CURRENT_DESKTOP=Alder:GNOME /usr/bin/code --ozone-platform-hint=auto --open-url %U\n\
         Icon={icon}\n\
         Type=Application\n\
         NoDisplay=true\n\
         StartupNotify=true\n\
         Categories=Utility;TextEditor;Development;IDE;\n\
         MimeType=x-scheme-handler/vscode;\n\
         Keywords=vscode;\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const SAMPLE_COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
    const SAMPLE_SHA256: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    fn sample_json(url: &str, version: &str, sha256: &str) -> String {
        serde_json::json!({
            "url": url,
            "name": "1.99.0",
            "version": version,
            "productVersion": "1.99.0",
            "sha256hash": sha256
        })
        .to_string()
    }

    #[test]
    fn metadata_parses_valid_microsoft_payload() {
        let url =
            "https://vscode.download.prss.microsoft.com/dbazure/download/stable/abc/code.tar.gz";
        let meta = parse_metadata(&sample_json(url, SAMPLE_COMMIT, SAMPLE_SHA256)).expect("valid");
        assert_eq!(meta.url, url);
        assert_eq!(meta.version, SAMPLE_COMMIT);
        assert_eq!(meta.product_version, "1.99.0");
        assert_eq!(meta.sha256_hex, SAMPLE_SHA256);
    }

    #[test]
    fn vscode_verify_before_swap_rejects_untrusted_urls() {
        let bad_urls = [
            "http://update.code.visualstudio.com/api/update/linux-x64/stable/latest",
            "https://evil.example.com/code.tar.gz",
            "https://update.code.visualstudio.com.evil.com/code.tar.gz",
            "https://update.code.visualstudio.com@evil.com/code.tar.gz",
            "https://vscode.download.prss.microsoft.com:8443/code.tar.gz",
            "https://vscode.download.prss.microsoft.com",
            "https://vscode.download.prss.microsoft.com/",
            "https://update.code.visualstudio.com/a b",
            "file:///tmp/code.tar.gz",
        ];
        for url in bad_urls {
            assert!(
                validate_download_url(url).is_err(),
                "must reject URL: {url}"
            );
            assert!(
                parse_metadata(&sample_json(url, SAMPLE_COMMIT, SAMPLE_SHA256)).is_err(),
                "metadata must reject URL: {url}"
            );
        }
        assert!(
            validate_download_url(
                "https://update.code.visualstudio.com/commit:abc/linux-x64/stable"
            )
            .is_ok()
        );
        assert!(
            validate_download_url(
                "https://vscode.download.prss.microsoft.com/dbazure/download/stable/abc/code.tar.gz"
            )
            .is_ok()
        );
    }

    #[test]
    fn vscode_verify_before_swap_detects_digest_mismatch() {
        let payload = b"legitimate archive payload";
        let digest = sha256_bytes(payload);
        assert!(verify_sha256_bytes(payload, &digest).is_ok());

        let mut corrupted = payload.to_vec();
        corrupted[0] ^= 0x01;
        let err = verify_sha256_bytes(&corrupted, &digest).expect_err("corrupted must fail");
        assert!(matches!(err, SyncError::ChecksumMismatch { .. }));
    }

    #[test]
    fn commit_comparison_handles_install_same_and_update() {
        assert_eq!(compare_commit(None, SAMPLE_COMMIT), UpdateDecision::Install);
        assert_eq!(
            compare_commit(Some("   \n"), SAMPLE_COMMIT),
            UpdateDecision::Install
        );
        assert_eq!(
            compare_commit(Some(&SAMPLE_COMMIT.to_ascii_uppercase()), SAMPLE_COMMIT),
            UpdateDecision::UpToDate
        );
        assert_eq!(
            compare_commit(Some("abcdef1234"), SAMPLE_COMMIT),
            UpdateDecision::Update {
                from: "abcdef1234".into(),
                to: SAMPLE_COMMIT.into(),
            }
        );
    }

    #[test]
    fn desktop_entries_configure_keyring_and_wayland() {
        let install_dir = Path::new("/home/alex/.local/share/vscode");
        let main = render_desktop_entry(install_dir);
        assert!(main.contains("XDG_CURRENT_DESKTOP=Alder:GNOME"));
        assert!(main.contains("--ozone-platform-hint=auto"));
        assert!(main.contains(
            "Icon=/home/alex/.local/share/vscode/resources/app/resources/linux/code.png"
        ));
        assert!(main.contains("StartupWMClass=Code"));
        assert!(!main.contains("NoDisplay=true"));

        let handler = render_url_handler_desktop_entry(install_dir);
        assert!(handler.contains("XDG_CURRENT_DESKTOP=Alder:GNOME"));
        assert!(handler.contains("--ozone-platform-hint=auto --open-url %U"));
        assert!(handler.contains("NoDisplay=true"));
        assert!(handler.contains("MimeType=x-scheme-handler/vscode;"));
    }

    #[test]
    fn download_rules_match_alder_download_rules() {
        assert_eq!(evaluate_download_rules(None, None, None, None), Ok(()));
        assert_eq!(
            evaluate_download_rules(Some(70), Some(2), Some(false), Some(15.0)),
            Ok(())
        );
        assert_eq!(
            evaluate_download_rules(Some(20), Some(2), Some(false), None),
            Err(SkipReason::Offline)
        );
        assert_eq!(
            evaluate_download_rules(Some(70), Some(1), Some(false), None),
            Err(SkipReason::Metered)
        );
        assert_eq!(
            evaluate_download_rules(Some(70), Some(3), Some(false), None),
            Err(SkipReason::Metered)
        );
        assert_eq!(
            evaluate_download_rules(Some(70), Some(2), Some(true), Some(39.9)),
            Err(SkipReason::LowBattery(39))
        );
        assert_eq!(
            evaluate_download_rules(Some(70), Some(2), Some(true), Some(40.0)),
            Ok(())
        );
    }

    #[test]
    fn busctl_parsers_extract_typed_values() {
        assert_eq!(parse_busctl_u32("u 70\n"), Some(70));
        assert_eq!(parse_busctl_bool("b true\n"), Some(true));
        assert_eq!(parse_busctl_bool("b false\n"), Some(false));
        assert_eq!(parse_busctl_f64("d 42.5\n"), Some(42.5));
        assert_eq!(parse_busctl_u32(""), None);
    }

    #[test]
    fn process_matching_identifies_installed_vscode_only() {
        let dir = Path::new("/home/alex/.local/share/vscode");
        assert!(process_is_vscode(
            Some(Path::new("/home/alex/.local/share/vscode/code")),
            b"",
            dir
        ));
        assert!(process_is_vscode(
            Some(Path::new("/home/alex/.local/share/vscode/code (deleted)")),
            b"",
            dir
        ));
        assert!(process_is_vscode(
            Some(Path::new("/usr/bin/bash")),
            b"/home/alex/.local/share/vscode/bin/code\0--folder-uri\0",
            dir
        ));
        assert!(!process_is_vscode(
            Some(Path::new("/usr/libexec/alder-vscode-sync")),
            b"/usr/libexec/alder-vscode-sync\0",
            dir
        ));
    }

    #[test]
    fn archive_path_and_link_confinement_blocks_escapes() {
        assert_eq!(
            confine_relative_path(Path::new("./VSCode-linux-x64/bin/code")).expect("safe"),
            Some(PathBuf::from("VSCode-linux-x64/bin/code"))
        );
        assert_eq!(confine_relative_path(Path::new(".")).expect("dot"), None);
        for bad in ["/etc/passwd", "../evil", "a/../../evil", "a/../b"] {
            assert!(
                confine_relative_path(Path::new(bad)).is_err(),
                "must reject {bad}"
            );
        }

        // Valid internal relative symlink.
        assert_eq!(
            confine_link_target(Path::new("a/bin/code"), Path::new("../lib/code")).expect("safe"),
            PathBuf::from("a/lib/code")
        );
        // Escaping symlinks.
        for (entry, target) in [
            ("a/bin/code", "../../../etc/passwd"),
            ("code", "../outside"),
            ("a/link", "/etc/passwd"),
            ("a/link", ""),
        ] {
            assert!(
                confine_link_target(Path::new(entry), Path::new(target)).is_err(),
                "must reject {entry} -> {target}"
            );
        }
    }

    proptest! {
        /// VS1 property: flipping any single bit in any non-empty archive payload always fails
        /// SHA-256 verification before extraction or swap.
        #[test]
        fn vs1_verify_before_swap_bitflip_always_fails(
            payload in proptest::collection::vec(any::<u8>(), 1..4096),
            idx in any::<usize>(),
            bit in 0u8..8,
        ) {
            let expected = sha256_bytes(&payload);
            prop_assert!(verify_sha256_bytes(&payload, &expected).is_ok());

            let mut mutated = payload;
            let pos = idx % mutated.len();
            mutated[pos] ^= 1u8 << bit;
            let mismatched = matches!(
                verify_sha256_bytes(&mutated, &expected),
                Err(SyncError::ChecksumMismatch { .. })
            );
            prop_assert!(mismatched);
        }

        /// VS1 property: any HTTPS URL whose host is not one of the two Microsoft hosts is rejected.
        #[test]
        fn vscode_verify_before_swap_rejects_arbitrary_non_microsoft_hosts(
            host in "[a-z0-9-]{1,20}\\.[a-z]{2,8}",
            path in "/[a-zA-Z0-9._/-]{1,40}",
        ) {
            prop_assume!(!ALLOWED_HOSTS.iter().any(|h| host.eq_ignore_ascii_case(h)));
            let url = format!("https://{host}{path}");
            prop_assert!(validate_download_url(&url).is_err());
        }

        /// VS2 property: any archive path containing a `..` component is always rejected.
        #[test]
        fn vs2_atomic_swap_confinement_rejects_parent_dir_traversal(
            prefix in proptest::collection::vec("[a-z0-9_-]{1,8}", 0..4),
            suffix in proptest::collection::vec("[a-z0-9_-]{1,8}", 0..4),
        ) {
            let mut p = PathBuf::new();
            for s in prefix {
                p.push(s);
            }
            p.push("..");
            for s in suffix {
                p.push(s);
            }
            prop_assert!(confine_relative_path(&p).is_err());
        }
    }

    /// VS4: neither the Flatpak preinstall manifest nor the image recipe redistributes VS Code
    /// or enables a Microsoft package repository.
    #[test]
    fn vs4_no_redistribution_preinstall_and_containerfile() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .expect("workspace root");
        let preinstall = std::fs::read_to_string(
            root.join("image/rootfs/usr/share/flatpak/preinstall.d/alder.preinstall"),
        )
        .expect("read alder.preinstall");
        assert!(
            !preinstall.contains("com.visualstudio.code"),
            "alder.preinstall must not list com.visualstudio.code"
        );
        let containerfile =
            std::fs::read_to_string(root.join("image/Containerfile")).expect("read Containerfile");
        assert!(
            !containerfile.contains("packages.microsoft.com"),
            "Containerfile must not add a Microsoft package repository"
        );
        assert!(
            !containerfile.contains("update.code.visualstudio.com"),
            "Containerfile must not bake Microsoft VS Code binaries into the image"
        );
    }
}
