//! The D-Bus interface `dev.alderlinux.Groves1` (see
//! `data/dev.alderlinux.Groves1.xml`): the list of groves, change signals and
//! four methods. It is served on the application's own session-bus
//! connection, so no extra bus name or permission is needed. It is served
//! with or without a window (`crate::app::keep_serving`).

use crate::app::Msg;
use groves_core::definition::Definition;
use groves_core::record::{rebuild, record_of, RecordError};
use groves_kernel::{GroveId, State};
use relm4::gtk::gio;
use relm4::gtk::glib;
use relm4::gtk::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

/// The interface description, the single source for the introspection data.
pub const XML: &str = include_str!("../../../data/dev.alderlinux.Groves1.xml");
/// The object path.
pub const PATH: &str = "/dev/alderlinux/Groves";
/// The interface name.
pub const INTERFACE: &str = "dev.alderlinux.Groves1";
/// The methods the dispatcher implements (a test compares them with the XML).
pub const METHODS: &[&str] = &[
    "List",
    "Start",
    "Stop",
    "OpenTerminal",
    "Definitions",
    "LeaveOut",
    "Rebuild",
    "Resources",
];
/// The signals the bridge emits.
const CHANGED: &str = "GroveChanged";
const REMOVED: &str = "GroveRemoved";
const RESOURCES_CHANGED: &str = "ResourcesChanged";
pub const SIGNALS: &[&str] = &[CHANGED, REMOVED, RESOURCES_CHANGED];

/// The state as a word of the interface.
#[must_use]
pub fn state_word(s: &State) -> &'static str {
    match s {
        State::Creating => "creating",
        State::Stopped => "stopped",
        State::Running => "running",
        State::Updating(_) => "updating",
        State::Error(..) => "error",
        State::ImageMissing => "image-missing",
        State::Deleting => "deleting",
    }
}

/// One grove as the interface shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: GroveId,
    pub name: String,
    pub image: String,
    pub state: &'static str,
    pub updates: i32,
    pub is_default: bool,
    /// `(cgroup, cpu_limit, memory_limit)` as `Resources` says them (#349).
    pub resources: (String, u32, u64),
}

/// What `Definitions`, `LeaveOut` and `Rebuild` answer from (Home backup, #570).
#[derive(Default)]
pub struct Records {
    /// Every grove's definition, adopted boxes included (they are not listed as records).
    pub defs: Vec<Definition>,
    /// Paths under Home a backup leaves out, `/` being Home.
    pub left_out: Vec<String>,
    /// Whether Groves has reached Podman: a rebuild is refused before that.
    pub ready: bool,
}

/// Owns the registration and the last published list.
#[derive(Default)]
pub struct Bridge {
    connection: Option<gio::DBusConnection>,
    shared: Rc<RefCell<Vec<Entry>>>,
    records: Rc<RefCell<Records>>,
}

impl Bridge {
    /// Publish what the backup methods answer from.
    pub fn set_records(&mut self, records: Records) {
        self.records.replace(records);
    }
}

impl Bridge {
    /// Register the object on the application's connection (once it has one).
    pub fn register(&mut self, sender: &relm4::Sender<Msg>) {
        let Some(conn) = relm4::main_application().dbus_connection() else {
            tracing::warn!("no session bus: the D-Bus interface is not served");
            return;
        };
        let Ok(node) = gio::DBusNodeInfo::for_xml(XML) else {
            tracing::warn!("the interface description does not parse");
            return;
        };
        let Some(info) = node.lookup_interface(INTERFACE) else {
            return;
        };
        let shared = self.shared.clone();
        let records = self.records.clone();
        let tx = sender.clone();
        let registered = conn
            .register_object(PATH, &info)
            .method_call(move |_, _, _, _, method, params, invocation| {
                call(&shared, &records, &tx, method, &params, invocation);
            })
            .property(|_, _, _, _, name| match name {
                "Version" => 3u32.to_variant(),
                _ => ().to_variant(),
            })
            .build();
        match registered {
            Ok(_) => self.connection = Some(conn),
            Err(e) => tracing::warn!("could not serve {INTERFACE}: {e}"),
        }
    }

    /// Publish the current list and emit a signal for each difference.
    pub fn publish(&mut self, now: Vec<Entry>) {
        let before = self.shared.replace(now.clone());
        let Some(conn) = &self.connection else {
            return;
        };
        for a in announcements(&before, &now) {
            let (name, args) = match &a {
                Announcement::Changed(n, state, updates) => {
                    (CHANGED, (n.as_str(), *state, *updates).to_variant())
                }
                Announcement::Removed(n) => (REMOVED, (n.as_str(),).to_variant()),
                Announcement::Resources(n, (cgroup, cpu, memory)) => (
                    RESOURCES_CHANGED,
                    (n.as_str(), cgroup.as_str(), *cpu, *memory).to_variant(),
                ),
            };
            debug_assert!(SIGNALS.contains(&name), "{name} is not in the description");
            if let Err(e) = conn.emit_signal(None, PATH, INTERFACE, name, Some(&args)) {
                tracing::warn!("could not emit {name}: {e}");
            }
        }
    }
}

/// A signal to emit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Announcement {
    /// `GroveChanged`: name, state, updates.
    Changed(String, &'static str, i32),
    /// `GroveRemoved`.
    Removed(String),
    /// `ResourcesChanged`: name and the new row (cgroup, processor limit, memory limit).
    Resources(String, (String, u32, u64)),
}

/// What changed between two publications, in the order the signals are sent: changed groves, then
/// changed resources, then removals. A grove whose row of `Resources` is not what it was (its
/// container started, stopped or was made again, or its limits changed) is announced with its new
/// row, and so is a grove that was not there (#349, claim GR5).
#[must_use]
pub fn announcements(before: &[Entry], now: &[Entry]) -> Vec<Announcement> {
    let mut out = Vec::new();
    for e in now {
        let same = before
            .iter()
            .find(|b| b.id == e.id)
            .is_some_and(|b| b.state == e.state && b.updates == e.updates && b.name == e.name);
        if !same {
            out.push(Announcement::Changed(e.name.clone(), e.state, e.updates));
        }
    }
    for e in now {
        let same = before
            .iter()
            .find(|b| b.id == e.id)
            .is_some_and(|b| b.resources == e.resources && b.name == e.name);
        if !same {
            out.push(Announcement::Resources(e.name.clone(), e.resources.clone()));
        }
    }
    for b in before {
        if !now.iter().any(|e| e.id == b.id) {
            out.push(Announcement::Removed(b.name.clone()));
        }
    }
    out
}

fn call(
    shared: &Rc<RefCell<Vec<Entry>>>,
    records: &Rc<RefCell<Records>>,
    tx: &relm4::Sender<Msg>,
    method: &str,
    params: &glib::Variant,
    invocation: gio::DBusMethodInvocation,
) {
    // A call is activity: it restarts the idle timer (a hold taken and let go).
    drop(relm4::main_application().hold());
    if !METHODS.contains(&method) {
        invocation.return_dbus_error(
            "org.freedesktop.DBus.Error.UnknownMethod",
            &format!("no method {method}"),
        );
        return;
    }
    if method == "Resources" {
        // The rows follow List; before Groves has reached Podman they are not known.
        if !records.borrow().ready {
            invocation.return_dbus_error(
                "dev.alderlinux.Groves1.Error.NotReady",
                "Groves has not reached Podman yet",
            );
            return;
        }
        let rows: Vec<(String, String, u32, u64)> = shared
            .borrow()
            .iter()
            .map(|e| {
                (
                    e.name.clone(),
                    e.resources.0.clone(),
                    e.resources.1,
                    e.resources.2,
                )
            })
            .collect();
        invocation.return_value(Some(&(rows,).to_variant()));
        return;
    }
    if matches!(method, "Definitions" | "LeaveOut" | "Rebuild") {
        backup_call(records, tx, method, params, invocation);
        return;
    }
    if method == "List" {
        let rows: Vec<(String, String, String, i32, bool)> = shared
            .borrow()
            .iter()
            .map(|e| {
                (
                    e.name.clone(),
                    e.image.clone(),
                    e.state.to_owned(),
                    e.updates,
                    e.is_default,
                )
            })
            .collect();
        invocation.return_value(Some(&(rows,).to_variant()));
        return;
    }
    let Some((name,)) = params.get::<(String,)>() else {
        invocation.return_dbus_error(
            "org.freedesktop.DBus.Error.InvalidArgs",
            "expected one string: the grove's name",
        );
        return;
    };
    let Some(entry) = shared.borrow().iter().find(|e| e.name == name).cloned() else {
        invocation.return_dbus_error(
            "dev.alderlinux.Groves1.Error.NotFound",
            &format!("there is no grove called {name}"),
        );
        return;
    };
    let msg = match method {
        "Start" => Msg::Start(entry.id),
        "Stop" => Msg::Stop(entry.id),
        "OpenTerminal" => Msg::OpenTerminal(entry.id),
        other => {
            invocation.return_dbus_error(
                "org.freedesktop.DBus.Error.UnknownMethod",
                &format!("no method {other}"),
            );
            return;
        }
    };
    tx.emit(msg);
    invocation.return_value(None);
}

/// Home backup's three methods (#570).
fn backup_call(
    records: &Rc<RefCell<Records>>,
    tx: &relm4::Sender<Msg>,
    method: &str,
    params: &glib::Variant,
    invocation: gio::DBusMethodInvocation,
) {
    let r = records.borrow();
    match method {
        "Definitions" if !r.ready => invocation.return_dbus_error(
            "dev.alderlinux.Groves1.Error.NotReady",
            "Groves has not reached Podman yet, so its list of groves is not known",
        ),
        "Definitions" => {
            let rows: Vec<(String, String, String)> = r
                .defs
                .iter()
                .filter_map(record_of)
                .map(|rec| (rec.name, rec.image, rec.settings.to_string()))
                .collect();
            invocation.return_value(Some(&(rows,).to_variant()));
        }
        "LeaveOut" => invocation.return_value(Some(&(r.left_out.clone(),).to_variant())),
        _ => {
            let Some((name, image, settings)) = params.get::<(String, String, String)>() else {
                invocation.return_dbus_error(
                    "org.freedesktop.DBus.Error.InvalidArgs",
                    "expected a name, an image and settings",
                );
                return;
            };
            if !r.ready {
                invocation.return_dbus_error(
                    "dev.alderlinux.Groves1.Error.NotReady",
                    "Groves has not reached Podman yet",
                );
                return;
            }
            let Ok(settings) = serde_json::from_str(&settings) else {
                invocation.return_dbus_error(
                    "org.freedesktop.DBus.Error.InvalidArgs",
                    "the settings are not JSON",
                );
                return;
            };
            let record = groves_core::record::Record {
                name: name.clone(),
                image,
                settings,
            };
            let Some(fresh) = crate::app::new_id() else {
                invocation.return_dbus_error(
                    "dev.alderlinux.Groves1.Error.Refused",
                    "could not make an identity for the grove",
                );
                return;
            };
            match rebuild(&record, &r.defs, fresh) {
                Ok(def) => {
                    tx.emit(Msg::Rebuild(def));
                    invocation.return_value(None);
                }
                Err(RecordError::Refused(groves_kernel::rebuild::Refusal::NameTaken)) => {
                    invocation.return_dbus_error(
                        "dev.alderlinux.Groves1.Error.NameTaken",
                        &format!("a grove called {name} exists"),
                    );
                }
                Err(e) => invocation
                    .return_dbus_error("dev.alderlinux.Groves1.Error.Refused", &e.to_string()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(tag: &str) -> Vec<String> {
        let open = format!("<{tag} name=\"");
        XML.split(&open)
            .skip(1)
            .filter_map(|rest| rest.split('"').next().map(str::to_owned))
            .collect()
    }

    /// The description in the repository and the dispatcher agree.
    fn entry(name: &str, state: &'static str, resources: (&str, u32, u64)) -> Entry {
        let n = u8::try_from(name.len()).unwrap_or(1);
        Entry {
            id: GroveId::parse(&format!("{n:02x}").repeat(16)).expect("id"),
            name: name.to_owned(),
            image: String::new(),
            state,
            updates: -1,
            is_default: false,
            resources: (resources.0.to_owned(), resources.1, resources.2),
        }
    }

    /// GR5: a row that is no longer what `Resources` returned is announced with its new values,
    /// and a row that is the same is not.
    #[test]
    fn gr5_a_changed_row_of_resources_is_announced_with_the_new_values() {
        let stopped = entry("rust", "stopped", ("", 0, 0));
        let running = entry("rust", "running", ("/a/libpod-x.scope", 0, 0));
        let limited = entry("rust", "running", ("/a/libpod-x.scope", 6000, 8 << 30));
        assert_eq!(
            announcements(
                std::slice::from_ref(&stopped),
                std::slice::from_ref(&stopped)
            ),
            vec![]
        );
        let started = announcements(&[stopped], std::slice::from_ref(&running));
        assert!(started.contains(&Announcement::Resources(
            "rust".into(),
            ("/a/libpod-x.scope".into(), 0, 0)
        )));
        // Only the limits changed: no GroveChanged, one ResourcesChanged.
        assert_eq!(
            announcements(&[running], &[limited]),
            vec![Announcement::Resources(
                "rust".into(),
                ("/a/libpod-x.scope".into(), 6000, 8 << 30)
            )]
        );
    }

    #[test]
    fn gr5_a_new_grove_is_announced_and_a_gone_one_only_by_removed() {
        let there = entry("rust", "running", ("/a", 0, 0));
        let new = announcements(&[], std::slice::from_ref(&there));
        assert!(new.contains(&Announcement::Resources("rust".into(), ("/a".into(), 0, 0))));
        assert_eq!(
            announcements(&[there], &[]),
            vec![Announcement::Removed("rust".into())]
        );
    }

    #[test]
    fn the_description_matches_the_implementation() {
        let node = gio::DBusNodeInfo::for_xml(XML).expect("the description parses");
        let iface = node
            .lookup_interface(INTERFACE)
            .expect("the interface is described");
        let (mut methods, mut signals) = (names("method"), names("signal"));
        methods.sort();
        signals.sort();
        let mut implemented: Vec<String> = METHODS.iter().map(|s| (*s).to_owned()).collect();
        let mut emitted: Vec<String> = SIGNALS.iter().map(|s| (*s).to_owned()).collect();
        implemented.sort();
        emitted.sort();
        assert_eq!(methods, implemented);
        assert_eq!(signals, emitted);
        for m in METHODS {
            assert!(iface.lookup_method(m).is_some(), "{m}");
        }
        for s in SIGNALS {
            assert!(iface.lookup_signal(s).is_some(), "{s}");
        }
        assert!(iface.lookup_property("Version").is_some());
    }

    #[test]
    fn every_state_has_a_word_in_the_description() {
        for s in [
            State::Creating,
            State::Stopped,
            State::Running,
            State::ImageMissing,
            State::Deleting,
        ] {
            assert!(XML.contains(state_word(&s)), "{s:?}");
        }
    }
}
