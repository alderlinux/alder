//! `org.kde.StatusNotifierWatcher`: the registry apps announce their tray icons to.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use alder_shell_model::tray::{ItemKey, Tray};
use glib::{Variant, variant::ToVariant};

pub const NAME: &str = "org.kde.StatusNotifierWatcher";
pub const PATH: &str = "/StatusNotifierWatcher";

const XML: &str = r#"
<node>
  <interface name="org.kde.StatusNotifierWatcher">
    <method name="RegisterStatusNotifierItem"><arg type="s" name="service" direction="in"/></method>
    <method name="RegisterStatusNotifierHost"><arg type="s" name="service" direction="in"/></method>
    <property name="RegisteredStatusNotifierItems" type="as" access="read"/>
    <property name="IsStatusNotifierHostRegistered" type="b" access="read"/>
    <property name="ProtocolVersion" type="i" access="read"/>
    <signal name="StatusNotifierItemRegistered"><arg type="s"/></signal>
    <signal name="StatusNotifierItemUnregistered"><arg type="s"/></signal>
    <signal name="StatusNotifierHostRegistered"/>
    <signal name="StatusNotifierHostUnregistered"/>
  </interface>
</node>"#;

struct State {
    tray: Tray,
    hosts: Vec<String>,
    /// One name watch for each bus name that registered an item.
    watches: HashMap<String, gio::WatcherId>,
}

type Shared = Rc<RefCell<State>>;

fn emit(conn: &gio::DBusConnection, signal: &str, arg: Option<&str>) {
    let params = arg.map(|a| (a,).to_variant());
    if let Err(e) = conn.emit_signal(None, PATH, NAME, signal, params.as_ref()) {
        eprintln!("alder-tray: {signal}: {e}");
    }
}

/// Serve the watcher on `conn`. Returns false when the interface could not be registered. The name
/// is owned by the caller (so it can decide what to do when it is taken); this serves the object.
pub fn serve(conn: &gio::DBusConnection) -> bool {
    let Ok(node) = gio::DBusNodeInfo::for_xml(XML) else {
        eprintln!("alder-tray: watcher interface XML does not parse");
        return false;
    };
    let Some(iface) = node.lookup_interface(NAME) else {
        return false;
    };
    let state: Shared = Rc::new(RefCell::new(State {
        tray: Tray::new(),
        hosts: Vec::new(),
        watches: HashMap::new(),
    }));
    let (calls, props) = (state.clone(), state);
    let reg = conn
        .register_object(PATH, &iface)
        .method_call(move |conn, sender, _path, _iface, method, params, inv| {
            let arg = params.child_value(0);
            let arg = arg.str().unwrap_or_default().to_owned();
            match method {
                "RegisterStatusNotifierItem" => {
                    register_item(&calls, &conn, sender.unwrap_or_default(), &arg);
                    inv.return_value(None);
                }
                "RegisterStatusNotifierHost" => {
                    let first = {
                        let mut st = calls.borrow_mut();
                        st.hosts.push(arg);
                        st.hosts.len() == 1
                    };
                    if first {
                        emit(&conn, "StatusNotifierHostRegistered", None);
                    }
                    inv.return_value(None);
                }
                other => inv.return_dbus_error("org.freedesktop.DBus.Error.UnknownMethod", other),
            }
        })
        .property(move |_conn, _sender, _path, _iface, prop| -> Variant {
            let st = props.borrow();
            match prop {
                "RegisteredStatusNotifierItems" => st
                    .tray
                    .all()
                    .iter()
                    .map(|k| k.listed())
                    .collect::<Vec<String>>()
                    .to_variant(),
                "IsStatusNotifierHostRegistered" => (!st.hosts.is_empty()).to_variant(),
                _ => 0i32.to_variant(),
            }
        })
        .build();
    match reg {
        Ok(_) => true,
        Err(e) => {
            eprintln!("alder-tray: register {PATH}: {e}");
            false
        }
    }
}

fn register_item(state: &Shared, conn: &gio::DBusConnection, sender: &str, arg: &str) {
    let key = ItemKey::from_registration(sender, arg);
    let listed = key.listed();
    let (new, watch) = {
        let mut st = state.borrow_mut();
        let new = st.tray.register(key.clone());
        (new, new && !st.watches.contains_key(&key.bus_name))
    };
    if !new {
        return;
    }
    if watch {
        let (s, name) = (state.clone(), key.bus_name.clone());
        let id = gio::bus_watch_name_on_connection(
            conn,
            &key.bus_name,
            gio::BusNameWatcherFlags::NONE,
            |_, _, _| {},
            move |conn, vanished| {
                let gone = {
                    let mut st = s.borrow_mut();
                    st.watches.remove(&name);
                    st.tray.owner_vanished(vanished)
                };
                for k in gone {
                    emit(&conn, "StatusNotifierItemUnregistered", Some(&k.listed()));
                }
            },
        );
        state.borrow_mut().watches.insert(key.bus_name.clone(), id);
    }
    emit(conn, "StatusNotifierItemRegistered", Some(&listed));
}
