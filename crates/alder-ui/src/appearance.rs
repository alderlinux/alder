//! Following the appearance service (`dev.alderlinux.Appearance1`): the shell reads the choice
//! once and repaints when it changes. The service decides; this only listens.

use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use gtk4 as gtk;

const NAME: &str = "dev.alderlinux.Appearance1";
const PATH: &str = "/dev/alderlinux/Appearance1";
const IFACE: &str = "dev.alderlinux.Appearance1";

/// The user's choice as the service names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Appearance {
    pub style: String,
    pub accent: String,
}

impl Appearance {
    pub fn dark(&self) -> bool {
        self.style == "dark"
    }
}

/// The service's current choice, or `None` when it is not running (the shell then paints light
/// with the tokens' defaults, which is also what the service starts with).
pub fn current() -> Option<Appearance> {
    let conn = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).ok()?;
    let reply = conn
        .call_sync(
            Some(NAME),
            PATH,
            "org.freedesktop.DBus.Properties",
            "GetAll",
            Some(&(IFACE,).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            500,
            gio::Cancellable::NONE,
        )
        .ok()?;
    let (props,): (std::collections::HashMap<String, glib::Variant>,) = reply.get()?;
    let get = |k: &str| props.get(k)?.get::<String>();
    Some(Appearance {
        style: get("Style")?,
        accent: get("Accent")?,
    })
}

/// Ask the service for a style (`"light"` or `"dark"`). The service writes `appearance.toml`, so
/// the change is the same as editing the file; the answer arrives through [`watch`]. A failure is
/// logged: a switch that does nothing must say why.
pub fn set_style(style: &str) {
    let conn = match gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!("appearance: no session bus: {e}");
            return;
        }
    };
    let style = style.to_owned();
    conn.call(
        Some(NAME),
        PATH,
        IFACE,
        "SetStyle",
        Some(&(style.as_str(),).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        2000,
        gio::Cancellable::NONE,
        move |reply| {
            if let Err(e) = reply {
                tracing::warn!("appearance: setting {style} failed: {e}");
            }
        },
    );
}

/// Call `on_change` on the main loop each time the choice changes. The subscription lasts for
/// the process.
pub fn watch(on_change: impl Fn(Appearance) + 'static) {
    let Ok(conn) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else {
        return;
    };
    let id = conn.subscribe_to_signal(
        Some(NAME),
        Some(IFACE),
        Some("Changed"),
        Some(PATH),
        None,
        gio::DBusSignalFlags::NONE,
        move |signal| {
            if let Some((style, accent)) = signal.parameters.get::<(String, String)>() {
                on_change(Appearance { style, accent });
            }
        },
    );
    // Held for the life of the process.
    std::mem::forget(id);
}
