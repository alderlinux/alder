//! The panel's brightness, through PowerDevil on the session bus: one client for quick settings
//! and Settings.

use gio::prelude::*;
use glib::Variant;

const POWER: &str = "org.kde.Solid.PowerManagement";
const PATH: &str = "/org/kde/Solid/PowerManagement/Actions/BrightnessControl";
const IFACE: &str = "org.kde.Solid.PowerManagement.Actions.BrightnessControl";
const TIMEOUT_MS: i32 = 1500;

fn call(conn: &gio::DBusConnection, method: &str, args: Option<&Variant>) -> Option<Variant> {
    conn.call_sync(
        Some(POWER),
        PATH,
        IFACE,
        method,
        args,
        None,
        gio::DBusCallFlags::NONE,
        TIMEOUT_MS,
        gio::Cancellable::NONE,
    )
    .ok()
}

fn number(conn: &gio::DBusConnection, method: &str) -> Option<i32> {
    call(conn, method, None)?.child_value(0).get()
}

/// The brightness in percent; `None` when the power service is not there or the screen has
/// nothing to set (a desktop monitor).
pub fn read(conn: &gio::DBusConnection) -> Option<u8> {
    alder_shell_model::quick::brightness_percent(
        number(conn, "brightness")?,
        number(conn, "brightnessMax")?,
    )
}

pub fn set(conn: &gio::DBusConnection, percent: u8) {
    let Some(max) = number(conn, "brightnessMax") else {
        return;
    };
    if let Some(value) = alder_shell_model::quick::brightness_value(percent, max) {
        call(conn, "setBrightness", Some(&(value,).to_variant()));
    }
}
