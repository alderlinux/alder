use std::io::{Seek, Write};

use alder_admin::{Admin, AdminError, Refusal, SignalKind};
use alder_proc::{Delivery, ProcError, ProcessRef, Signal, Signals};
use gio::{Cancellable, DBusCallFlags, DBusConnection};
use glib::Variant;
use glib::prelude::ToVariant;

use crate::{BUS_NAME, ERROR_PREFIX, INTERFACE, OBJECT_PATH, TIMEOUT_MS};

/// The `Admin` port over a bus connection.
pub struct Client {
    connection: DBusConnection,
    name: String,
}

fn map_error(e: &glib::Error) -> AdminError {
    let Some(name) = gio::DBusError::remote_error(e) else {
        return AdminError::Unreachable;
    };
    let Some(kind) = name.strip_prefix(ERROR_PREFIX) else {
        return AdminError::Unreachable;
    };
    let mut plain = e.clone();
    gio::DBusError::strip_remote_error(&mut plain);
    match kind {
        "NotAuthorized" => AdminError::NotAuthorized,
        "Changed" => AdminError::Changed,
        "Refused" => {
            Refusal::from_message(plain.message()).map_or(AdminError::Failed, AdminError::Refused)
        }
        _ => AdminError::Failed,
    }
}

impl Client {
    /// Connects to the system bus; the bus starts the service on the first call.
    pub fn connect() -> Result<Self, AdminError> {
        let connection = gio::bus_get_sync(gio::BusType::System, Cancellable::NONE)
            .ok()
            .ok_or(AdminError::Unreachable)?;
        Ok(Self::with_connection(connection, BUS_NAME))
    }

    /// An existing connection and the name the service owns on it (a private bus in a test).
    pub fn with_connection(connection: DBusConnection, name: &str) -> Self {
        Self {
            connection,
            name: name.to_owned(),
        }
    }
}

/// A file descriptor holding `bytes`, positioned at the start.
fn memfd_with(bytes: &[u8]) -> Result<std::fs::File, AdminError> {
    let fd = rustix::fs::memfd_create("alder-admin", rustix::fs::MemfdFlags::CLOEXEC)
        .map_err(|_e| AdminError::Failed)?;
    let mut file = std::fs::File::from(fd);
    file.write_all(bytes).map_err(|_e| AdminError::Failed)?;
    file.rewind().map_err(|_e| AdminError::Failed)?;
    Ok(file)
}

impl Admin for Client {
    fn write_file(
        &mut self,
        path: &str,
        expected: &str,
        content: &[u8],
    ) -> Result<String, AdminError> {
        let file = memfd_with(content)?;
        let fds = gio::UnixFDList::from_array([file]);
        let params = Variant::tuple_from_iter([
            path.to_variant(),
            expected.to_variant(),
            glib::variant::Handle(0).to_variant(),
        ]);
        let (reply, _fds) = self
            .connection
            .call_with_unix_fd_list_sync(
                Some(&self.name),
                OBJECT_PATH,
                INTERFACE,
                "WriteFile",
                Some(&params),
                None,
                DBusCallFlags::NONE,
                TIMEOUT_MS,
                Some(&fds),
                Cancellable::NONE,
            )
            .map_err(|e| map_error(&e))?;
        reply
            .child_value(0)
            .get::<String>()
            .ok_or(AdminError::Failed)
    }

    fn signal(
        &mut self,
        pid: u32,
        start_time: u64,
        signal: SignalKind,
    ) -> Result<bool, AdminError> {
        let params = (pid, start_time, signal.word()).to_variant();
        let reply = self
            .connection
            .call_sync(
                Some(&self.name),
                OBJECT_PATH,
                INTERFACE,
                "SignalProcess",
                Some(&params),
                None,
                DBusCallFlags::NONE,
                TIMEOUT_MS,
                Cancellable::NONE,
            )
            .map_err(|e| map_error(&e))?;
        reply.child_value(0).get::<bool>().ok_or(AdminError::Failed)
    }
}

/// `alder_proc::Signals` through the helper: the route for a process the user does not own.
pub struct BusSignals<A: Admin> {
    admin: A,
}

impl<A: Admin> BusSignals<A> {
    pub fn new(admin: A) -> Self {
        Self { admin }
    }
}

impl<A: Admin> Signals for BusSignals<A> {
    /// A cancelled dialog, a refusal and an unreachable helper are all [`ProcError::Unavailable`]:
    /// nothing was sent.
    fn send(&mut self, process: ProcessRef, signal: Signal) -> Result<Delivery, ProcError> {
        let kind = match signal {
            Signal::Terminate => SignalKind::Terminate,
            Signal::Kill => SignalKind::Kill,
        };
        match self
            .admin
            .signal(process.pid.get(), process.start.get(), kind)
        {
            Ok(true) => Ok(Delivery::Sent),
            Ok(false) => Ok(Delivery::Gone),
            Err(_e) => Err(ProcError::Unavailable),
        }
    }
}
