//! Progress and counts from the launcher-entry signal (#244): apps (Files copying, a browser
//! downloading) send `com.canonical.Unity.LauncherEntry.Update(s, a{sv})` on the session bus, and
//! the bar draws what it says on the app's icon. The signal is a broadcast: no name is owned and
//! nothing is called, so a bar with no senders shows nothing.

use alder_shell_model::progress::Value;
use gtk::gio;
use gtk4 as gtk;

use crate::{Shared, bar};

const INTERFACE: &str = "com.canonical.Unity.LauncherEntry";

fn value(v: &gtk::glib::Variant) -> Value {
    let v = v.as_variant().unwrap_or_else(|| v.clone());
    if let Some(b) = v.get::<bool>() {
        Value::Bool(b)
    } else if let Some(f) = v.get::<f64>() {
        Value::Float(f)
    } else if let Some(n) = v.get::<i64>() {
        Value::Int(n)
    } else if let Some(n) = v.get::<i32>() {
        Value::Int(i64::from(n))
    } else if let Some(n) = v.get::<u32>() {
        Value::Int(i64::from(n))
    } else {
        Value::Other
    }
}

/// Listen for the signal for the life of the process.
pub fn watch(shared: &Shared) {
    let conn = match gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!("launcher entries: no session bus: {e}");
            return;
        }
    };
    let s = shared.clone();
    let id = conn.subscribe_to_signal(
        None,
        Some(INTERFACE),
        Some("Update"),
        None,
        None,
        gio::DBusSignalFlags::NONE,
        move |signal| {
            let Some((uri, props)) = signal.parameters.get::<(
                String,
                std::collections::HashMap<String, gtk::glib::Variant>,
            )>() else {
                tracing::debug!("launcher entries: an Update of a shape not understood");
                return;
            };
            tracing::debug!("launcher entries: {uri}, {} properties", props.len());
            let props: Vec<(String, Value)> =
                props.iter().map(|(k, v)| (k.clone(), value(v))).collect();
            s.borrow_mut().progress.update(&uri, &props);
            bar::refresh(&s);
        },
    );
    // The subscription lasts as long as the process.
    std::mem::forget(id);
}
