//! Host system adapters: HTTPS downloads via `curl`, Alder download rules via `busctl`, and
//! running-process inspection via `/proc`.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::process::{Command, Stdio};

use crate::core::{
    SkipReason, SyncError, evaluate_download_rules, parse_busctl_bool, parse_busctl_f64,
    parse_busctl_u32, process_is_vscode, validate_download_url,
};
use crate::sync::Fetcher;

/// HTTPS fetcher backed by the system `curl` binary with strict TLS and redirect rules.
#[derive(Clone, Copy, Debug, Default)]
pub struct CurlFetcher;

impl Fetcher for CurlFetcher {
    fn fetch_metadata(&self, url: &str) -> Result<String, SyncError> {
        validate_download_url(url)?;
        let out = Command::new("curl")
            .args([
                "--proto",
                "=https",
                "--proto-redir",
                "=https",
                "--tlsv1.2",
                "--fail",
                "--silent",
                "--show-error",
                "--location",
                "--max-redirs",
                "5",
                "--connect-timeout",
                "30",
                "--max-time",
                "60",
                "--",
                url,
            ])
            .stdin(Stdio::null())
            .output()
            .map_err(|e| SyncError::DownloadFailed(format!("failed to invoke curl: {e}")))?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
            return Err(SyncError::DownloadFailed(stderr));
        }
        String::from_utf8(out.stdout)
            .map_err(|e| SyncError::InvalidMetadata(format!("metadata is not UTF-8: {e}")))
    }

    fn download_archive(&self, url: &str, dest: &Path) -> Result<(), SyncError> {
        validate_download_url(url)?;
        let out = Command::new("curl")
            .args([
                "--proto",
                "=https",
                "--proto-redir",
                "=https",
                "--tlsv1.2",
                "--fail",
                "--silent",
                "--show-error",
                "--location",
                "--max-redirs",
                "5",
                "--connect-timeout",
                "30",
                "--max-time",
                "1800",
                "--output",
            ])
            .arg(dest)
            .args(["--", url])
            .stdin(Stdio::null())
            .output()
            .map_err(|e| SyncError::DownloadFailed(format!("failed to invoke curl: {e}")))?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
            return Err(SyncError::DownloadFailed(stderr));
        }
        Ok(())
    }
}

fn busctl_property(service: &str, object: &str, interface: &str, property: &str) -> Option<String> {
    let out = Command::new("busctl")
        .args(["get-property", service, object, interface, property])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Evaluates Alder's download rules (offline, metered, battery < 40%) via NetworkManager & UPower.
///
/// Matches `/usr/libexec/alder-download-rules`: an unavailable service does not cause a skip.
pub fn check_download_rules() -> Result<(), SkipReason> {
    const NM_SERVICE: &str = "org.freedesktop.NetworkManager";
    const NM_OBJECT: &str = "/org/freedesktop/NetworkManager";
    const UP_SERVICE: &str = "org.freedesktop.UPower";
    const UP_OBJECT: &str = "/org/freedesktop/UPower";

    let nm_state = busctl_property(NM_SERVICE, NM_OBJECT, NM_SERVICE, "State")
        .and_then(|s| parse_busctl_u32(&s));
    let nm_metered = busctl_property(NM_SERVICE, NM_OBJECT, NM_SERVICE, "Metered")
        .and_then(|s| parse_busctl_u32(&s));
    let on_battery = busctl_property(UP_SERVICE, UP_OBJECT, UP_SERVICE, "OnBattery")
        .and_then(|s| parse_busctl_bool(&s));
    let battery_pct = if on_battery == Some(true) {
        busctl_property(
            UP_SERVICE,
            "/org/freedesktop/UPower/devices/DisplayDevice",
            "org.freedesktop.UPower.Device",
            "Percentage",
        )
        .and_then(|s| parse_busctl_f64(&s))
    } else {
        None
    };

    evaluate_download_rules(nm_state, nm_metered, on_battery, battery_pct)
}

/// Checks whether the current user has any running VS Code process launched from `install_dir`.
#[must_use]
pub fn is_vscode_running(install_dir: &Path) -> bool {
    let my_pid = std::process::id();
    let my_uid = rustix::process::getuid().as_raw();
    let Ok(entries) = fs::read_dir("/proc") else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Ok(pid) = name.to_string_lossy().parse::<u32>() else {
            continue;
        };
        if pid == my_pid {
            continue;
        }
        let proc_dir = entry.path();
        if fs::metadata(&proc_dir).is_err_and(|_| true) {
            continue;
        }
        if let Ok(meta) = fs::metadata(&proc_dir)
            && meta.uid() != my_uid
        {
            continue;
        }
        let exe = fs::read_link(proc_dir.join("exe")).ok();
        let cmdline = fs::read(proc_dir.join("cmdline")).unwrap_or_default();
        if process_is_vscode(exe.as_deref(), &cmdline, install_dir) {
            return true;
        }
    }
    false
}
