//! History on disk, so killing the presenter (or logging out) does not lose it. One GVariant file
//! in the user's state directory, written after every change and read once at start. The model
//! decides what history is; this only moves it. Toasts that are still on screen or waiting are not
//! saved: they are the bus's to re-send, and a restart is allowed to drop them.

use std::collections::HashMap;
use std::path::PathBuf;

use alder_shell_model::AppId;
use alder_shell_model::notify::{Incoming, NotificationId, Notifications, Urgency};
use gtk::glib;
use gtk::prelude::*;
use gtk4 as gtk;

type Row = (
    u32,
    String,
    String,
    String,
    String,
    String,
    Vec<(String, String)>,
    u8,
    i64,
    bool,
);
type File = (bool, Vec<Row>);

fn path() -> PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("alder").join("notifications.gv")
}

fn urgency_byte(u: Urgency) -> u8 {
    match u {
        Urgency::Low => 0,
        Urgency::Normal => 1,
        Urgency::Critical => 2,
    }
}

/// Write do-not-disturb and the history (oldest first, each with the wall-clock second it arrived).
pub fn save(model: &Notifications, times: &HashMap<u32, i64>) {
    let rows: Vec<Row> = model
        .history()
        .into_iter()
        .rev()
        .map(|n| {
            (
                n.id.get(),
                n.app_name.clone(),
                n.desktop_entry
                    .as_ref()
                    .map(ToString::to_string)
                    .unwrap_or_default(),
                n.icon.clone(),
                n.summary.clone(),
                n.body.clone(),
                n.actions.clone(),
                urgency_byte(n.urgency),
                times.get(&n.id.get()).copied().unwrap_or(0),
                model.is_unread(n.id),
            )
        })
        .collect();
    let file: File = (model.do_not_disturb(), rows);
    let p = path();
    if let Some(dir) = p.parent() {
        if let Err(e) = std::fs::create_dir_all(dir) {
            tracing::warn!(dir = %dir.display(), error = %e, "could not create the history directory");
        }
    }
    let bytes = file.to_variant().data_as_bytes();
    if let Err(e) = glib::file_set_contents(&p, &bytes) {
        tracing::warn!(file = %p.display(), error = %e, "could not save the history");
    }
}

/// Read what [`save`] wrote into an empty model. A missing or damaged file is an empty history.
pub fn load(model: &mut Notifications, times: &mut HashMap<u32, i64>) {
    let Ok(bytes) = std::fs::read(path()) else {
        return;
    };
    let ty = File::static_variant_type();
    let v = glib::Variant::from_bytes_with_type(&glib::Bytes::from_owned(bytes), &ty);
    let Some((dnd, rows)) = v.get::<File>() else {
        tracing::warn!("the saved history is unreadable; starting empty");
        return;
    };
    model.set_do_not_disturb(dnd);
    let saved = rows
        .into_iter()
        .filter_map(
            |(id, app_name, entry, icon, summary, body, actions, urgency, at, unread)| {
                let id = NotificationId::new(id)?;
                times.insert(id.get(), at);
                Some((
                    id,
                    Incoming {
                        app_name,
                        desktop_entry: AppId::parse(&entry),
                        replaces: None,
                        icon,
                        summary,
                        body,
                        actions,
                        urgency: Urgency::from_hint(urgency),
                        timeout: None,
                    },
                    unread,
                ))
            },
        )
        .collect();
    model.restore_history(saved);
}
