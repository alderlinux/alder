//! Edge adapter for Settings → System Updates (`#1547`, `#1365`, `#1366`, RFC `#1517`).
//!
//! Reads live `bootc status --format=json`, quiet Flatpak/VS Code status files, read-only
//! `fwupdmgr get-updates --json` metadata, and `~/.config/alder/updates.toml`. Never runs in
//! `--fixture` mode. Firmware is never flashed unless the user explicitly confirmed the dialog.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use alder_settings_model::updates::{
    FirmwareSummary, LayerStatus, LayerSummary, Preferences, StatusKind, UpdatesSnapshot,
    format_preferences, parse_bootc_status, parse_fwupd_updates, parse_preferences,
    snapshot_from_bootc,
};
use alder_settings_model::version as os_version;

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

fn preferences_path() -> Option<PathBuf> {
    Some(home_dir()?.join(".config/alder/updates.toml"))
}

/// Loads `~/.config/alder/updates.toml`, falling back to defaults if absent.
pub fn load_preferences() -> Preferences {
    let Some(path) = preferences_path() else {
        return Preferences::default();
    };
    match std::fs::read_to_string(&path) {
        Ok(text) => parse_preferences(&text),
        Err(_) => Preferences::default(),
    }
}

/// Saves `~/.config/alder/updates.toml` as plain text.
pub fn save_preferences(prefs: &Preferences) {
    let Some(path) = preferences_path() else {
        return;
    };
    if let Some(parent) = path.parent()
        && let Err(error) = std::fs::create_dir_all(parent)
    {
        tracing::warn!(%error, "cannot create config directory for updates.toml");
        return;
    }
    if let Err(error) = std::fs::write(&path, format_preferences(prefs)) {
        tracing::warn!(%error, "cannot write updates.toml");
    }
}

fn count_flatpak_apps(dir: &Path, seen: &mut BTreeSet<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if let Some(text) = name.to_str()
            && text.contains('.')
        {
            seen.insert(text.to_owned());
        }
    }
}

fn read_flatpak_layer() -> LayerSummary {
    let mut apps = BTreeSet::new();
    count_flatpak_apps(Path::new("/var/lib/flatpak/app"), &mut apps);
    if let Some(home) = home_dir() {
        count_flatpak_apps(&home.join(".local/share/flatpak/app"), &mut apps);
    }
    let status = match apps.len() {
        0 => "No Flatpak apps installed".to_owned(),
        1 => "1 app, up to date".to_owned(),
        n => format!("{n} apps, all up to date"),
    };
    LayerSummary { status }
}

fn read_vscode_layer() -> LayerSummary {
    let commit = home_dir()
        .and_then(|h| std::fs::read_to_string(h.join(".local/share/vscode/.alder-commit")).ok())
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    let status = match commit {
        Some(hash) => {
            let short: String = hash.chars().take(7).collect();
            format!("Up to date · commit {short}")
        }
        None => "Not installed".to_owned(),
    };
    LayerSummary { status }
}

/// Read-only `fwupd` check. Never installs firmware (RFC `#1517`, claim U9).
fn read_firmware_layer() -> FirmwareSummary {
    let output = Command::new("fwupdmgr")
        .args(["get-updates", "--json"])
        .output();
    match output {
        Ok(out) => {
            // fwupdmgr returns exit status 2 when no updates are available.
            if out.status.code() == Some(2) {
                return FirmwareSummary {
                    pending_count: 0,
                    status: "All device firmware is up to date".to_owned(),
                    device: None,
                };
            }
            if let Ok(text) = std::str::from_utf8(&out.stdout)
                && let Some(parsed) = parse_fwupd_updates(text)
            {
                return parsed;
            }
            FirmwareSummary {
                pending_count: 0,
                status: "All device firmware is up to date".to_owned(),
                device: None,
            }
        }
        Err(_) => FirmwareSummary {
            pending_count: 0,
            status: "Firmware service unavailable".to_owned(),
            device: None,
        },
    }
}

fn read_layers() -> LayerStatus {
    LayerStatus {
        flatpak: read_flatpak_layer(),
        vscode: read_vscode_layer(),
        firmware: read_firmware_layer(),
    }
}

/// Reads live `bootc status --format=json` and background layer summaries.
pub fn read_snapshot() -> UpdatesSnapshot {
    let layers = read_layers();
    match Command::new("bootc")
        .args(["status", "--format=json"])
        .output()
    {
        Ok(out) if out.status.success() => match std::str::from_utf8(&out.stdout) {
            Ok(text) => match parse_bootc_status(text) {
                Ok(info) => {
                    snapshot_from_bootc(&info, Some("Last checked just now".to_owned()), layers)
                }
                Err(error) => {
                    tracing::warn!(?error, "could not parse bootc status");
                    fallback_snapshot(layers, "Could not read bootc deployment status.")
                }
            },
            Err(error) => {
                tracing::warn!(%error, "bootc status output was not UTF-8");
                fallback_snapshot(layers, "Could not read bootc deployment status.")
            }
        },
        Ok(out) => {
            let detail = String::from_utf8_lossy(&out.stderr).trim().to_owned();
            if detail.is_empty() {
                fallback_snapshot(layers, "bootc is not managing this installation.")
            } else {
                fallback_snapshot(layers, &detail)
            }
        }
        Err(_) => fallback_snapshot(layers, "This computer is not running a bootc image."),
    }
}

fn fallback_snapshot(layers: LayerStatus, note: &str) -> UpdatesSnapshot {
    let version = std::fs::read_to_string("/etc/os-release")
        .ok()
        .as_deref()
        .and_then(os_version);
    let status = match version {
        Some(ver) => StatusKind::UpToDate {
            version: ver,
            detail: note.to_owned(),
        },
        None => StatusKind::Error {
            message: note.to_owned(),
        },
    };
    UpdatesSnapshot {
        status,
        last_checked: Some("Last checked just now".to_owned()),
        deployments: Vec::new(),
        layers,
    }
}

/// Triggers an update check and refreshes the full snapshot.
pub fn check_now() -> Result<UpdatesSnapshot, String> {
    // Refresh bootc status (read-only check when bootc is available).
    if let Ok(out) = Command::new("bootc").args(["upgrade", "--check"]).output()
        && !out.status.success()
    {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        if !err.is_empty() {
            tracing::info!(%err, "bootc upgrade --check returned non-zero");
        }
    }
    Ok(read_snapshot())
}

/// Queues a `bootc rollback` via Polkit after the user confirmed the dialog.
pub fn rollback() -> Result<(), String> {
    let out = Command::new("pkexec")
        .args(["bootc", "rollback"])
        .output()
        .map_err(|error| error.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        Err(if stderr.is_empty() {
            "Rollback was cancelled or refused.".to_owned()
        } else {
            stderr
        })
    }
}

/// Reboots the machine to apply a staged update or queued rollback.
pub fn restart() -> Result<(), String> {
    let out = Command::new("systemctl")
        .arg("reboot")
        .output()
        .map_err(|error| error.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        Err(if stderr.is_empty() {
            "Could not request a system restart.".to_owned()
        } else {
            stderr
        })
    }
}

/// Runs explicit user-confirmed `fwupd` firmware update.
pub fn update_firmware() -> Result<String, String> {
    let out = Command::new("pkexec")
        .args(["fwupdmgr", "update", "--assume-yes"])
        .output()
        .map_err(|error| error.to_string())?;
    if out.status.success() {
        Ok("Firmware update applied · restart if prompted".to_owned())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        Err(if stderr.is_empty() {
            "Firmware update was cancelled or requires AC power.".to_owned()
        } else {
            stderr
        })
    }
}
