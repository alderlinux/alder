//! `alder-updated`: the system update daemon and session notifier.
//!
//! - Owns `dev.alderlinux.Update1` on the system bus (`/dev/alderlinux/Update1`).
//! - Drives `alder-update-core` over `bootc`, `skopeo`, NetworkManager/UPower conditions
//!   (`alder-download-rules`), Polkit (`dev.alderlinux.update.manage`), and an atomic durable
//!   record at `/var/lib/alder-update/record.json`.
//! - Never invokes firmware installation (Claim U9) and has no dependency on `groves-client` or
//!   any `groves-*` crate (Claim U10).
//! - Runs as a user session notifier (`alder-updated --notify`) that listens for
//!   `dev.alderlinux.Update1` `Changed` signals, sends at most one clickable notification opening
//!   `alder-settings --page updates`, and clears stale notifications immediately after reboot
//!   (Claim U8, `#1430`).
#![forbid(unsafe_code)]

pub mod bootc;
pub mod conditions;
pub mod dbus;
pub mod notify;
pub mod polkit;
pub mod record_tree;
pub mod service;

/// System D-Bus well-known name owned by `alder-updated`.
pub const BUS_NAME: &str = "dev.alderlinux.Update1";
/// System D-Bus object path exported by `alder-updated`.
pub const OBJECT_PATH: &str = "/dev/alderlinux/Update1";
/// System D-Bus interface name.
pub const INTERFACE: &str = "dev.alderlinux.Update1";
/// D-Bus error name prefix.
pub const ERROR_PREFIX: &str = "dev.alderlinux.Update1.Error.";
/// Polkit action id required for mutating update operations (`CheckNow`, `Stage`, `Rollback`).
pub const POLKIT_ACTION_MANAGE: &str = "dev.alderlinux.update.manage";
/// Default persisted record path for the system daemon.
pub const DEFAULT_RECORD_PATH: &str = "/var/lib/alder-update/record.json";
