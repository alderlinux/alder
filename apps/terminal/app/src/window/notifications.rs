//! Targets are opaque and valid only while their original pane exists. Never
//! include a command, terminal-supplied title or output in a desktop message.
use super::{Window, dispatch};
use alder_domain::{
    quantity::{Form, duration},
    units::Millis,
};
use alder_terminal_model::{Event, PaneId};
use libadwaita::{Application, gio, glib, prelude::*};
use std::{cell::RefCell, collections::BTreeMap, rc::Weak, time::Duration};

pub(super) struct Notices {
    app: glib::WeakRef<Application>,
    targets: RefCell<BTreeMap<PaneId, String>>,
}

pub(crate) fn time(d: Duration, form: Form) -> String {
    duration(
        Millis(u64::try_from(d.as_millis()).unwrap_or(u64::MAX)),
        form,
    )
    .to_string()
}

impl Notices {
    pub fn new(app: &Application, driver: Weak<RefCell<Window>>) -> Self {
        for (name, show) in [("show-command", true), ("dismiss-command", false)] {
            let action = gio::SimpleAction::new(name, Some(&String::static_variant_type()));
            let weak = driver.clone();
            action.connect_activate(move |_, target| {
                let (Some(driver), Some(key)) =
                    (weak.upgrade(), target.and_then(glib::Variant::str))
                else {
                    return;
                };
                let pane = driver.borrow().notices.take(key);
                if show && let Some(id) = pane {
                    dispatch(&driver, Event::FocusPane(id));
                    let window = driver.borrow().window.upgrade();
                    if let Some(window) = window {
                        window.present();
                    }
                }
            });
            app.add_action(&action);
        }
        Self {
            app: app.downgrade(),
            targets: RefCell::default(),
        }
    }

    pub fn send(&self, id: PaneId, elapsed: Duration) {
        let Some(app) = self.app.upgrade() else {
            return;
        };
        if app.flags().contains(gio::ApplicationFlags::NON_UNIQUE)
            || app.dbus_connection().is_none()
        {
            return;
        }
        let key = glib::uuid_string_random().to_string();
        let old = self.targets.borrow_mut().insert(id, key.clone());
        if let Some(old) = old {
            app.withdraw_notification(&old);
        }
        let note = gio::Notification::new("Command finished");
        note.set_body(Some(&format!(
            "A command in a hidden tab took {}.",
            time(elapsed, Form::Prose)
        )));
        let target = key.to_variant();
        note.set_default_action_and_target_value("app.show-command", Some(&target));
        note.add_button_with_target_value("Show tab", "app.show-command", Some(&target));
        note.add_button_with_target_value("Dismiss", "app.dismiss-command", Some(&target));
        app.send_notification(Some(&key), &note);
    }

    fn take(&self, key: &str) -> Option<PaneId> {
        let id = self
            .targets
            .borrow()
            .iter()
            .find_map(|(id, k)| (key == k).then_some(*id))?;
        self.retain(|i| i != id);
        Some(id)
    }

    pub fn retain(&self, live: impl Fn(PaneId) -> bool) {
        self.targets.borrow_mut().retain(|id, key| {
            let keep = live(*id);
            if !keep && let Some(app) = self.app.upgrade() {
                app.withdraw_notification(key);
            }
            keep
        });
    }
}

impl Drop for Notices {
    fn drop(&mut self) {
        self.retain(|_| false);
    }
}
