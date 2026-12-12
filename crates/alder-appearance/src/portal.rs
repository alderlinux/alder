//! Alder's backend for the Settings portal (`org.freedesktop.impl.portal.Settings`).
//!
//! GNOME's apps, Ghostty, Chrome and every sandboxed app ask the portal whether the desk is light
//! or dark and what its accent is. KDE's backend answers from the Qt palette (and reports Breeze's
//! blue); this one answers from the appearance service's choice, so the answer is Alder's.
//! `org.freedesktop.appearance` comes from the choice; the few GNOME namespaces sandboxed GTK apps
//! read (fonts, cursor, icon theme) are passed through from GSettings, so this is the only
//! program that answers the Settings portal in the session.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use alder_appearance_core::{APPEARANCE_NAMESPACE, PortalValue, PortalValues, namespace_matches};
use gio::prelude::*;
use glib::Variant;
use glib::prelude::ToVariant;

pub const NAME: &str = "org.freedesktop.impl.portal.desktop.alder";
pub const PATH: &str = "/org/freedesktop/portal/desktop";
const IFACE: &str = "org.freedesktop.impl.portal.Settings";

/// GSettings schemas passed through under their own names.
const PASS_THROUGH: [&str; 3] = [
    "org.gnome.desktop.interface",
    "org.gnome.desktop.wm.preferences",
    "org.gnome.desktop.a11y.interface",
];

const XML: &str = r#"<node>
  <interface name="org.freedesktop.impl.portal.Settings">
    <property name="version" type="u" access="read"/>
    <method name="ReadAll">
      <arg type="as" name="namespaces" direction="in"/>
      <arg type="a{sa{sv}}" name="value" direction="out"/>
    </method>
    <method name="Read">
      <arg type="s" name="namespace" direction="in"/>
      <arg type="s" name="key" direction="in"/>
      <arg type="v" name="value" direction="out"/>
    </method>
    <method name="ReadOne">
      <arg type="s" name="namespace" direction="in"/>
      <arg type="s" name="key" direction="in"/>
      <arg type="v" name="value" direction="out"/>
    </method>
    <signal name="SettingChanged">
      <arg type="s" name="namespace"/>
      <arg type="s" name="key"/>
      <arg type="v" name="value"/>
    </signal>
  </interface>
</node>"#;

fn variant(v: PortalValue) -> Variant {
    match v {
        PortalValue::Number(n) => n.to_variant(),
        PortalValue::Rgb(r, g, b) => (r, g, b).to_variant(),
    }
}

fn schema_exists(name: &str) -> bool {
    gio::SettingsSchemaSource::default().is_some_and(|s| s.lookup(name, true).is_some())
}

/// Every key of a pass-through schema, as `a{sv}`'s entries.
fn schema_values(name: &str) -> HashMap<String, Variant> {
    if !schema_exists(name) {
        return HashMap::new();
    }
    let settings = gio::Settings::new(name);
    let Some(schema) = settings.settings_schema() else {
        return HashMap::new();
    };
    schema
        .list_keys()
        .iter()
        .map(|k| (k.to_string(), settings.value(k)))
        .collect()
}

fn read_all(
    values: &PortalValues,
    filters: &[String],
) -> HashMap<String, HashMap<String, Variant>> {
    let mut out = HashMap::new();
    if namespace_matches(filters, APPEARANCE_NAMESPACE) {
        out.insert(
            APPEARANCE_NAMESPACE.to_owned(),
            values
                .entries()
                .into_iter()
                .map(|(k, v)| (k.to_owned(), variant(v)))
                .collect(),
        );
    }
    for schema in PASS_THROUGH {
        if namespace_matches(filters, schema) {
            let entries = schema_values(schema);
            if !entries.is_empty() {
                out.insert(schema.to_owned(), entries);
            }
        }
    }
    out
}

fn read_one(values: &PortalValues, namespace: &str, key: &str) -> Option<Variant> {
    if namespace == APPEARANCE_NAMESPACE {
        return values.get(key).map(variant);
    }
    if PASS_THROUGH.contains(&namespace) && schema_exists(namespace) {
        let settings = gio::Settings::new(namespace);
        if settings.settings_schema().is_some_and(|s| s.has_key(key)) {
            return Some(settings.value(key));
        }
    }
    None
}

fn emit(conn: &gio::DBusConnection, namespace: &str, key: &str, value: &Variant) {
    // A `Variant` boxes itself as the `v` argument; wrapping it again would send `vv`.
    let body = (namespace, key, value.clone()).to_variant();
    if let Err(e) = conn.emit_signal(None, PATH, IFACE, "SettingChanged", Some(&body)) {
        eprintln!("alder-appearance: SettingChanged {namespace} {key}: {e}");
    }
}

/// Tell the portal's clients that the appearance values changed, for each one that did.
pub fn announce(conn: &gio::DBusConnection, before: &PortalValues, after: &PortalValues) {
    for ((key, old), (_, new)) in before.entries().into_iter().zip(after.entries()) {
        if old != new {
            emit(conn, APPEARANCE_NAMESPACE, key, &variant(new));
        }
    }
}

/// Register the Settings object on `conn` and claim the backend's name. `current` gives the
/// values now; it is called for every read, so a change is seen at once.
pub fn serve(conn: &gio::DBusConnection, current: impl Fn() -> PortalValues + 'static) {
    let node = match gio::DBusNodeInfo::for_xml(XML) {
        Ok(n) => n,
        Err(e) => return eprintln!("alder-appearance: portal interface: {e}"),
    };
    let Some(iface) = node.lookup_interface(IFACE) else {
        return eprintln!("alder-appearance: portal interface missing from its own XML");
    };
    let current = Rc::new(current);
    let reg = conn
        .register_object(PATH, &iface)
        .method_call(
            move |_c, _sender, _path, _i, method, params, inv| match method {
                "ReadAll" => {
                    let filters = params
                        .get::<(Vec<String>,)>()
                        .map(|(f,)| f)
                        .unwrap_or_default();
                    let all = read_all(&current(), &filters);
                    inv.return_value(Some(&(all,).to_variant()));
                }
                "Read" | "ReadOne" => {
                    let Some((ns, key)) = params.get::<(String, String)>() else {
                        return inv.return_dbus_error(
                            "org.freedesktop.DBus.Error.InvalidArgs",
                            "Read(ss)",
                        );
                    };
                    match read_one(&current(), &ns, &key) {
                        Some(v) => inv.return_value(Some(&(v,).to_variant())),
                        None => inv.return_dbus_error(
                            "org.freedesktop.portal.Error.NotFound",
                            &format!("{ns} {key} is not a setting"),
                        ),
                    }
                }
                other => inv.return_dbus_error("org.freedesktop.DBus.Error.UnknownMethod", other),
            },
        )
        .property(|_c, _sender, _path, _i, _name| 2u32.to_variant())
        .build();
    if let Err(e) = reg {
        return eprintln!("alder-appearance: register {PATH}: {e}");
    }
    // GSettings changes in the pass-through schemas reach the portal's clients too.
    let watchers: Rc<RefCell<Vec<gio::Settings>>> = Rc::default();
    for schema in PASS_THROUGH.into_iter().filter(|s| schema_exists(s)) {
        let settings = gio::Settings::new(schema);
        let conn = conn.clone();
        settings.connect_changed(None, move |s, key| emit(&conn, schema, key, &s.value(key)));
        watchers.borrow_mut().push(settings);
    }
    std::mem::forget(watchers);
    gio::bus_own_name_on_connection(
        conn,
        NAME,
        gio::BusNameOwnerFlags::NONE,
        |_, name| eprintln!("alder-appearance: owns {name}"),
        |_, name| {
            eprintln!("alder-appearance: could not own {name}; the Settings portal is not Alder's")
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values() -> PortalValues {
        PortalValues {
            color_scheme: 1,
            accent: (0.5, 0.25, 0.125),
            contrast: 0,
        }
    }

    #[test]
    fn read_all_for_the_appearance_namespace() {
        let all = read_all(&values(), &[APPEARANCE_NAMESPACE.to_owned()]);
        assert_eq!(all.len(), 1);
        let ns = &all[APPEARANCE_NAMESPACE];
        assert_eq!(ns["color-scheme"].get::<u32>(), Some(1));
        assert_eq!(
            ns["accent-color"].get::<(f64, f64, f64)>(),
            Some((0.5, 0.25, 0.125))
        );
        assert_eq!(ns["contrast"].get::<u32>(), Some(0));
        assert_eq!(all.to_variant().type_().as_str(), "a{sa{sv}}");
    }

    #[test]
    fn a_filter_for_another_namespace_gets_no_appearance() {
        assert!(
            !read_all(&values(), &["org.example.*".to_owned()]).contains_key(APPEARANCE_NAMESPACE)
        );
    }

    #[test]
    fn read_one_unknown_is_none() {
        assert!(read_one(&values(), APPEARANCE_NAMESPACE, "nope").is_none());
        assert!(read_one(&values(), "org.example", "x").is_none());
        assert_eq!(
            read_one(&values(), APPEARANCE_NAMESPACE, "color-scheme").and_then(|v| v.get::<u32>()),
            Some(1)
        );
    }
}
