//! Edge adapter for Settings → Displays (`#1450`): reads and updates `~/.config/kwinrc`
//! `[NightColor]` and stays in sync with KWin's `org.kde.KWin.NightLight` D-Bus interface
//! (the exact same interface Quick Settings watches and toggles).

use std::path::PathBuf;

use alder_settings_model::displays::{
    NightLightConfig, NightLightHeard, NightLightLive, parse_kwinrc_night_light,
    update_kwinrc_night_light,
};
use libadwaita::gio;
use libadwaita::glib::Variant;
use libadwaita::prelude::*;

const TIMEOUT_MS: i32 = 1500;
const KWIN: &str = "org.kde.KWin";
const KWIN_PATH: &str = "/KWin";
const NIGHT_PATH: &str = "/org/kde/KWin/NightLight";
const NIGHT: &str = "org.kde.KWin.NightLight";
const PROPS: &str = "org.freedesktop.DBus.Properties";

/// Session D-Bus connection to KWin's Night light interface.
pub struct NightLightLink {
    conn: gio::DBusConnection,
}

impl NightLightLink {
    /// Connects to the user's session bus. Returns `None` when no session bus is available.
    pub fn connect() -> Option<Self> {
        let conn = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).ok()?;
        Some(Self { conn })
    }

    fn prop(&self, name: &str) -> Option<Variant> {
        let reply = self
            .conn
            .call_sync(
                Some(KWIN),
                NIGHT_PATH,
                PROPS,
                "Get",
                Some(&(NIGHT, name).to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                TIMEOUT_MS,
                gio::Cancellable::NONE,
            )
            .ok()?;
        reply.child_value(0).as_variant()
    }

    fn flag(&self, name: &str) -> Option<bool> {
        self.prop(name).and_then(|v| v.get::<bool>())
    }

    /// Reads live properties from `org.kde.KWin.NightLight`, or `None` if KWin is not running.
    fn read_live(&self) -> Option<NightLightLive> {
        let available = self.flag("available")?;
        let enabled = self.flag("enabled").unwrap_or(false);
        let running = self.flag("running").unwrap_or(false);
        let inhibited = self.flag("inhibited").unwrap_or(false);
        let current_temperature = self.prop("currentTemperature").and_then(|v| v.get::<u32>());
        Some(NightLightLive {
            available,
            enabled,
            running,
            inhibited,
            current_temperature,
        })
    }

    /// Reads both `~/.config/kwinrc` (`[NightColor]`) and live KWin Night light state.
    pub fn read(&self) -> NightLightHeard {
        let config = read_kwinrc_config();
        let live = self.read_live();
        NightLightHeard { config, live }
    }

    /// Writes `[NightColor]` to `~/.config/kwinrc` and asks KWin to `reconfigure` so KWin and
    /// Quick Settings immediately reflect the new configuration.
    pub fn apply(&self, cfg: &NightLightConfig) -> Result<(), String> {
        write_kwinrc_config(cfg)?;
        if let Err(error) = self.conn.call_sync(
            Some(KWIN),
            KWIN_PATH,
            KWIN,
            "reconfigure",
            None,
            None,
            gio::DBusCallFlags::NONE,
            TIMEOUT_MS,
            gio::Cancellable::NONE,
        ) {
            tracing::debug!(%error, "KWin reconfigure not answered (KWin may not be running)");
        }
        Ok(())
    }

    /// Subscribes to KWin's Night light `PropertiesChanged` signal so changes from Quick Settings
    /// or KWin update the open Displays page immediately.
    pub fn watch(&self, changed: impl Fn() + 'static) {
        let subscription = self.conn.subscribe_to_signal(
            Some(KWIN),
            Some(PROPS),
            Some("PropertiesChanged"),
            Some(NIGHT_PATH),
            None,
            gio::DBusSignalFlags::NONE,
            move |_| changed(),
        );
        // Held for the life of the window.
        std::mem::forget(subscription);
    }
}

fn kwinrc_path() -> Option<PathBuf> {
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME")
        && !xdg.is_empty()
    {
        return Some(PathBuf::from(xdg).join("kwinrc"));
    }
    Some(PathBuf::from(std::env::var_os("HOME")?).join(".config/kwinrc"))
}

/// Reads `[NightColor]` from `kwinrc` without requiring D-Bus.
pub fn read_kwinrc_config() -> NightLightConfig {
    let Some(path) = kwinrc_path() else {
        return NightLightConfig::default();
    };
    match std::fs::read_to_string(&path) {
        Ok(text) => parse_kwinrc_night_light(&text),
        Err(_) => NightLightConfig::default(),
    }
}

/// Surgically writes `[NightColor]` into `~/.config/kwinrc`.
pub fn write_kwinrc_config(cfg: &NightLightConfig) -> Result<(), String> {
    let path = kwinrc_path().ok_or_else(|| "Cannot locate ~/.config/kwinrc.".to_owned())?;
    let existing = std::fs::read_to_string(&path).unwrap_or_default();
    let updated = update_kwinrc_night_light(&existing, cfg);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("Could not create config folder: {error}"))?;
    }
    std::fs::write(&path, updated)
        .map_err(|error| format!("Could not write {}: {error}", path.display()))
}
