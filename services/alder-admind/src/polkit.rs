use std::collections::HashMap;

use alder_admin::{AdminError, AsyncAuthority, AuthFuture, Caller, Verdict};
use gio::{DBusCallFlags, DBusConnection};
use glib::Variant;
use glib::prelude::ToVariant;

/// `AllowUserInteraction`: polkit may ask the person, through the session's agent.
const ALLOW_USER_INTERACTION: u32 = 1;
/// A person may take a while over a password.
const TIMEOUT_MS: i32 = 600_000;

/// Polkit's `CheckAuthorization`, for the caller as a bus name, executed asynchronously so the
/// GLib main loop stays responsive while the user enters a password. The message is passed as
/// `polkit.message`, which polkit honours from a caller that is root.
#[derive(Clone, Debug)]
pub struct Polkit {
    connection: DBusConnection,
}

impl Polkit {
    pub fn new(connection: DBusConnection) -> Self {
        Self { connection }
    }
}

impl AsyncAuthority for Polkit {
    fn check(&self, caller: Caller, action_id: &'static str, message: String) -> AuthFuture {
        let connection = self.connection.clone();
        Box::pin(async move {
            let subject_details: HashMap<String, Variant> =
                HashMap::from([("name".to_owned(), caller.bus_name.to_variant())]);
            let subject = Variant::tuple_from_iter([
                "system-bus-name".to_variant(),
                subject_details.to_variant(),
            ]);
            let details: HashMap<String, String> =
                HashMap::from([("polkit.message".to_owned(), message)]);
            let params = Variant::tuple_from_iter([
                subject,
                action_id.to_variant(),
                details.to_variant(),
                ALLOW_USER_INTERACTION.to_variant(),
                "".to_variant(),
            ]);
            let reply = connection
                .call_future(
                    Some("org.freedesktop.PolicyKit1"),
                    "/org/freedesktop/PolicyKit1/Authority",
                    "org.freedesktop.PolicyKit1.Authority",
                    "CheckAuthorization",
                    Some(&params),
                    None,
                    DBusCallFlags::NONE,
                    TIMEOUT_MS,
                )
                .await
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
        })
    }
}
