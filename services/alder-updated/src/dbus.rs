//! D-Bus server and client helpers for `dev.alderlinux.Update1` on the system bus.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use alder_update_core::Loaded;
use gio::{Cancellable, DBusCallFlags, DBusConnection, DBusMethodInvocation, RegistrationId};
use glib::prelude::ToVariant;
use tauten::cap::MonotonicClock;

use crate::bootc::{BootcDeployments, SystemRunner};
use crate::conditions::DbusConditions;
use crate::polkit::{Caller, PolkitAuthority};
use crate::record_tree::open_record_file;
use crate::service::{ServiceBackend, ServiceError, StatusSummary, UpdateService};
use crate::{BUS_NAME, ERROR_PREFIX, INTERFACE, OBJECT_PATH};

/// Introspection XML for `dev.alderlinux.Update1`.
pub const XML: &str = r#"<node>
  <interface name="dev.alderlinux.Update1">
    <method name="Status">
      <arg type="s" name="status_json" direction="out"/>
    </method>
    <method name="CheckNow">
      <arg type="s" name="status_json" direction="out"/>
    </method>
    <method name="Stage">
      <arg type="s" name="status_json" direction="out"/>
    </method>
    <method name="Rollback">
      <arg type="s" name="status_json" direction="out"/>
    </method>
    <method name="CancelRollback">
      <arg type="s" name="status_json" direction="out"/>
    </method>
    <signal name="Changed">
      <arg type="s" name="status_json"/>
    </signal>
  </interface>
</node>"#;

/// Idle duration after which the system daemon exits cleanly (re-activated by D-Bus on demand).
pub const DEFAULT_IDLE_EXIT: Duration = Duration::from_secs(60);

/// Timeout for read-only `Status` calls.
const STATUS_TIMEOUT_MS: i32 = 15_000;
/// Timeout for `CheckNow` / `Stage` calls (downloads may take tens of minutes).
const CHECK_TIMEOUT_MS: i32 = 3_600_000;

/// Guard keeping the D-Bus object exported until dropped.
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

fn return_error(inv: DBusMethodInvocation, err: &ServiceError) {
    let (kind, message) = match err {
        ServiceError::NotAuthorized => ("NotAuthorized", err.to_string()),
        ServiceError::ConditionsNotMet(_) => ("ConditionsNotMet", err.to_string()),
        ServiceError::NoRollback => ("NoRollback", err.to_string()),
        ServiceError::Failed(_) => ("Failed", err.to_string()),
    };
    inv.return_dbus_error(&format!("{ERROR_PREFIX}{kind}"), &message);
}

fn caller_of(connection: &DBusConnection, sender: Option<&str>) -> Option<Caller> {
    let name = sender?;
    let uid = connection
        .call_sync(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "GetConnectionUnixUser",
            Some(&(name,).to_variant()),
            None,
            DBusCallFlags::NONE,
            5_000,
            Cancellable::NONE,
        )
        .ok()
        .and_then(|reply| reply.child_value(0).get::<u32>());
    Some(Caller {
        bus_name: name.to_owned(),
        uid,
    })
}

fn emit_changed(connection: &DBusConnection, status_json: &str) {
    if let Err(e) = connection.emit_signal(
        None,
        OBJECT_PATH,
        INTERFACE,
        "Changed",
        Some(&(status_json,).to_variant()),
    ) {
        tracing::warn!(error = %e, "could not emit dev.alderlinux.Update1.Changed");
    }
}

/// Exports `backend` at [`OBJECT_PATH`] on `connection`.
///
/// # Errors
///
/// Returns a [`glib::Error`] if the XML fails to parse or object registration fails.
pub fn serve(
    connection: &DBusConnection,
    backend: Rc<RefCell<dyn ServiceBackend>>,
    busy: Option<Rc<dyn Fn(bool)>>,
) -> Result<Served, glib::Error> {
    let node = gio::DBusNodeInfo::for_xml(XML)?;
    let iface = node
        .lookup_interface(INTERFACE)
        .ok_or_else(|| glib::Error::new(gio::IOErrorEnum::Failed, "interface missing"))?;
    let id = connection
        .register_object(OBJECT_PATH, &iface)
        .method_call(move |conn, sender, _path, _iface, method, _params, inv| {
            if let Some(b) = &busy {
                b(true);
            }
            handle_method(&conn, &backend, sender, method, inv);
            if let Some(b) = &busy {
                b(false);
            }
        })
        .build()?;
    Ok(Served {
        connection: connection.clone(),
        id: Some(id),
    })
}

fn handle_method(
    conn: &DBusConnection,
    backend: &Rc<RefCell<dyn ServiceBackend>>,
    sender: Option<&str>,
    method: &str,
    inv: DBusMethodInvocation,
) {
    let result = match method {
        "Status" => backend.borrow_mut().status(),
        "CheckNow" | "Stage" | "Rollback" | "CancelRollback" => {
            let Some(caller) = caller_of(conn, sender) else {
                return_error(
                    inv,
                    &ServiceError::Failed("could not identify D-Bus caller".to_owned()),
                );
                return;
            };
            match method {
                "CheckNow" => backend.borrow_mut().check_now(&caller),
                "Stage" => backend.borrow_mut().stage(&caller),
                "Rollback" => backend.borrow_mut().rollback(&caller),
                "CancelRollback" => backend.borrow_mut().cancel_rollback(&caller),
                _ => unreachable!(),
            }
        }
        other => {
            inv.return_dbus_error("org.freedesktop.DBus.Error.UnknownMethod", other);
            return;
        }
    };
    match result {
        Ok((summary, changed)) => match summary.to_json() {
            Ok(json) => {
                inv.return_value(Some(&(json.as_str(),).to_variant()));
                if changed {
                    emit_changed(conn, &json);
                }
            }
            Err(e) => return_error(inv, &ServiceError::Failed(e.to_string())),
        },
        Err(err) => return_error(inv, &err),
    }
}

/// Calls `dev.alderlinux.Update1.Status()` over `connection`.
///
/// # Errors
///
/// Returns a human-readable error string if the D-Bus call or JSON decoding fails.
pub fn call_status(connection: &DBusConnection) -> Result<StatusSummary, String> {
    let reply = connection
        .call_sync(
            Some(BUS_NAME),
            OBJECT_PATH,
            INTERFACE,
            "Status",
            None,
            None,
            DBusCallFlags::NONE,
            STATUS_TIMEOUT_MS,
            Cancellable::NONE,
        )
        .map_err(|e| format!("Status call failed: {e}"))?;
    let json = reply
        .child_value(0)
        .get::<String>()
        .ok_or_else(|| "unexpected Status reply signature".to_owned())?;
    StatusSummary::from_json(&json).map_err(|e| format!("invalid Status JSON: {e}"))
}

/// Calls `dev.alderlinux.Update1.CheckNow()` over `connection` (used by `alder-updated --tick`).
///
/// # Errors
///
/// Returns a human-readable error string if the D-Bus call or JSON decoding fails.
pub fn call_check_now(connection: &DBusConnection) -> Result<StatusSummary, String> {
    let reply = connection
        .call_sync(
            Some(BUS_NAME),
            OBJECT_PATH,
            INTERFACE,
            "CheckNow",
            None,
            None,
            DBusCallFlags::NONE,
            CHECK_TIMEOUT_MS,
            Cancellable::NONE,
        )
        .map_err(|e| format!("CheckNow call failed: {e}"))?;
    let json = reply
        .child_value(0)
        .get::<String>()
        .ok_or_else(|| "unexpected CheckNow reply signature".to_owned())?;
    StatusSummary::from_json(&json).map_err(|e| format!("invalid CheckNow JSON: {e}"))
}

/// Runs the `alder-updated` system D-Bus daemon until lost or idle-exit.
#[must_use]
pub fn run_daemon(
    record_path: &Path,
    idle_exit: Option<Duration>,
    clock: MonotonicClock,
) -> glib::ExitCode {
    let system = match gio::bus_get_sync(gio::BusType::System, Cancellable::NONE) {
        Ok(c) => c,
        Err(e) => {
            tracing::error!(error = %e, "no system bus");
            return glib::ExitCode::FAILURE;
        }
    };
    let record_file = match open_record_file(record_path) {
        Ok(f) => f,
        Err(e) => {
            tracing::error!(path = %record_path.display(), error = %e, "cannot open record file");
            return glib::ExitCode::FAILURE;
        }
    };
    let (service, loaded) = match UpdateService::start(
        BootcDeployments::new(SystemRunner),
        record_file,
        DbusConditions::new(system.clone()),
        PolkitAuthority::new(system),
    ) {
        Ok(ok) => ok,
        Err(e) => {
            tracing::error!(error = %e, "cannot start update service");
            return glib::ExitCode::FAILURE;
        }
    };
    match loaded {
        Loaded::Absent => tracing::info!("starting with fresh update record"),
        Loaded::Read => tracing::info!("loaded update record"),
        Loaded::Newer(v) => tracing::warn!(version = v, "loaded newer update record version"),
        Loaded::Damaged(why) => tracing::warn!(reason = why, "damaged update record; reset"),
    }

    let backend: Rc<RefCell<dyn ServiceBackend>> = Rc::new(RefCell::new(service));
    let main_loop = glib::MainLoop::new(None, false);
    let last = Rc::new(Cell::new(clock.now()));
    let depth = Rc::new(Cell::new(0u32));
    let busy: Rc<dyn Fn(bool)> = {
        let (last, depth) = (Rc::clone(&last), Rc::clone(&depth));
        Rc::new(move |on| {
            depth.set(if on {
                depth.get().saturating_add(1)
            } else {
                depth.get().saturating_sub(1)
            });
            last.set(clock.now());
        })
    };

    let served = RefCell::new(None);
    let lost_loop = main_loop.clone();
    gio::bus_own_name(
        gio::BusType::System,
        BUS_NAME,
        gio::BusNameOwnerFlags::NONE,
        move |conn, _| match serve(&conn, Rc::clone(&backend), Some(Rc::clone(&busy))) {
            Ok(s) => *served.borrow_mut() = Some(s),
            Err(e) => {
                tracing::error!(error = %e, "cannot export dev.alderlinux.Update1");
                std::process::exit(1);
            }
        },
        |_, name| tracing::info!(name, "owns bus name"),
        move |_, name| {
            tracing::error!(name, "lost bus name; exiting");
            lost_loop.quit();
        },
    );

    if let Some(timeout) = idle_exit {
        let quit = main_loop.clone();
        glib::timeout_add_seconds_local(5, move || {
            if depth.get() == 0 && clock.elapsed_since(last.get()) > timeout {
                tracing::info!("idle timeout reached; exiting cleanly");
                quit.quit();
                return glib::ControlFlow::Break;
            }
            glib::ControlFlow::Continue
        });
    }

    main_loop.run();
    glib::ExitCode::SUCCESS
}
