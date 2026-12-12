use std::rc::Rc;

use alder_backup::BackupError;
use alder_backup::port::{Backup, Subscription};
use alder_backup::wire;
use gio::{DBusConnection, DBusMethodInvocation, RegistrationId};
use glib::prelude::ToVariant;

use crate::{ERROR_NAME, INTERFACE, OBJECT_PATH, XML};

/// Keeps the export alive. Dropping it removes the object and ends the watch.
pub struct Served {
    connection: DBusConnection,
    id: Option<RegistrationId>,
    _watch: Subscription,
}

impl Drop for Served {
    fn drop(&mut self) {
        if let Some(id) = self.id.take() {
            self.connection.unregister_object(id).unwrap_or_default();
        }
    }
}

fn answer(inv: DBusMethodInvocation, r: Result<Option<String>, BackupError>) {
    match r {
        Ok(Some(text)) => inv.return_value(Some(&(text,).to_variant())),
        Ok(None) => inv.return_value(None),
        Err(e) => inv.return_dbus_error(ERROR_NAME, &wire::error_text(&e)),
    }
}

fn invalid() -> BackupError {
    BackupError::Unavailable
}

/// Exports any implementation of the port at [`OBJECT_PATH`] on `connection`, and announces its
/// changes as `Changed`. Call it on the thread whose main loop serves the connection.
pub fn serve(connection: &DBusConnection, backend: Rc<dyn Backup>) -> Result<Served, glib::Error> {
    let node = gio::DBusNodeInfo::for_xml(XML)?;
    let iface = node
        .lookup_interface(INTERFACE)
        .ok_or_else(|| glib::Error::new(gio::IOErrorEnum::Failed, "interface missing"))?;
    let b = Rc::clone(&backend);
    let id = connection
        .register_object(OBJECT_PATH, &iface)
        .method_call(move |_c, _sender, _path, _i, method, params, inv| {
            let text = |i: usize| params.child_value(i).get::<String>().ok_or_else(invalid);
            let number = |i: usize| params.child_value(i).get::<u64>().ok_or_else(invalid);
            let result = match method {
                "Settings" => b.settings().map(|s| Some(wire::settings_text(&s))),
                "SetSettings" => text(0)
                    .and_then(|t| wire::settings_from(&t).ok().ok_or_else(invalid))
                    .and_then(|s| b.set_settings(s))
                    .map(|()| None),
                "Check" => text(0)
                    .and_then(|t| wire::location_from(&t).ok().ok_or_else(invalid))
                    .and_then(|l| b.check(&l))
                    .map(|s| Some(wire::suitability_text(&s))),
                "Status" => b.status().map(|s| Some(wire::status_text(&s))),
                "BackUpNow" => b.back_up_now().map(|()| None),
                "Cancel" => b.cancel().map(|()| None),
                "Find" => text(0)
                    .and_then(|t| wire::location_from(&t).ok().ok_or_else(invalid))
                    .and_then(|l| b.find(&l))
                    .map(|f| Some(wire::found_text(&f))),
                "PreviewRestore" => number(0)
                    .and_then(|i| b.preview_restore(alder_backup::BackupId::new(i)))
                    .map(|p| Some(wire::preview_text(&p))),
                "Restore" => number(0)
                    .and_then(|i| {
                        let choice =
                            text(1).and_then(|t| wire::choice_from(&t).ok().ok_or_else(invalid))?;
                        b.restore(alder_backup::BackupId::new(i), choice)
                    })
                    .map(|()| None),
                _ => Err(BackupError::Unavailable),
            };
            answer(inv, result);
        })
        .build()?;
    let conn = connection.clone();
    let watch = backend.watch(Box::new(move |change| {
        conn.emit_signal(
            None,
            OBJECT_PATH,
            INTERFACE,
            "Changed",
            Some(&(wire::change_text(change),).to_variant()),
        )
        .unwrap_or_default();
    }));
    Ok(Served {
        connection: connection.clone(),
        id: Some(id),
        _watch: watch,
    })
}
