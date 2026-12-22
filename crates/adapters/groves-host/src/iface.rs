//! `dev.alderlinux.Groves1` as the service answers it: the description, the typed calls its
//! methods become, and the answers. Pure data and functions over the rows; no connection.
//! [`answer`] is the one place a method is read, checked and turned into either an answer from
//! the rows or an act for the owner of the groves, so the window's bridge and the service host
//! cannot differ.

use glib::prelude::*;
use groves_core::definition::Definition;
use groves_core::record::{rebuild, record_of, RecordError};
use groves_kernel::GroveId;
use groves_service::snapshot::Entry;

/// The interface description, the single source for the introspection data.
pub const XML: &str = include_str!("../../../../apps/groves/data/dev.alderlinux.Groves1.xml");
/// The well-known name.
pub const NAME: &str = "dev.alderlinux.Groves";
/// The object path.
pub const PATH: &str = "/dev/alderlinux/Groves";
/// The interface name.
pub const INTERFACE: &str = "dev.alderlinux.Groves1";
/// The interface version the service host answers (`Version`): it serves the jobs contract.
pub const VERSION: u32 = 4;
/// The version the window serves while it is the live writer: no jobs contract until the cutover
/// (#960), so a client reading `Version` finds the new methods absent and says unavailable.
pub const WINDOW_VERSION: u32 = 3;
/// The methods [`parse`] reads (a test compares them with the XML).
pub const METHODS: &[&str] = &[
    "List",
    "Start",
    "Stop",
    "OpenTerminal",
    "Definitions",
    "LeaveOut",
    "Rebuild",
    "Resources",
    "Snapshot",
    "StartJob",
    "StopJob",
    "CreateCurated",
    "Cancel",
    "SetDefault",
];
/// The signal for a grove that appeared or changed.
pub const CHANGED: &str = "GroveChanged";
/// The signal for a grove that is gone.
pub const REMOVED: &str = "GroveRemoved";
/// The signal for a grove whose cgroup or limits changed.
pub const RESOURCES_CHANGED: &str = "ResourcesChanged";
/// The signals the bridge emits.
/// The signal for a new revision of the snapshot (version 4).
pub const REVISION_CHANGED: &str = "Changed";
pub const SIGNALS: &[&str] = &[CHANGED, REMOVED, RESOURCES_CHANGED, REVISION_CHANGED];

/// What `Definitions`, `LeaveOut` and `Rebuild` answer from (Home backup, #570).
#[derive(Default, Clone)]
pub struct Records {
    /// Every grove's definition, adopted boxes included (they are not listed as records).
    pub defs: Vec<Definition>,
    /// Paths under Home a backup leaves out, `/` being Home.
    pub left_out: Vec<String>,
    /// Whether Groves has reached Podman: a rebuild is refused before that.
    pub ready: bool,
}

/// Everything a call is answered from.
#[derive(Default, Clone)]
pub struct Directory {
    /// The rows `List` and `Resources` return.
    pub entries: Vec<Entry>,
    /// What the backup methods answer from.
    pub records: Records,
}

/// One method call, its arguments read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Call {
    /// `List`.
    List,
    /// `Resources`.
    Resources,
    /// `Definitions`.
    Definitions,
    /// `LeaveOut`.
    LeaveOut,
    /// `Start(name)`.
    Start(String),
    /// `Stop(name)`.
    Stop(String),
    /// `OpenTerminal(name)`.
    OpenTerminal(String),
    /// `Rebuild(name, image, settings)`.
    Rebuild(String, String, String),
    /// `Snapshot` (version 4).
    Snapshot,
    /// `StartJob(name, expect)`.
    StartJob(String, String),
    /// `StopJob(name, expect)`.
    StopJob(String, String),
    /// `CreateCurated(name, key)`.
    CreateCurated(String, String),
    /// `Cancel(epoch, serial)`.
    Cancel(u64, u64),
    /// `SetDefault(name, expect)`; an empty name clears.
    SetDefault(String, String),
}

/// An error the interface names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    /// The D-Bus error name.
    pub name: &'static str,
    /// Its words.
    pub message: String,
}

impl Fault {
    fn new(name: &'static str, message: impl Into<String>) -> Self {
        Self {
            name,
            message: message.into(),
        }
    }

    /// `dev.alderlinux.Groves1.Error.NotReady`.
    #[must_use]
    pub fn not_ready(message: impl Into<String>) -> Self {
        Self::new("dev.alderlinux.Groves1.Error.NotReady", message)
    }

    /// `org.freedesktop.DBus.Error.ServiceUnknown`: the service is not admitting calls.
    #[must_use]
    pub fn unavailable(message: impl Into<String>) -> Self {
        Self::new("org.freedesktop.DBus.Error.ServiceUnknown", message)
    }

    /// `dev.alderlinux.Groves1.Error.Refused`.
    #[must_use]
    pub fn refused(message: impl Into<String>) -> Self {
        Self::new("dev.alderlinux.Groves1.Error.Refused", message)
    }

    /// `dev.alderlinux.Groves1.Error.NotFound`.
    #[must_use]
    pub fn not_found(name: &str) -> Self {
        Self::new(
            "dev.alderlinux.Groves1.Error.NotFound",
            format!("there is no grove called {name}"),
        )
    }

    /// `org.freedesktop.DBus.Error.UnknownMethod`: what a service that is older than the call
    /// answers.
    #[must_use]
    pub fn unknown_method(method: &str) -> Self {
        Self::new(
            "org.freedesktop.DBus.Error.UnknownMethod",
            format!("no method {method}"),
        )
    }

    /// `dev.alderlinux.Groves1.Error.NameTaken`.
    #[must_use]
    pub fn name_taken(name: &str) -> Self {
        Self::new(
            "dev.alderlinux.Groves1.Error.NameTaken",
            format!("a grove called {name} exists"),
        )
    }

    /// `dev.alderlinux.Groves1.Error.NotFound` for a job this owner does not know.
    #[must_use]
    pub fn no_such_job() -> Self {
        Self::new(
            "dev.alderlinux.Groves1.Error.NotFound",
            "there is no such job in this owner's life",
        )
    }

    /// `org.freedesktop.DBus.Error.InvalidArgs`.
    #[must_use]
    pub fn invalid_args(message: &str) -> Self {
        Self::invalid(message)
    }

    fn invalid(message: &str) -> Self {
        Self::new("org.freedesktop.DBus.Error.InvalidArgs", message)
    }
}

/// Read a method call.
///
/// # Errors
///
/// `UnknownMethod` for a method the interface does not have, `InvalidArgs` for arguments of the
/// wrong shape.
pub fn parse(method: &str, params: &glib::Variant) -> Result<Call, Fault> {
    match method {
        "List" => Ok(Call::List),
        "Resources" => Ok(Call::Resources),
        "Definitions" => Ok(Call::Definitions),
        "LeaveOut" => Ok(Call::LeaveOut),
        "Start" | "Stop" | "OpenTerminal" => {
            let (name,) = params
                .get::<(String,)>()
                .ok_or_else(|| Fault::invalid("expected one string: the grove's name"))?;
            Ok(match method {
                "Start" => Call::Start(name),
                "Stop" => Call::Stop(name),
                _ => Call::OpenTerminal(name),
            })
        }
        "Snapshot" => Ok(Call::Snapshot),
        "StartJob" | "StopJob" | "SetDefault" => {
            let (name, expect) = params
                .get::<(String, String)>()
                .ok_or_else(|| Fault::invalid("expected a name and an expected identity"))?;
            Ok(match method {
                "StartJob" => Call::StartJob(name, expect),
                "StopJob" => Call::StopJob(name, expect),
                _ => Call::SetDefault(name, expect),
            })
        }
        "CreateCurated" => {
            let (name, key) = params
                .get::<(String, String)>()
                .ok_or_else(|| Fault::invalid("expected a name and a catalogue key"))?;
            Ok(Call::CreateCurated(name, key))
        }
        "Cancel" => {
            let (epoch, serial) = params
                .get::<(u64, u64)>()
                .ok_or_else(|| Fault::invalid("expected an epoch and a serial"))?;
            Ok(Call::Cancel(epoch, serial))
        }
        "Rebuild" => {
            let (name, image, settings) = params
                .get::<(String, String, String)>()
                .ok_or_else(|| Fault::invalid("expected a name, an image and settings"))?;
            Ok(Call::Rebuild(name, image, settings))
        }
        other => Err(Fault::new(
            "org.freedesktop.DBus.Error.UnknownMethod",
            format!("no method {other}"),
        )),
    }
}

/// An answer taken from the rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    /// No return value.
    Unit,
    /// `List`: `(name, image, state, updates, is_default)`.
    List(Vec<(String, String, String, i32, bool)>),
    /// `Resources`: `(name, cgroup, cpu_limit, memory_limit)`.
    Resources(Vec<(String, String, u32, u64)>),
    /// `Definitions`: `(name, image, settings)`.
    Definitions(Vec<(String, String, String)>),
    /// `LeaveOut`.
    LeftOut(Vec<String>),
    /// `Snapshot` (version 4).
    Snapshot(groves_core::jobs::wire::SnapshotWire),
    /// A job: `(epoch, serial)`.
    Job(u64, u64),
}

impl Reply {
    /// The return value, as the bus carries it.
    #[must_use]
    pub fn to_variant(&self) -> Option<glib::Variant> {
        match self {
            Self::Unit => None,
            Self::List(v) => Some((v.clone(),).to_variant()),
            Self::Resources(v) => Some((v.clone(),).to_variant()),
            Self::Definitions(v) => Some((v.clone(),).to_variant()),
            Self::LeftOut(v) => Some((v.clone(),).to_variant()),
            Self::Snapshot(w) => Some(w.to_variant()),
            Self::Job(epoch, serial) => Some((*epoch, *serial).to_variant()),
        }
    }
}

/// What the owner of the groves is asked to do. The call is answered once it is accepted; how it
/// ends is the owner's to publish (a state change), until #958 gives it a completion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    /// Start a grove.
    Start(GroveId),
    /// Stop a grove.
    Stop(GroveId),
    /// Open a terminal in a grove.
    OpenTerminal(GroveId),
    /// Create the grove a record describes.
    Rebuild(Box<Definition>),
}

/// What a call comes to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// Answer now.
    Reply(Reply),
    /// A call of the jobs contract (version 4): only the service host, which owns the jobs,
    /// answers it. A bridge that does not own them answers `UnknownMethod`, as a version 3
    /// service does.
    Service(Call),
    /// Ask the owner, then answer with no value.
    Act(Act),
}

/// Read a call against the rows. `fresh` makes the identity of a rebuilt grove.
///
/// # Errors
///
/// The interface's errors: `NotReady` before Podman has been reached, `NotFound` for an unknown
/// name, `NameTaken` or `Refused` for a rebuild that cannot be.
pub fn answer(
    dir: &Directory,
    call: Call,
    fresh: impl FnOnce() -> Option<GroveId>,
) -> Result<Answer, Fault> {
    let r = &dir.records;
    match call {
        Call::Resources => {
            // The rows follow List; before Groves has reached Podman they are not known.
            if !r.ready {
                return Err(Fault::not_ready("Groves has not reached Podman yet"));
            }
            Ok(Answer::Reply(Reply::Resources(
                dir.entries
                    .iter()
                    .map(|e| {
                        (
                            e.name.clone(),
                            e.resources.0.clone(),
                            e.resources.1,
                            e.resources.2,
                        )
                    })
                    .collect(),
            )))
        }
        Call::List => Ok(Answer::Reply(Reply::List(
            dir.entries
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
                .collect(),
        ))),
        Call::Definitions if !r.ready => Err(Fault::not_ready(
            "Groves has not reached Podman yet, so its list of groves is not known",
        )),
        Call::Definitions => Ok(Answer::Reply(Reply::Definitions(
            r.defs
                .iter()
                .filter_map(record_of)
                .map(|rec| (rec.name, rec.image, rec.settings.to_string()))
                .collect(),
        ))),
        Call::LeaveOut => Ok(Answer::Reply(Reply::LeftOut(r.left_out.clone()))),
        Call::Rebuild(name, image, settings) => {
            if !r.ready {
                return Err(Fault::not_ready("Groves has not reached Podman yet"));
            }
            let settings = serde_json::from_str(&settings)
                .map_err(|e| Fault::invalid(&format!("the settings are not JSON: {e}")))?;
            let record = groves_core::record::Record {
                name: name.clone(),
                image,
                settings,
            };
            let fresh = fresh()
                .ok_or_else(|| Fault::refused("could not make an identity for the grove"))?;
            match rebuild(&record, &r.defs, fresh) {
                Ok(def) => Ok(Answer::Act(Act::Rebuild(Box::new(def)))),
                Err(RecordError::Refused(groves_kernel::rebuild::Refusal::NameTaken)) => {
                    Err(Fault::new(
                        "dev.alderlinux.Groves1.Error.NameTaken",
                        format!("a grove called {name} exists"),
                    ))
                }
                Err(e) => Err(Fault::refused(e.to_string())),
            }
        }
        call @ (Call::Snapshot
        | Call::StartJob(..)
        | Call::StopJob(..)
        | Call::CreateCurated(..)
        | Call::Cancel(..)
        | Call::SetDefault(..)) => Ok(Answer::Service(call)),
        Call::Start(name) => by_name(dir, &name).map(|id| Answer::Act(Act::Start(id))),
        Call::Stop(name) => by_name(dir, &name).map(|id| Answer::Act(Act::Stop(id))),
        Call::OpenTerminal(name) => {
            by_name(dir, &name).map(|id| Answer::Act(Act::OpenTerminal(id)))
        }
    }
}

fn by_name(dir: &Directory, name: &str) -> Result<GroveId, Fault> {
    dir.entries
        .iter()
        .find(|e| e.name == name)
        .map(|e| e.id.clone())
        .ok_or_else(|| Fault::not_found(name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use groves_kernel::State;
    use groves_service::snapshot::state_word;

    fn names(tag: &str) -> Vec<String> {
        let open = format!("<{tag} name=\"");
        XML.split(&open)
            .skip(1)
            .filter_map(|rest| rest.split('"').next().map(str::to_owned))
            .collect()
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

    #[test]
    fn every_method_is_read_and_a_wrong_shape_or_name_is_refused() {
        for m in ["List", "Resources", "Definitions", "LeaveOut"] {
            assert!(parse(m, &().to_variant()).is_ok(), "{m}");
        }
        for m in ["Start", "Stop", "OpenTerminal"] {
            assert_eq!(
                parse(m, &("rust",).to_variant()),
                Ok(match m {
                    "Start" => Call::Start("rust".into()),
                    "Stop" => Call::Stop("rust".into()),
                    _ => Call::OpenTerminal("rust".into()),
                })
            );
            assert!(parse(m, &(1u32,).to_variant()).is_err(), "{m}");
        }
        assert!(parse("Rebuild", &("a", "b").to_variant()).is_err());
        let unknown = parse("OpenEditor", &("rust",).to_variant());
        assert!(matches!(unknown, Err(f) if f.name.ends_with("UnknownMethod")));
    }

    fn row(name: &str, byte: u8) -> Entry {
        Entry {
            id: GroveId::parse(&format!("{byte:02x}").repeat(16)).expect("id"),
            name: name.to_owned(),
            image: "alpine".to_owned(),
            state: "running",
            updates: -1,
            is_default: false,
            resources: (String::new(), 0, 0),
        }
    }

    #[test]
    fn calls_are_answered_from_the_rows_and_an_unknown_name_is_not_found() {
        let dir = Directory {
            entries: vec![row("rust", 1)],
            records: Records {
                ready: true,
                ..Records::default()
            },
        };
        let none = || None;
        assert!(matches!(
            answer(&dir, Call::List, none),
            Ok(Answer::Reply(Reply::List(rows))) if rows.len() == 1
        ));
        assert_eq!(
            answer(&dir, Call::Stop("rust".into()), none),
            Ok(Answer::Act(Act::Stop(row("rust", 1).id)))
        );
        assert!(matches!(
            answer(&dir, Call::Start("go".into()), none),
            Err(f) if f.name.ends_with("NotFound")
        ));
    }

    #[test]
    fn before_podman_is_reached_the_backup_methods_say_not_ready_and_never_an_empty_list() {
        let dir = Directory::default();
        for call in [
            Call::Definitions,
            Call::Resources,
            Call::Rebuild("a".into(), "b".into(), "{}".into()),
        ] {
            assert!(matches!(answer(&dir, call, || None), Err(f) if f.name.ends_with("NotReady")),);
        }
        // List is not refused: an empty list is what it answers until then.
        assert!(answer(&dir, Call::List, || None).is_ok());
    }
}
