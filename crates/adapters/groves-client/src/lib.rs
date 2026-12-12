//! The client of `dev.alderlinux.Groves1`: the one way any other Alder
//! process learns about groves, behind the [`Groves`] port.
//!
//! Calls block the caller for at most [`TIMEOUT_MS`] and never start Groves:
//! asking about groves must not open a window. When Groves is not on the bus
//! the answer is [`PortError::Unavailable`]. Signals arrive on the thread
//! default main context of the thread that called [`GroveClient::watch`].

use gio::prelude::*;
use gio::{BusType, Cancellable, DBusCallFlags, DBusConnection, DBusSignalFlags};
use glib::Variant;
use groves_core::location::Roots;
use groves_core::port::{Change, GroveInfo, GroveState, Groves, PortError, Row, Subscription};
use groves_kernel::GroveName;

/// The well-known bus name.
pub const BUS_NAME: &str = "dev.alderlinux.Groves";
/// The object path.
pub const OBJECT_PATH: &str = "/dev/alderlinux/Groves";
/// The interface.
pub const INTERFACE: &str = "dev.alderlinux.Groves1";
/// How long a call may take before it is an error, in milliseconds.
pub const TIMEOUT_MS: i32 = 5_000;

/// The method signatures this client relies on: name, input, output. A test
/// compares them with `data/dev.alderlinux.Groves1.xml`.
pub const METHODS: [(&str, &str, &str); 4] = [
    ("List", "", "a(sssib)"),
    ("Start", "s", ""),
    ("Stop", "s", ""),
    ("OpenTerminal", "s", ""),
];

/// The signal signatures this client subscribes to.
pub const SIGNALS: [(&str, &str); 2] = [("GroveChanged", "ssi"), ("GroveRemoved", "s")];

const NOT_FOUND: &str = "dev.alderlinux.Groves1.Error.NotFound";

/// A connection to the session bus and what is needed to read groves.
pub struct GroveClient {
    connection: DBusConnection,
    roots: Roots,
    timeout_ms: i32,
}

impl GroveClient {
    /// Connect to the session bus.
    ///
    /// # Errors
    ///
    /// [`PortError::Unavailable`] when there is no session bus.
    pub fn connect(roots: Roots) -> Result<Self, PortError> {
        let connection = gio::bus_get_sync(BusType::Session, Cancellable::NONE)
            .map_err(|e| PortError::Unavailable(e.message().to_owned()))?;
        Ok(Self {
            connection,
            roots,
            timeout_ms: TIMEOUT_MS,
        })
    }

    /// Use an existing connection (a private bus in a test).
    #[must_use]
    pub fn with_connection(connection: DBusConnection, roots: Roots) -> Self {
        Self {
            connection,
            roots,
            timeout_ms: TIMEOUT_MS,
        }
    }

    /// The same client with calls that give up after `ms` milliseconds instead of
    /// [`TIMEOUT_MS`]: for a caller that must not wait, such as a launcher opening.
    #[must_use]
    pub fn with_timeout(mut self, ms: i32) -> Self {
        self.timeout_ms = ms;
        self
    }

    fn call(&self, method: &str, params: Option<&Variant>) -> Result<Variant, PortError> {
        self.connection
            .call_sync(
                Some(BUS_NAME),
                OBJECT_PATH,
                INTERFACE,
                method,
                params,
                None,
                DBusCallFlags::NO_AUTO_START,
                self.timeout_ms,
                Cancellable::NONE,
            )
            .map_err(|e| map_error(&e))
    }

    fn by_name(&self, method: &str, name: &GroveName) -> Result<(), PortError> {
        self.call(method, Some(&(name.as_str(),).to_variant()))
            .map(|_| ())
    }
}

fn map_error(e: &glib::Error) -> PortError {
    let remote = gio::DBusError::remote_error(e);
    let mut plain = e.clone();
    gio::DBusError::strip_remote_error(&mut plain);
    let words = plain.message().to_owned();
    match remote.as_deref() {
        Some(NOT_FOUND) => PortError::NotFound(words),
        Some(
            "org.freedesktop.DBus.Error.ServiceUnknown"
            | "org.freedesktop.DBus.Error.NameHasNoOwner"
            | "org.freedesktop.DBus.Error.NoReply"
            | "org.freedesktop.DBus.Error.Disconnected",
        ) => PortError::Unavailable(words),
        _ if e.matches(gio::IOErrorEnum::TimedOut) || e.matches(gio::IOErrorEnum::Closed) => {
            PortError::Unavailable(words)
        }
        _ => PortError::Refused(words),
    }
}

impl Groves for GroveClient {
    fn list(&self) -> Result<Vec<GroveInfo>, PortError> {
        let reply = self.call("List", None)?;
        let (rows,) = reply
            .get::<(Vec<(String, String, String, i32, bool)>,)>()
            .ok_or_else(|| PortError::Malformed(format!("List returned {}", reply.type_())))?;
        rows.into_iter()
            .map(|(name, image, state, updates, is_default)| {
                GroveInfo::from_row(
                    &Row {
                        name,
                        image,
                        state,
                        updates,
                        is_default,
                    },
                    &self.roots.groves,
                )
            })
            .collect()
    }

    fn start(&self, name: &GroveName) -> Result<(), PortError> {
        self.by_name("Start", name)
    }

    fn stop(&self, name: &GroveName) -> Result<(), PortError> {
        self.by_name("Stop", name)
    }

    fn open_terminal(&self, name: &GroveName) -> Result<(), PortError> {
        self.by_name("OpenTerminal", name)
    }

    fn watch(&self, on_change: Box<dyn Fn(&Change)>) -> Subscription {
        let on_change: std::rc::Rc<dyn Fn(&Change)> = on_change.into();
        let changed = {
            let on_change = std::rc::Rc::clone(&on_change);
            self.connection.subscribe_to_signal(
                Some(BUS_NAME),
                Some(INTERFACE),
                Some("GroveChanged"),
                Some(OBJECT_PATH),
                None,
                DBusSignalFlags::NONE,
                move |signal| {
                    let Some((name, state, updates)) =
                        signal.parameters.get::<(String, String, i32)>()
                    else {
                        return;
                    };
                    if let Ok(name) = GroveName::parse(&name) {
                        on_change(&Change::Changed {
                            name,
                            state: GroveState::parse(&state),
                            updates: u32::try_from(updates).ok(),
                        });
                    }
                },
            )
        };
        let removed = self.connection.subscribe_to_signal(
            Some(BUS_NAME),
            Some(INTERFACE),
            Some("GroveRemoved"),
            Some(OBJECT_PATH),
            None,
            DBusSignalFlags::NONE,
            move |signal| {
                if let Some((name,)) = signal.parameters.get::<(String,)>()
                    && let Ok(name) = GroveName::parse(&name)
                {
                    on_change(&Change::Removed(name));
                }
            },
        );
        Box::new((changed, removed))
    }
}
