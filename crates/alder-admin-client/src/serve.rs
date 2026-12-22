use std::cell::RefCell;
use std::io::Read;
use std::os::fd::OwnedFd;
use std::rc::Rc;

use alder_admin::{AdminError, Backend, Caller, read_bounded};
use gio::prelude::*;
use gio::{DBusConnection, DBusMethodInvocation, RegistrationId};
use glib::Variant;
use glib::prelude::ToVariant;

use crate::{ERROR_PREFIX, INTERFACE, OBJECT_PATH, XML};

/// Keeps the export alive. Dropping it removes the object.
pub struct Served {
    connection: DBusConnection,
    id: Option<RegistrationId>,
}

impl Drop for Served {
    fn drop(&mut self) {
        if let Some(id) = self.id.take() {
            self.connection.unregister_object(id).unwrap_or_default();
        }
    }
}

fn fail(inv: DBusMethodInvocation, e: &AdminError) {
    let (kind, message) = match e {
        AdminError::NotAuthorized => ("NotAuthorized", "not authorised".to_owned()),
        AdminError::Changed => ("Changed", "the file is not what was opened".to_owned()),
        AdminError::Refused(r) => ("Refused", format!("{}: refused", r.code())),
        AdminError::Failed | AdminError::Unreachable => ("Failed", "failed".to_owned()),
    };
    inv.return_dbus_error(&format!("{ERROR_PREFIX}{kind}"), &message);
}

/// Who called: the bus name, and what the bus daemon says about it.
fn caller_of(connection: &DBusConnection, sender: Option<&str>) -> Option<Caller> {
    let name = sender?;
    let reply = connection
        .call_sync(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "GetConnectionCredentials",
            Some(&(name,).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            5_000,
            gio::Cancellable::NONE,
        )
        .ok()?;
    let dict = reply.child_value(0);
    let find = |key: &str| {
        dict.iter()
            .find(|e| e.child_value(0).get::<String>().as_deref() == Some(key))
            .and_then(|e| e.child_value(1).as_variant()?.get::<u32>())
    };
    Some(Caller {
        bus_name: name.to_owned(),
        uid: find("UnixUserID"),
        pid: find("ProcessID"),
    })
}

/// Reads at most 8 MiB from the descriptor the caller passed, which must be a regular file (a
/// memory file or a file on disk) so that reading it cannot wait for the caller.
fn read_content(fd: OwnedFd) -> Result<Vec<u8>, AdminError> {
    let mut file = std::fs::File::from(fd);
    let meta = file.metadata().map_err(|_e| AdminError::Failed)?;
    if !meta.is_file() {
        return Err(AdminError::Failed);
    }
    read_bounded(&mut file as &mut dyn Read)
}

/// Exports `backend` at [`OBJECT_PATH`] on `connection`. `busy(true)` is called before a call is
/// handled and `busy(false)` after, so a service can tell when it is idle. Call it on the thread
/// whose main loop serves the connection.
pub fn serve(
    connection: &DBusConnection,
    backend: Rc<RefCell<dyn Backend>>,
    busy: Option<Rc<dyn Fn(bool)>>,
) -> Result<Served, glib::Error> {
    let node = gio::DBusNodeInfo::for_xml(XML)?;
    let iface = node
        .lookup_interface(INTERFACE)
        .ok_or_else(|| glib::Error::new(gio::IOErrorEnum::Failed, "interface missing"))?;
    let id = connection
        .register_object(OBJECT_PATH, &iface)
        .method_call(move |conn, sender, _path, _iface, method, params, inv| {
            if let Some(b) = &busy {
                b(true);
            }
            handle(&conn, &backend, sender, method, &params, inv);
            if let Some(b) = &busy {
                b(false);
            }
        })
        .property(|_conn, _sender, _path, _iface, name| match name {
            "Version" => 1u32.to_variant(),
            _ => 0u32.to_variant(),
        })
        .build()?;
    Ok(Served {
        connection: connection.clone(),
        id: Some(id),
    })
}

fn handle(
    conn: &DBusConnection,
    backend: &Rc<RefCell<dyn Backend>>,
    sender: Option<&str>,
    method: &str,
    params: &Variant,
    inv: DBusMethodInvocation,
) {
    let Some(caller) = caller_of(conn, sender) else {
        fail(inv, &AdminError::Failed);
        return;
    };
    match method {
        "WriteFile" => {
            let path = params.child_value(0).get::<String>();
            let expected = params.child_value(1).get::<String>();
            let index = params.child_value(2).get::<glib::variant::Handle>();
            let (Some(path), Some(expected), Some(index)) = (path, expected, index) else {
                fail(inv, &AdminError::Failed);
                return;
            };
            let fd = inv
                .message()
                .unix_fd_list()
                .and_then(|l| l.get(index.0).ok());
            let Some(fd) = fd else {
                fail(inv, &AdminError::Failed);
                return;
            };
            let content = match read_content(fd) {
                Ok(c) => c,
                Err(e) => {
                    fail(inv, &e);
                    return;
                }
            };
            let result = backend
                .borrow_mut()
                .write_file(&caller, &path, &expected, &content);
            match result {
                Ok(hash) => inv.return_value(Some(&(hash,).to_variant())),
                Err(e) => fail(inv, &e),
            }
        }
        "SignalProcess" => {
            let pid = params.child_value(0).get::<u32>();
            let start = params.child_value(1).get::<u64>();
            let signal = params.child_value(2).get::<String>();
            let (Some(pid), Some(start), Some(signal)) = (pid, start, signal) else {
                fail(inv, &AdminError::Failed);
                return;
            };
            let result = backend
                .borrow_mut()
                .signal_process(&caller, pid, start, &signal);
            match result {
                Ok(sent) => inv.return_value(Some(&(sent,).to_variant())),
                Err(e) => fail(inv, &e),
            }
        }
        _ => fail(inv, &AdminError::Failed),
    }
}
