use alder_backup::port::{Backup, Change, Subscription};
use alder_backup::restore::{Choice, RestorePreview};
use alder_backup::wire;
use alder_backup::{BackupError, BackupId, Found, Location, Settings, Status, Suitability};
use gio::{Cancellable, DBusCallFlags, DBusConnection, DBusSignalFlags};
use glib::Variant;
use glib::prelude::ToVariant;

use crate::{BUS_NAME, ERROR_NAME, INTERFACE, OBJECT_PATH};

/// How long a call may take. Every method answers at once: a run goes on in the service.
const TIMEOUT_MS: i32 = 10_000;

/// The `Backup` port over a bus connection.
pub struct Client {
    connection: DBusConnection,
    /// The service's bus name.
    name: Option<String>,
}

fn map_error(e: &glib::Error) -> BackupError {
    match gio::DBusError::remote_error(e).as_deref() {
        Some(ERROR_NAME) => {
            let mut plain = e.clone();
            gio::DBusError::strip_remote_error(&mut plain);
            wire::error_from(plain.message())
        }
        _ => BackupError::Unavailable,
    }
}

impl Client {
    /// Connects to the session bus; the bus starts the service on the first call.
    pub fn connect() -> Result<Self, BackupError> {
        let connection = gio::bus_get_sync(gio::BusType::Session, Cancellable::NONE)
            .ok()
            .ok_or(BackupError::Unavailable)?;
        Ok(Self {
            connection,
            name: Some(BUS_NAME.to_owned()),
        })
    }

    /// Uses an existing connection to a bus and the name the service owns on it (a private bus in a test).
    pub fn with_connection(connection: DBusConnection, name: &str) -> Self {
        Self {
            connection,
            name: Some(name.to_owned()),
        }
    }

    fn call(&self, method: &str, params: Option<&Variant>) -> Result<Variant, BackupError> {
        self.connection
            .call_sync(
                self.name.as_deref(),
                OBJECT_PATH,
                INTERFACE,
                method,
                params,
                None,
                DBusCallFlags::NONE,
                TIMEOUT_MS,
                Cancellable::NONE,
            )
            .map_err(|e| map_error(&e))
    }

    fn text(&self, method: &str, params: Option<&Variant>) -> Result<String, BackupError> {
        self.call(method, params)?
            .child_value(0)
            .get::<String>()
            .ok_or(BackupError::Unavailable)
    }
}

fn bad<T>(r: Result<T, wire::WireError>) -> Result<T, BackupError> {
    r.ok().ok_or(BackupError::Unavailable)
}

impl Backup for Client {
    fn settings(&self) -> Result<Settings, BackupError> {
        bad(wire::settings_from(&self.text("Settings", None)?))
    }

    fn set_settings(&self, settings: Settings) -> Result<(), BackupError> {
        self.call(
            "SetSettings",
            Some(&(wire::settings_text(&settings),).to_variant()),
        )
        .map(|_| ())
    }

    fn check(&self, location: &Location) -> Result<Suitability, BackupError> {
        let t = self.text(
            "Check",
            Some(&(wire::location_text(location),).to_variant()),
        )?;
        bad(wire::suitability_from(&t))
    }

    fn status(&self) -> Result<Status, BackupError> {
        bad(wire::status_from(&self.text("Status", None)?))
    }

    fn back_up_now(&self) -> Result<(), BackupError> {
        self.call("BackUpNow", None).map(|_| ())
    }

    fn cancel(&self) -> Result<(), BackupError> {
        self.call("Cancel", None).map(|_| ())
    }

    fn find(&self, location: &Location) -> Result<Vec<Found>, BackupError> {
        let t = self.text("Find", Some(&(wire::location_text(location),).to_variant()))?;
        bad(wire::found_from(&t))
    }

    fn preview_restore(&self, id: BackupId) -> Result<RestorePreview, BackupError> {
        let t = self.text("PreviewRestore", Some(&(id.get(),).to_variant()))?;
        bad(wire::preview_from(&t))
    }

    fn restore(&self, id: BackupId, choice: Option<Choice>) -> Result<(), BackupError> {
        let args = (id.get(), wire::choice_text(choice)).to_variant();
        self.call("Restore", Some(&args)).map(|_| ())
    }

    fn watch(&self, on_change: Box<dyn Fn(&Change)>) -> Subscription {
        let id = self.connection.signal_subscribe(
            self.name.as_deref(),
            Some(INTERFACE),
            Some("Changed"),
            Some(OBJECT_PATH),
            None,
            DBusSignalFlags::NONE,
            move |_, _, _, _, _, args| {
                if let Some(change) = args
                    .child_value(0)
                    .get::<String>()
                    .and_then(|t| wire::change_from(&t))
                {
                    on_change(&change);
                }
            },
        );
        Box::new(Unsubscribe {
            connection: self.connection.clone(),
            id: Some(id),
        })
    }
}

struct Unsubscribe {
    connection: DBusConnection,
    id: Option<gio::SignalSubscriptionId>,
}

impl Drop for Unsubscribe {
    fn drop(&mut self) {
        if let Some(id) = self.id.take() {
            self.connection.signal_unsubscribe(id);
        }
    }
}
