//! The bar's pins: read from `desk.toml` (`[taskbar] pins`) through `alder-config`, followed while
//! the bar runs, and edited by the "Pin to taskbar" menu, which writes the same file.
//!
//! `$ALDER_PINS` overrides the file for tests and fixtures; with it set the bar neither follows
//! the file nor offers the menu.

use alder_config::areas::desk;
use alder_config::{ConfigStore, StoreError, Value};
use alder_config_gio::Followed;
use alder_shell_model::AppId;
use alder_shell_model::desk::{managed_notice, pinned, pins, pins_override, unpinned};
use gtk::prelude::*;
use gtk4 as gtk;

use crate::{Shared, bar, launch};

/// Reads the pins now and follows the file. Keep the result for as long as the bar runs.
pub fn follow(shared: &Shared) -> Option<Followed> {
    let fixed = pins_override(std::env::var("ALDER_PINS").ok().as_deref());
    let store = shared.borrow().store.clone();
    if let Some(list) = fixed {
        let mut a = shared.borrow_mut();
        a.pins = launch::installed(&list);
        a.configured = list;
        a.pins_fixed = true;
        return None;
    }
    let (config, _diagnostics) = store.get(&desk::SCHEMA);
    set(shared, pins(&config));
    let s = shared.clone();
    Some(store.follow(&desk::SCHEMA, move |update| {
        set(&s, pins(&update.config));
        bar::refresh(&s);
    }))
}

fn set(shared: &Shared, configured: Vec<String>) {
    let mut a = shared.borrow_mut();
    a.pins = launch::installed(&configured);
    a.configured = configured;
}

/// The right-click menu of `app`'s icon: pin it or take it off, writing `desk.toml`.
pub fn menu(shared: &Shared, app: &AppId, button: &gtk::Button) {
    let (configured, fixed) = {
        let a = shared.borrow();
        (a.configured.clone(), a.pins_fixed)
    };
    if fixed {
        return;
    }
    let is_pinned = configured.iter().any(|p| p == app.as_str());
    let popover = gtk::Popover::new();
    popover.set_parent(button);
    popover.add_css_class("task-menu");
    let item = gtk::Button::with_label(if is_pinned {
        "Unpin from taskbar"
    } else {
        "Pin to taskbar"
    });
    item.add_css_class("flat");
    let (s, name, pop) = (shared.clone(), app.as_str().to_owned(), popover.clone());
    item.connect_clicked(move |b| {
        let next = if is_pinned {
            unpinned(&s.borrow().configured, &name)
        } else {
            pinned(&s.borrow().configured, &name)
        };
        let store = s.borrow().store.clone();
        let value = Value::List(next.into_iter().map(Value::Text).collect());
        match store.set(&desk::SCHEMA, &desk::PINS, value) {
            Ok(_) => pop.popdown(),
            Err(e) => {
                tracing::warn!("pin: {e:?}");
                // The menu item stays, and says why nothing happened.
                b.set_label(&refusal(&e));
                b.set_sensitive(false);
            }
        }
    });
    popover.set_child(Some(&item));
    popover.connect_closed(|p| {
        let p = p.clone();
        gtk::glib::idle_add_local_once(move || p.unparent());
    });
    popover.popup();
}

/// What the menu says when the write was refused.
fn refusal(e: &StoreError) -> String {
    match e {
        StoreError::Managed { link, target } => {
            managed_notice(&link.to_string(), &target.to_string())
        }
        StoreError::Unwritable(path) => format!("{path} cannot be written. Nothing was changed."),
        StoreError::Edit(_) => "desk.toml has a mistake in it; fix it first.".to_owned(),
        StoreError::Io(why) => format!("Could not write desk.toml: {why}"),
    }
}
