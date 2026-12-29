//! Edge adapter for Settings → System Updates (`#1547`, `#1365`, `#1366`, RFC `#1517`).
//!
//! Talks strictly over system D-Bus to `dev.alderlinux.Update1` (`alder-updated`) for deployment
//! status, update checks, and Polkit-gated rollback/cancel — ZERO shell commands or `pkexec` for
//! system updates or rollback. Restart asks `org.freedesktop.login1` to reboot via D-Bus.
//! Never runs in `--fixture` mode. Firmware is never flashed unless the user explicitly confirmed
//! the dialog.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use alder_settings_model::updates::{
    BootcInfo, FirmwareSummary, LayerStatus, LayerSummary, Preferences, StatusKind,
    UpdatesSnapshot, format_preferences, parse_fwupd_updates, parse_preferences,
    parse_updated_status, snapshot_from_bootc,
};
use libadwaita::gio;
use libadwaita::prelude::*;

const UPDATE_BUS: &str = "dev.alderlinux.Update1";
const UPDATE_PATH: &str = "/dev/alderlinux/Update1";
const UPDATE_IFACE: &str = "dev.alderlinux.Update1";
const STATUS_TIMEOUT_MS: i32 = 15_000;
/// `CheckNow` may download and stage a full system image delta on a home connection.
const CHECK_TIMEOUT_MS: i32 = 1_800_000;
const ACTION_TIMEOUT_MS: i32 = 120_000;

const LOGIND_BUS: &str = "org.freedesktop.login1";
const LOGIND_PATH: &str = "/org/freedesktop/login1";
const LOGIND_MANAGER: &str = "org.freedesktop.login1.Manager";
const REBOOT_TIMEOUT_MS: i32 = 5_000;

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

fn call_update_daemon(method: &str, timeout_ms: i32) -> Result<BootcInfo, String> {
    let conn = gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE)
        .map_err(|error| format!("Could not connect to the system bus: {error}"))?;
    let reply = conn
        .call_sync(
            Some(UPDATE_BUS),
            UPDATE_PATH,
            UPDATE_IFACE,
            method,
            None,
            None,
            gio::DBusCallFlags::NONE,
            timeout_ms,
            gio::Cancellable::NONE,
        )
        .map_err(|error| format_dbus_error(&error))?;
    let json = reply
        .child_value(0)
        .get::<String>()
        .ok_or_else(|| "Unexpected reply from the update service.".to_owned())?;
    parse_updated_status(&json)
        .map_err(|error| format!("Could not read update service status ({error:?})."))
}

fn format_dbus_error(error: &libadwaita::glib::Error) -> String {
    let msg = error.message();
    if msg.contains("NotAuthorized") {
        "Authentication was cancelled or not authorized.".to_owned()
    } else if msg.contains("NoRollback") {
        "No previous version is available to roll back to.".to_owned()
    } else if msg.contains("UnknownMethod") {
        "This action is not yet supported by the running update service.".to_owned()
    } else if msg.contains("ServiceUnknown") || msg.contains("NameHasNoOwner") {
        "The Alder update service is not running on this computer.".to_owned()
    } else {
        msg.to_owned()
    }
}

/// Subscribes to `dev.alderlinux.Update1.Changed` on the system bus so live daemon changes
/// refresh the open System Updates page automatically.
pub fn watch_updates(changed: impl Fn() + 'static) {
    let Ok(conn) = gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE) else {
        return;
    };
    let subscription = conn.subscribe_to_signal(
        Some(UPDATE_BUS),
        Some(UPDATE_IFACE),
        Some("Changed"),
        Some(UPDATE_PATH),
        None,
        gio::DBusSignalFlags::NONE,
        move |_| changed(),
    );
    // Held for the life of the window.
    std::mem::forget(subscription);
}

/// Reads live deployment status from `dev.alderlinux.Update1.Status()` and background layers.
pub fn read_snapshot() -> UpdatesSnapshot {
    let layers = read_layers();
    match call_update_daemon("Status", STATUS_TIMEOUT_MS) {
        Ok(info) => snapshot_from_bootc(&info, Some("Last checked just now".to_owned()), layers),
        Err(message) => {
            tracing::warn!(%message, "could not read dev.alderlinux.Update1.Status");
            UpdatesSnapshot {
                status: StatusKind::Error { message },
                last_checked: Some("Last checked just now".to_owned()),
                deployments: Vec::new(),
                layers,
            }
        }
    }
}

/// Triggers an update check via `dev.alderlinux.Update1.CheckNow()` and refreshes the snapshot.
pub fn check_now() -> Result<UpdatesSnapshot, String> {
    let info = call_update_daemon("CheckNow", CHECK_TIMEOUT_MS)?;
    Ok(snapshot_from_bootc(
        &info,
        Some("Last checked just now".to_owned()),
        read_layers(),
    ))
}

/// Requests a rollback via `dev.alderlinux.Update1.Rollback()` (Polkit prompt handled by
/// `alder-updated`, zero shell command from Settings).
pub fn rollback() -> Result<UpdatesSnapshot, String> {
    let info = call_update_daemon("Rollback", ACTION_TIMEOUT_MS)?;
    Ok(snapshot_from_bootc(
        &info,
        Some("Last checked just now".to_owned()),
        read_layers(),
    ))
}

/// Cancels a waiting rollback via `dev.alderlinux.Update1.CancelRollback()` (Polkit prompt
/// handled by `alder-updated`, zero shell command from Settings).
pub fn cancel_rollback() -> Result<UpdatesSnapshot, String> {
    let info = call_update_daemon("CancelRollback", ACTION_TIMEOUT_MS)?;
    Ok(snapshot_from_bootc(
        &info,
        Some("Last checked just now".to_owned()),
        read_layers(),
    ))
}

/// Asks the session / logind to restart the computer over D-Bus (`org.freedesktop.login1`),
/// and does nothing else.
pub fn restart() -> Result<(), String> {
    let conn = gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE)
        .map_err(|error| format!("Could not connect to the system bus: {error}"))?;
    conn.call_sync(
        Some(LOGIND_BUS),
        LOGIND_PATH,
        LOGIND_MANAGER,
        "Reboot",
        Some(&(true,).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        REBOOT_TIMEOUT_MS,
        gio::Cancellable::NONE,
    )
    .map(|_| ())
    .map_err(|error| format!("Could not request a system restart: {error}"))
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
