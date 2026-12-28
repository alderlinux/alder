//! Polkit authorization checks over the system D-Bus (`org.freedesktop.PolicyKit1`).

use std::collections::HashMap;

use gio::{Cancellable, DBusCallFlags, DBusConnection};
use glib::Variant;
use glib::prelude::ToVariant;

/// `AllowUserInteraction`: Polkit may prompt the active user via their session agent.
const ALLOW_USER_INTERACTION: u32 = 1;
/// Allow ample time for a user to type an administrator password.
const TIMEOUT_MS: i32 = 600_000;

/// Identity of a D-Bus caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Caller {
    /// Unique D-Bus connection name (e.g. `:1.42`).
    pub bus_name: String,
    /// Unix UID reported by `org.freedesktop.DBus`, if available.
    pub uid: Option<u32>,
}

/// Authorization decision oracle (Polkit in production, fake in tests).
pub trait Authority {
    /// Returns `Ok(true)` if `caller` is authorized for `action_id`, `Ok(false)` if refused.
    ///
    /// # Errors
    ///
    /// Returns an error message if Polkit could not be queried.
    fn authorize(
        &mut self,
        caller: &Caller,
        action_id: &str,
        message: &str,
    ) -> Result<bool, String>;
}

/// Real Polkit authority calling `org.freedesktop.PolicyKit1.Authority.CheckAuthorization`.
pub struct PolkitAuthority {
    connection: DBusConnection,
}

impl PolkitAuthority {
    /// Wraps the system bus connection.
    #[must_use]
    pub const fn new(connection: DBusConnection) -> Self {
        Self { connection }
    }
}

impl Authority for PolkitAuthority {
    fn authorize(
        &mut self,
        caller: &Caller,
        action_id: &str,
        message: &str,
    ) -> Result<bool, String> {
        let subject_details: HashMap<String, Variant> =
            HashMap::from([("name".to_owned(), caller.bus_name.to_variant())]);
        let subject = Variant::tuple_from_iter([
            "system-bus-name".to_variant(),
            subject_details.to_variant(),
        ]);
        let details: HashMap<String, String> =
            HashMap::from([("polkit.message".to_owned(), message.to_owned())]);
        let params = Variant::tuple_from_iter([
            subject,
            action_id.to_variant(),
            details.to_variant(),
            ALLOW_USER_INTERACTION.to_variant(),
            "".to_variant(),
        ]);
        let reply = self
            .connection
            .call_sync(
                Some("org.freedesktop.PolicyKit1"),
                "/org/freedesktop/PolicyKit1/Authority",
                "org.freedesktop.PolicyKit1.Authority",
                "CheckAuthorization",
                Some(&params),
                None,
                DBusCallFlags::NONE,
                TIMEOUT_MS,
                Cancellable::NONE,
            )
            .map_err(|e| format!("polkit did not answer: {e}"))?;
        reply
            .child_value(0)
            .child_value(0)
            .get::<bool>()
            .ok_or_else(|| "unexpected polkit CheckAuthorization reply".to_owned())
    }
}

/// Configurable fake authority for tests.
#[derive(Clone, Debug)]
pub struct FakeAuthority {
    allow: bool,
    pub calls: Vec<(String, String)>,
}

impl FakeAuthority {
    /// Allows all requests.
    #[must_use]
    pub const fn allow_all() -> Self {
        Self {
            allow: true,
            calls: Vec::new(),
        }
    }

    /// Denies all requests.
    #[must_use]
    pub const fn deny_all() -> Self {
        Self {
            allow: false,
            calls: Vec::new(),
        }
    }

    /// Changes whether subsequent checks succeed.
    pub const fn set_allow(&mut self, allow: bool) {
        self.allow = allow;
    }
}

impl Authority for FakeAuthority {
    fn authorize(
        &mut self,
        caller: &Caller,
        action_id: &str,
        _message: &str,
    ) -> Result<bool, String> {
        self.calls
            .push((caller.bus_name.clone(), action_id.to_owned()));
        Ok(self.allow)
    }
}
