//! The `org.freedesktop.Notifications` server, on GIO's D-Bus. Parses `Notify` into the model's
//! [`Incoming`] and answers the other methods. Decides nothing.

use std::collections::HashMap;

use alder_shell_model::AppId;
use alder_shell_model::notify::{CloseReason, Incoming, Millis, NotificationId, Urgency};
use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use gtk4 as gtk;

use crate::{Shared, emit_closed, now, refresh};

pub const NAME: &str = "org.freedesktop.Notifications";
pub const PATH: &str = "/org/freedesktop/Notifications";
pub const IFACE: &str = "org.freedesktop.Notifications";

const XML: &str = r#"
<node>
  <interface name="org.freedesktop.Notifications">
    <method name="GetCapabilities"><arg type="as" direction="out"/></method>
    <method name="Notify">
      <arg type="s" name="app_name" direction="in"/>
      <arg type="u" name="replaces_id" direction="in"/>
      <arg type="s" name="app_icon" direction="in"/>
      <arg type="s" name="summary" direction="in"/>
      <arg type="s" name="body" direction="in"/>
      <arg type="as" name="actions" direction="in"/>
      <arg type="a{sv}" name="hints" direction="in"/>
      <arg type="i" name="expire_timeout" direction="in"/>
      <arg type="u" direction="out"/>
    </method>
    <method name="CloseNotification"><arg type="u" name="id" direction="in"/></method>
    <method name="GetServerInformation">
      <arg type="s" direction="out"/><arg type="s" direction="out"/>
      <arg type="s" direction="out"/><arg type="s" direction="out"/>
    </method>
    <signal name="NotificationClosed"><arg type="u"/><arg type="u"/></signal>
    <signal name="ActionInvoked"><arg type="u"/><arg type="s"/></signal>
    <signal name="NotificationReplied"><arg type="u"/><arg type="s"/></signal>
  </interface>
</node>"#;

type NotifyArgs = (
    String,
    u32,
    String,
    String,
    String,
    Vec<String>,
    HashMap<String, glib::Variant>,
    i32,
);

/// Parse `Notify`'s arguments. Pure: tested without a bus.
pub fn parse_notify(args: NotifyArgs) -> Incoming {
    let (app_name, replaces, app_icon, summary, body, actions, hints, timeout) = args;
    let hint_str = |k: &str| hints.get(k).and_then(|v| v.str()).map(str::to_owned);
    let urgency = hints
        .get("urgency")
        .and_then(|v| v.get::<u8>())
        .map(Urgency::from_hint)
        .unwrap_or(Urgency::Normal);
    // `actions` is a flat list: key, label, key, label, ...
    let pairs = actions
        .as_chunks::<2>()
        .0
        .iter()
        .map(|[key, label]| (key.clone(), label.clone()));
    Incoming {
        app_name,
        desktop_entry: hint_str("desktop-entry").and_then(|s| AppId::parse(&s)),
        replaces: NotificationId::new(replaces),
        // The icon: the `app_icon` argument, else the `image-path` hint.
        icon: if app_icon.is_empty() {
            hint_str("image-path").unwrap_or_default()
        } else {
            app_icon
        },
        summary,
        body,
        actions: pairs.collect(),
        urgency,
        timeout: u32::try_from(timeout).ok().map(|ms| Millis(u64::from(ms))),
    }
}

/// Own the name and serve the interface.
pub fn own(shared: &Shared) {
    let shared = shared.clone();
    let node = match gio::DBusNodeInfo::for_xml(XML) {
        Ok(n) => n,
        Err(e) => {
            tracing::error!(error = %e, "the notification interface XML does not parse");
            return;
        }
    };
    let Some(iface) = node.lookup_interface(IFACE) else {
        tracing::error!("the notification interface is missing from its own XML");
        return;
    };
    let on_acquired = move |conn: gio::DBusConnection, _: &str| {
        let shared = shared.clone();
        shared.borrow_mut().conn = Some(conn.clone());
        let handler = shared.clone();
        let reg = conn
            .register_object(PATH, &iface)
            .method_call(move |_conn, _sender, _path, _iface, method, params, inv| {
                serve(&handler, method, params, inv);
            })
            .build();
        if let Err(e) = reg {
            tracing::error!(path = PATH, error = %e, "could not register the object");
        }
    };
    gio::bus_own_name(
        gio::BusType::Session,
        NAME,
        gio::BusNameOwnerFlags::REPLACE | gio::BusNameOwnerFlags::ALLOW_REPLACEMENT,
        on_acquired,
        |_, name| tracing::info!(name, "owns the bus name"),
        |_, name| {
            tracing::error!(name, "lost the bus name; exiting");
            std::process::exit(1);
        },
    );
}

fn serve(shared: &Shared, method: &str, params: glib::Variant, inv: gio::DBusMethodInvocation) {
    match method {
        "GetCapabilities" => {
            let caps = [
                "body",
                "body-markup",
                "actions",
                "icon-static",
                "inline-reply",
            ];
            inv.return_value(Some(&(caps.to_vec(),).to_variant()));
        }
        "GetServerInformation" => {
            inv.return_value(Some(
                &("alder-notifyd", "Alder", env!("CARGO_PKG_VERSION"), "1.2").to_variant(),
            ));
        }
        "Notify" => match params.get::<NotifyArgs>() {
            Some(args) => {
                let id = shared.borrow_mut().model.receive(parse_notify(args), now());
                shared
                    .borrow_mut()
                    .times
                    .insert(id.get(), crate::wall_secs());
                inv.return_value(Some(&(id.get(),).to_variant()));
                refresh(shared);
            }
            None => {
                inv.return_dbus_error("org.freedesktop.DBus.Error.InvalidArgs", "Notify arguments")
            }
        },
        "CloseNotification" => {
            if let Some((id,)) = params.get::<(u32,)>() {
                let closed = NotificationId::new(id).and_then(|id| {
                    shared
                        .borrow_mut()
                        .model
                        .close(id, CloseReason::ClosedByApp, now())
                });
                if let Some(c) = closed {
                    emit_closed(&shared.borrow(), &[c]);
                }
                refresh(shared);
            }
            inv.return_value(None);
        }
        other => inv.return_dbus_error("org.freedesktop.DBus.Error.UnknownMethod", other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hints_and_actions() {
        let mut hints = HashMap::new();
        hints.insert("urgency".to_owned(), 2u8.to_variant());
        hints.insert(
            "desktop-entry".to_owned(),
            "org.gnome.Nautilus".to_variant(),
        );
        let inc = parse_notify((
            "Files".into(),
            7,
            String::new(),
            "Done".into(),
            "<b>x</b>".into(),
            vec!["default".into(), "Open".into(), "dangling".into()],
            hints,
            -1,
        ));
        assert_eq!(inc.urgency, Urgency::Critical);
        assert_eq!(
            inc.desktop_entry.as_ref().map(AppId::as_str),
            Some("org.gnome.Nautilus")
        );
        assert_eq!(inc.replaces.map(NotificationId::get), Some(7));
        assert_eq!(inc.actions, [("default".to_owned(), "Open".to_owned())]);
        assert_eq!(inc.timeout, None);
    }
}
