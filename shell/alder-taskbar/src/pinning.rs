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

/// Whether the pins come from `$ALDER_PINS`, so the menu cannot change them.
pub fn fixed(shared: &Shared) -> bool {
    shared.borrow().pins_fixed
}

/// Whether `app` is in the configured pins.
pub fn is_pinned(shared: &Shared, app: &AppId) -> bool {
    shared.borrow().configured.iter().any(|p| p == app.as_str())
}

/// Pins `app`, or unpins it, writing `desk.toml`. On a refusal the button says why.
pub fn toggle(shared: &Shared, app: &AppId, was_pinned: bool, b: &gtk::Button, pop: &gtk::Popover) {
    let name = app.as_str();
    let next = if was_pinned {
        unpinned(&shared.borrow().configured, name)
    } else {
        pinned(&shared.borrow().configured, name)
    };
    let store = shared.borrow().store.clone();
    let value = Value::List(next.into_iter().map(Value::Text).collect());
    match store.set(&desk::SCHEMA, &desk::PINS, value) {
        Ok(_) => pop.popdown(),
        Err(e) => {
            tracing::warn!("pin: {e:?}");
            // The row stays, and says why nothing happened.
            b.set_label(&refusal(&e));
            b.set_sensitive(false);
        }
    }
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
