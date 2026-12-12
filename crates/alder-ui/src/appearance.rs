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
