//! Alder's backend for the Settings portal (`org.freedesktop.impl.portal.Settings`).
//!
//! GNOME's apps, Ghostty, Chrome and every sandboxed app ask the portal whether the desk is light
//! or dark and what its accent is. KDE's backend answers from the Qt palette (and reports Breeze's
//! blue); this one answers from the appearance service's choice, so the answer is Alder's.
//! `org.freedesktop.appearance` comes from the choice; the few GNOME namespaces sandboxed GTK apps
//! read (fonts, cursor, icon theme) are passed through from GSettings, so this is the only
//! program that answers the Settings portal in the session.
//!
//! Sandboxed KDE apps read `kdeglobals` through the portal too, one `org.kde.kdeglobals.<Group>`
//! namespace per group, because the bus proxy drops KConfig's own change broadcast; so the file
//! is served here and a change to it is announced key by key.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use alder_appearance_core::kdeglobals::{self, Groups};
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
    kde: &Groups,
    filters: &[String],
) -> HashMap<String, HashMap<String, Variant>> {
    let mut out = HashMap::new();
    for (group, keys) in kde {
        let ns = kdeglobals::namespace(group);
        if !keys.is_empty() && namespace_matches(filters, &ns) {
            out.insert(
                ns,
                keys.iter()
                    .map(|(k, v)| (k.clone(), v.to_variant()))
                    .collect(),
            );
        }
    }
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

fn read_one(values: &PortalValues, kde: &Groups, namespace: &str, key: &str) -> Option<Variant> {
    if let Some(group) = kdeglobals::group_of(namespace) {
        return kde.get(group)?.get(key).map(|v| v.to_variant());
    }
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
        tracing::warn!("SettingChanged {namespace} {key}: {e}");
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
///
/// `kdeglobals` is the path of KDE's shared file, served under `org.kde.kdeglobals.*`.
pub fn serve(
    conn: &gio::DBusConnection,
    kdeglobals: Option<std::path::PathBuf>,
    current: impl Fn() -> PortalValues + 'static,
) {
    let node = match gio::DBusNodeInfo::for_xml(XML) {
        Ok(n) => n,
        Err(e) => return tracing::error!("portal interface: {e}"),
    };
    let Some(iface) = node.lookup_interface(IFACE) else {
        return tracing::error!("portal interface missing from its own XML");
    };
    let current = Rc::new(current);
    let kde_path = kdeglobals.clone();
    let read_kde = move || read_groups(kde_path.as_deref());
    let reg = conn
        .register_object(PATH, &iface)
        .method_call(
            move |_c, _sender, _path, _i, method, params, inv| match method {
                "ReadAll" => {
                    let filters = params
                        .get::<(Vec<String>,)>()
                        .map(|(f,)| f)
                        .unwrap_or_default();
                    let all = read_all(&current(), &read_kde(), &filters);
                    inv.return_value(Some(&(all,).to_variant()));
                }
                "Read" | "ReadOne" => {
                    let Some((ns, key)) = params.get::<(String, String)>() else {
                        return inv.return_dbus_error(
                            "org.freedesktop.DBus.Error.InvalidArgs",
                            "Read(ss)",
                        );
                    };
                    match read_one(&current(), &read_kde(), &ns, &key) {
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
        return tracing::error!("register {PATH}: {e}");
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
    watch_kdeglobals(conn, kdeglobals);
    gio::bus_own_name_on_connection(
        conn,
        NAME,
        gio::BusNameOwnerFlags::NONE,
        |_, name| tracing::info!("owns {name}"),
        |_, name| tracing::warn!("could not own {name}; the Settings portal is not Alder's"),
    );
}

/// How long `kdeglobals` must be quiet before its changes are announced.
const SETTLE: std::time::Duration = std::time::Duration::from_millis(300);

/// The groups of `kdeglobals` now; empty when there is no file.
fn read_groups(path: Option<&std::path::Path>) -> Groups {
    path.and_then(|p| std::fs::read_to_string(p).ok())
        .map(|text| kdeglobals::parse(&text))
        .unwrap_or_default()
}

/// Announce each changed entry of `kdeglobals` as the portal's `SettingChanged`, whoever wrote the
/// file (this service, `plasma-apply-colorscheme`, a KDE app). The file is replaced by rename, so
/// the directory is watched.
fn watch_kdeglobals(conn: &gio::DBusConnection, path: Option<std::path::PathBuf>) {
    let Some(path) = path else { return };
    // A link is followed: a writer replaces the file it points to, in that file's directory.
    let path = std::fs::canonicalize(&path).unwrap_or(path);
    let Some(dir) = path.parent() else { return };
    let monitor = match gio::File::for_path(dir)
        .monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE)
    {
        Ok(m) => m,
        Err(e) => return tracing::warn!("watch {}: {e}", dir.display()),
    };
    let snapshot = Rc::new(RefCell::new(read_groups(Some(&path))));
    let pending = Rc::new(std::cell::Cell::new(false));
    let conn = conn.clone();
    let name = path.file_name().map(std::ffi::OsStr::to_owned);
    monitor.connect_changed(move |_, file, other, _| {
        let hit = |f: &gio::File| f.basename().map(|b| b.into_os_string()) == name;
        if !(hit(file) || other.is_some_and(hit)) || pending.replace(true) {
            return;
        }
        // One write comes as several events (the service's keys, then the colour scheme): read
        // once the file has settled and announce the whole difference together.
        let (snapshot, pending, conn, path) = (
            snapshot.clone(),
            pending.clone(),
            conn.clone(),
            path.clone(),
        );
        glib::timeout_add_local_once(SETTLE, move || {
            pending.set(false);
            let now = read_groups(Some(&path));
            let changes = kdeglobals::changes(&snapshot.borrow(), &now);
            *snapshot.borrow_mut() = now;
            for (group, key, value) in changes {
                emit(
                    &conn,
                    &kdeglobals::namespace(&group),
                    &key,
                    &value.to_variant(),
                );
            }
        });
    });
    std::mem::forget(monitor);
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
        let all = read_all(
            &values(),
            &Groups::new(),
            &[APPEARANCE_NAMESPACE.to_owned()],
        );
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
            !read_all(&values(), &Groups::new(), &["org.example.*".to_owned()])
                .contains_key(APPEARANCE_NAMESPACE)
        );
    }

    #[test]
    fn read_one_unknown_is_none() {
        assert!(read_one(&values(), &Groups::new(), APPEARANCE_NAMESPACE, "nope").is_none());
        assert!(read_one(&values(), &Groups::new(), "org.example", "x").is_none());
        assert_eq!(
            read_one(
                &values(),
                &Groups::new(),
                APPEARANCE_NAMESPACE,
                "color-scheme"
            )
            .and_then(|v| v.get::<u32>()),
            Some(1)
        );
    }

    fn kde() -> Groups {
        kdeglobals::parse("[Colors:Window]\nBackgroundNormal=49,46,43\n[General]\nfont=Inter,10\n")
    }

    #[test]
    fn kdeglobals_is_served_one_namespace_per_group() {
        let all = read_all(&values(), &kde(), &["org.kde.kdeglobals.*".to_owned()]);
        assert_eq!(all.len(), 2);
        assert_eq!(
            all["org.kde.kdeglobals.Colors:Window"]["BackgroundNormal"].get::<String>(),
            Some("49,46,43".to_owned())
        );
        assert!(!all.contains_key(APPEARANCE_NAMESPACE));
    }

    #[test]
    fn read_one_serves_a_kdeglobals_entry_and_not_a_missing_one() {
        let v = read_one(&values(), &kde(), "org.kde.kdeglobals.General", "font");
        assert_eq!(
            v.and_then(|v| v.get::<String>()),
            Some("Inter,10".to_owned())
        );
        assert!(read_one(&values(), &kde(), "org.kde.kdeglobals.General", "nope").is_none());
        assert!(read_one(&values(), &kde(), "org.kde.kdeglobals.Nope", "font").is_none());
    }
}
