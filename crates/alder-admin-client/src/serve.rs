use std::rc::Rc;

use alder_admin::{AdminError, AsyncBackend, Caller};
use gio::{DBusConnection, DBusMethodInvocation, RegistrationId};
use glib::Variant;
use glib::prelude::ToVariant;

use crate::{ERROR_PREFIX, INTERFACE, OBJECT_PATH, XML};

struct LocalTask {
    handle: Option<glib::JoinHandle<()>>,
    completed: Rc<std::cell::Cell<bool>>,
}

impl Drop for LocalTask {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take()
            && !self.completed.get()
        {
            handle.abort();
        }
    }
}

/// Keeps the export alive. Dropping it removes the object and cancels in-flight handlers.
pub struct Served {
    connection: DBusConnection,
    id: Option<RegistrationId>,
    _tasks: Rc<std::cell::RefCell<std::collections::BTreeMap<u64, LocalTask>>>,
}

impl Drop for Served {
    fn drop(&mut self) {
        if let Some(id) = self.id.take() {
            self.connection.unregister_object(id).unwrap_or_default();
        }
    }
}

struct BusyGuard(Option<Rc<dyn Fn(bool)>>);

impl BusyGuard {
    fn new(busy: Option<Rc<dyn Fn(bool)>>) -> Self {
        if let Some(b) = &busy {
            b(true);
        }
        Self(busy)
    }
}

impl Drop for BusyGuard {
    fn drop(&mut self) {
        if let Some(b) = &self.0 {
            b(false);
        }
    }
}

fn fail(inv: DBusMethodInvocation, e: &AdminError) {
    let (kind, message) = match e {
        AdminError::NotAuthorized => ("NotAuthorized", "not authorised".to_owned()),
        AdminError::Refused(r) => ("Refused", format!("{}: refused", r.code())),
        AdminError::Failed | AdminError::Unreachable => ("Failed", "failed".to_owned()),
    };
    inv.return_dbus_error(&format!("{ERROR_PREFIX}{kind}"), &message);
}

/// Who called: the bus name, and what the bus daemon says about it, resolved asynchronously.
async fn caller_of(connection: &DBusConnection, sender: Option<&str>) -> Option<Caller> {
    let name = sender?;
    let reply = connection
        .call_future(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "GetConnectionCredentials",
            Some(&(name,).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            5_000,
        )
        .await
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

/// Exports `backend` at [`OBJECT_PATH`] on `connection`. `busy(true)` is called when a call starts
/// and `busy(false)` when its async handling completes, so a service can tell when it is idle.
/// Call it on the thread whose main loop serves the connection.
pub fn serve(
    connection: &DBusConnection,
    backend: Rc<dyn AsyncBackend>,
    busy: Option<Rc<dyn Fn(bool)>>,
) -> Result<Served, glib::Error> {
    let node = gio::DBusNodeInfo::for_xml(XML)?;
    let iface = node
        .lookup_interface(INTERFACE)
        .ok_or_else(|| glib::Error::new(gio::IOErrorEnum::Failed, "interface missing"))?;
    let tasks: Rc<std::cell::RefCell<std::collections::BTreeMap<u64, LocalTask>>> =
        Rc::new(std::cell::RefCell::new(std::collections::BTreeMap::new()));
    let next_task = Rc::new(std::cell::Cell::new(0u64));
    let tasks_cb = Rc::clone(&tasks);
    let id = connection
        .register_object(OBJECT_PATH, &iface)
        .method_call(move |conn, sender, _path, _iface, method, params, inv| {
            let guard = BusyGuard::new(busy.clone());
            let backend = Rc::clone(&backend);
            let sender = sender.map(str::to_owned);
            let method = method.to_owned();
            let task_id = next_task.get().wrapping_add(1);
            next_task.set(task_id);
            let active = Rc::clone(&tasks_cb);
            let completed = Rc::new(std::cell::Cell::new(false));
            let mark = Rc::clone(&completed);
            let handle = glib::spawn_future_local(async move {
                let _guard = guard;
                handle(&conn, &backend, sender.as_deref(), &method, &params, inv).await;
                mark.set(true);
                let _done = active.borrow_mut().remove(&task_id);
            });
            tasks_cb.borrow_mut().insert(
                task_id,
                LocalTask {
                    handle: Some(handle),
                    completed,
                },
            );
        })
        .property(|_conn, _sender, _path, _iface, name| match name {
            "Version" => 1u32.to_variant(),
            _ => 0u32.to_variant(),
        })
        .build()?;
    Ok(Served {
        connection: connection.clone(),
        id: Some(id),
        _tasks: tasks,
    })
}

async fn handle(
    conn: &DBusConnection,
    backend: &Rc<dyn AsyncBackend>,
    sender: Option<&str>,
    method: &str,
    params: &Variant,
    inv: DBusMethodInvocation,
) {
    if method != "SignalProcess" {
        fail(inv, &AdminError::Failed);
        return;
    }
    let pid = params.child_value(0).get::<u32>();
    let start = params.child_value(1).get::<u64>();
    let signal = params.child_value(2).get::<String>();
    let (Some(pid), Some(start), Some(signal)) = (pid, start, signal) else {
        fail(inv, &AdminError::Failed);
        return;
    };
    let Some(caller) = caller_of(conn, sender).await else {
        fail(inv, &AdminError::Failed);
        return;
    };
    match backend.signal_process(caller, pid, start, signal).await {
        Ok(sent) => inv.return_value(Some(&(sent,).to_variant())),
        Err(e) => fail(inv, &e),
    }
}
