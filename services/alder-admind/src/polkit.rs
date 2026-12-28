use std::collections::HashMap;

use alder_admin::{AdminError, Authority, Caller, Verdict};
use gio::{Cancellable, DBusCallFlags, DBusConnection};
use glib::Variant;
use glib::prelude::ToVariant;

/// `AllowUserInteraction`: polkit may ask the person, through the session's agent.
const ALLOW_USER_INTERACTION: u32 = 1;
/// A person may take a while over a password.
const TIMEOUT_MS: i32 = 600_000;

/// Polkit's `CheckAuthorization`, for the caller as a bus name. The message is passed as
/// `polkit.message`, which polkit honours from a caller that is root.
pub struct Polkit {
    connection: DBusConnection,
}

impl Polkit {
    pub fn new(connection: DBusConnection) -> Self {
        Self { connection }
    }
}

impl Authority for Polkit {
    fn check(
        &mut self,
        caller: &Caller,
        action_id: &str,
        message: &str,
    ) -> Result<Verdict, AdminError> {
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
            .map_err(|e| {
                tracing::warn!("polkit did not answer: {e}");
                AdminError::Failed
            })?;
        let authorised = reply
            .child_value(0)
            .child_value(0)
            .get::<bool>()
            .ok_or(AdminError::Failed)?;
        Ok(if authorised {
            Verdict::Yes
        } else {
            Verdict::No
        })
    }
}
