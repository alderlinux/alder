//! `alder-quick-settings`: the panel above the status group (`m1-3-quick-settings.png`).
//!
//! A resident service `dev.alderlinux.QuickSettings`, like the launcher: the action `toggle` opens and
//! closes the panel, the read-only `mode` state ("hidden" or "open") lets the taskbar show the
//! status group pressed. What the tiles say is `alder_shell_model::quick`; the readings come from
//! `alder-system`. With `ALDER_QS_FIXTURE=1` (and only in a binary built with the `fixture` feature, never in the image) the panel shows the mockup's state instead of the
//! machine's, for design-parity screenshots on a machine without Wi-Fi or a battery.

mod session;
mod ui;

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};
use gtk4 as gtk;

pub(crate) const APP_ID: &str = "dev.alderlinux.QuickSettings";

fn main() -> glib::ExitCode {
    // Logging comes first, so everything after it can be diagnosed. It fails only if a logger is
    // already installed, which a fresh process cannot have.
    let _sink = alder_log::init(&alder_domain::AppId::new(APP_ID));
    let app = gtk::Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::IS_SERVICE)
        .build();
    let panel: Rc<RefCell<Option<Rc<ui::Panel>>>> = Rc::default();
    let p = panel.clone();
    app.connect_startup(move |app| {
        alder_ui::install_stylesheet(alder_ui::blur_enabled());
        std::mem::forget(app.hold());
        let panel = ui::Panel::new(app);
        let toggle = gio::SimpleAction::new("toggle", None);
        let pn = panel.clone();
        toggle.connect_activate(move |_, _| pn.toggle());
        app.add_action(&toggle);
        app.add_action(panel.mode_action());
        *p.borrow_mut() = Some(panel);
    });
    app.connect_activate(move |_| {
        let panel = panel.borrow();
        if let Some(p) = panel.as_ref() {
            p.toggle();
        }
    });
    app.run()
}
