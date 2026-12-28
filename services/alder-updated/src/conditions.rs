//! Background download rules (`alder-download-rules`): offline, metered, and low-battery checks
//! queried over the system D-Bus from NetworkManager and UPower.
//!
//! Matches `image/rootfs/usr/libexec/alder-download-rules`:
//! - NetworkManager `State < 50` => offline.
//! - NetworkManager `Metered` in `{1, 3}` (yes, guessed yes) => metered.
//! - UPower `OnBattery == true` and `DisplayDevice.Percentage < 40` => low battery.
//! - A service that does not answer (no NetworkManager, no UPower) is not a reason to skip.

use alder_update_kernel::{Conditions, MIN_BATTERY_PERCENT, welcome};
use gio::{Cancellable, DBusCallFlags, DBusConnection};
use glib::prelude::ToVariant;

const DBUS_PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const NM_BUS: &str = "org.freedesktop.NetworkManager";
const NM_PATH: &str = "/org/freedesktop/NetworkManager";
const UPOWER_BUS: &str = "org.freedesktop.UPower";
const UPOWER_PATH: &str = "/org/freedesktop/UPower";
const UPOWER_DISPLAY_PATH: &str = "/org/freedesktop/UPower/devices/DisplayDevice";
const UPOWER_DEVICE_IFACE: &str = "org.freedesktop.UPower.Device";

/// NMState >= 50 means connected (local, site, or global).
const NM_STATE_CONNECTED_LOCAL: u32 = 50;
/// NMMetered::Yes.
const NM_METERED_YES: u32 = 1;
/// NMMetered::GuessYes.
const NM_METERED_GUESS_YES: u32 = 3;

const TIMEOUT_MS: i32 = 3_000;

/// Source of current system download [`Conditions`].
pub trait ConditionsSource {
    /// Reads current connectivity, metering, and battery state.
    fn read(&mut self) -> Conditions;
}

/// Fixed conditions for deterministic tests.
#[derive(Clone, Copy, Debug)]
pub struct FixedConditions(pub Conditions);

impl ConditionsSource for FixedConditions {
    fn read(&mut self) -> Conditions {
        self.0
    }
}

/// Converts raw NetworkManager and UPower property readings into [`Conditions`].
#[must_use]
pub fn conditions_from_readings(
    nm_state: Option<u32>,
    nm_metered: Option<u32>,
    on_battery: Option<bool>,
    battery_percentage: Option<f64>,
) -> Conditions {
    let offline = nm_state.is_some_and(|state| state < NM_STATE_CONNECTED_LOCAL);
    let metered = matches!(nm_metered, Some(NM_METERED_YES | NM_METERED_GUESS_YES));
    let battery = if on_battery == Some(true) {
        battery_percentage.and_then(|pct| {
            if !pct.is_finite() || pct < 0.0 {
                None
            } else {
                let floored = pct.floor().min(100.0);
                // Safe: floored is finite in [0.0, 100.0].
                let as_u8 = format!("{floored:.0}").parse::<u8>().ok()?;
                Some(as_u8)
            }
        })
    } else {
        None
    };
    Conditions {
        offline,
        metered,
        battery,
    }
}

/// Human-readable reason why a background download is skipped under `conditions`, if any.
#[must_use]
pub fn skip_reason(conditions: Conditions) -> Option<&'static str> {
    if welcome(conditions) {
        return None;
    }
    if conditions.offline {
        Some("there is no network connection")
    } else if conditions.metered {
        Some("the connection is metered")
    } else if conditions
        .battery
        .is_some_and(|level| level < MIN_BATTERY_PERCENT)
    {
        Some("battery charge is below 40%")
    } else {
        Some("download conditions are not met")
    }
}

/// Queries NetworkManager and UPower over the system D-Bus.
pub struct DbusConditions {
    connection: DBusConnection,
}

impl DbusConditions {
    /// Creates a new conditions reader on the given system bus connection.
    #[must_use]
    pub const fn new(connection: DBusConnection) -> Self {
        Self { connection }
    }

    fn get_property(
        &self,
        bus: &str,
        path: &str,
        iface: &str,
        prop: &str,
    ) -> Option<glib::Variant> {
        let reply = self
            .connection
            .call_sync(
                Some(bus),
                path,
                DBUS_PROPERTIES,
                "Get",
                Some(&(iface, prop).to_variant()),
                None,
                DBusCallFlags::NONE,
                TIMEOUT_MS,
                Cancellable::NONE,
            )
            .ok()?;
        reply.child_value(0).as_variant()
    }
}

impl ConditionsSource for DbusConditions {
    fn read(&mut self) -> Conditions {
        let nm_state = self
            .get_property(NM_BUS, NM_PATH, NM_BUS, "State")
            .and_then(|v| v.get::<u32>());
        let nm_metered = self
            .get_property(NM_BUS, NM_PATH, NM_BUS, "Metered")
            .and_then(|v| v.get::<u32>());
        let on_battery = self
            .get_property(UPOWER_BUS, UPOWER_PATH, UPOWER_BUS, "OnBattery")
            .and_then(|v| v.get::<bool>());
        let battery_percentage = if on_battery == Some(true) {
            self.get_property(
                UPOWER_BUS,
                UPOWER_DISPLAY_PATH,
                UPOWER_DEVICE_IFACE,
                "Percentage",
            )
            .and_then(|v| v.get::<f64>())
        } else {
            None
        };
        conditions_from_readings(nm_state, nm_metered, on_battery, battery_percentage)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn download_rules_match_alder_download_rules() {
        // Connected, unmetered, on AC.
        let good = conditions_from_readings(Some(70), Some(4), Some(false), Some(10.0));
        assert!(welcome(good));
        assert_eq!(skip_reason(good), None);

        // On battery at exactly 40%: allowed.
        let at_40 = conditions_from_readings(Some(70), Some(2), Some(true), Some(40.0));
        assert!(welcome(at_40));
        assert_eq!(at_40.battery, Some(40));

        // On battery at 39.9%: floored to 39%, skipped.
        let at_39 = conditions_from_readings(Some(70), Some(2), Some(true), Some(39.9));
        assert!(!welcome(at_39));
        assert_eq!(skip_reason(at_39), Some("battery charge is below 40%"));

        // Offline (NMState < 50).
        let offline = conditions_from_readings(Some(20), Some(4), Some(false), None);
        assert!(!welcome(offline));
        assert_eq!(skip_reason(offline), Some("there is no network connection"));

        // Metered (yes = 1, guess_yes = 3).
        for m in [1, 3] {
            let metered = conditions_from_readings(Some(70), Some(m), Some(false), None);
            assert!(!welcome(metered));
            assert_eq!(skip_reason(metered), Some("the connection is metered"));
        }

        // Unreachable services: not a reason to skip.
        let absent = conditions_from_readings(None, None, None, None);
        assert!(welcome(absent));
    }
}
