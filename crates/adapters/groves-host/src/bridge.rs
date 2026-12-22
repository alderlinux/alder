//! Serving `dev.alderlinux.Groves1` on a bus connection, and sending its signals. Built on `gio`
//! itself, not on a toolkit's re-export: the window's bridge and the service host share it. What a
//! method does is the caller's closure; reading it and answering from the rows is [`crate::iface`].

use crate::iface::{self, Fault};
use gio::prelude::*;
use groves_service::snapshot::Announcement;

/// An object registered on a connection.
pub struct Served {
    connection: gio::DBusConnection,
    id: Option<gio::RegistrationId>,
}

impl Served {
    /// Export the interface at [`iface::PATH`]. `call` gets the method and its arguments and
    /// returns the value to answer with, or an error of the interface.
    ///
    /// # Errors
    ///
    /// The description does not parse (a defect), or the connection refuses the object.
    pub fn register(
        connection: &gio::DBusConnection,
        version: u32,
        call: impl Fn(&str, &glib::Variant) -> Result<Option<glib::Variant>, Fault> + 'static,
    ) -> Result<Self, glib::Error> {
        let node = gio::DBusNodeInfo::for_xml(iface::XML)?;
        let info = node.lookup_interface(iface::INTERFACE).ok_or_else(|| {
            glib::Error::new(
                gio::IOErrorEnum::InvalidData,
                "the interface is not described",
            )
        })?;
        let id = connection
            .register_object(iface::PATH, &info)
            .method_call(move |_, _, _, _, method, params, invocation| {
                match call(method, &params) {
                    Ok(value) => invocation.return_value(value.as_ref()),
                    Err(fault) => invocation.return_dbus_error(fault.name, &fault.message),
                }
            })
            .property(move |_, _, _, _, name| match name {
                "Version" => version.to_variant(),
                _ => ().to_variant(),
            })
            .build()?;
        Ok(Self {
            connection: connection.clone(),
            id: Some(id),
        })
    }

    /// Emit the signals for what changed. A signal that cannot be sent is logged: the next
    /// publication announces the difference again only if the rows changed again, and the
    /// rows themselves stay readable through `List`.
    pub fn announce(&self, announcements: &[Announcement]) {
        for a in announcements {
            let (name, args) = encode(a);
            debug_assert!(
                iface::SIGNALS.contains(&name),
                "{name} is not in the description"
            );
            if let Err(e) =
                self.connection
                    .emit_signal(None, iface::PATH, iface::INTERFACE, name, Some(&args))
            {
                tracing::warn!("could not emit {name}: {e}");
            }
        }
    }

    /// Emit `Changed(revision)`: what `Snapshot` returns is not what it returned.
    pub fn announce_revision(&self, revision: u64) {
        if let Err(e) = self.connection.emit_signal(
            None,
            iface::PATH,
            iface::INTERFACE,
            iface::REVISION_CHANGED,
            Some(&(revision,).to_variant()),
        ) {
            tracing::warn!("could not emit {}: {e}", iface::REVISION_CHANGED);
        }
    }

    /// Take the object off the connection. No further call reaches the closure.
    pub fn withdraw(&mut self) {
        if let Some(id) = self.id.take() {
            if let Err(e) = self.connection.unregister_object(id) {
                tracing::warn!("could not withdraw {}: {e}", iface::INTERFACE);
            }
        }
    }
}

/// A signal's name and arguments.
#[must_use]
pub fn encode(a: &Announcement) -> (&'static str, glib::Variant) {
    match a {
        Announcement::Changed(n, state, updates) => {
            (iface::CHANGED, (n.as_str(), *state, *updates).to_variant())
        }
        Announcement::Removed(n) => (iface::REMOVED, (n.as_str(),).to_variant()),
        Announcement::Resources(n, (cgroup, cpu, memory)) => (
            iface::RESOURCES_CHANGED,
            (n.as_str(), cgroup.as_str(), *cpu, *memory).to_variant(),
        ),
    }
}
