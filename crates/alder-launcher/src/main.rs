//! `alder-launcher`: the centred launcher (`m1-2-launcher.png`) and the full-screen app grid
//! (`04b-launcher-fullscreen.png`).
//!
//! One resident process, started on first use through D-Bus activation. It owns `dev.alderlinux.Launcher`:
//! the actions `toggle-search` and `toggle-grid` (the taskbar's mark and grid button call them), a
//! read-only `mode` state they follow to show a pressed button, and `dev.alderlinux.Launcher1` with
//! `Toggle()` and `ToggleGrid()` for scripts; Super is a KWin global shortcut (see
//! [`register_global_shortcut`]).
//!
//! What a query finds is `alder_shell_model::launcher`. This crate collects entries, draws the
//! answer and carries out the choice.

mod groves;
mod sources;
mod ui;

use std::cell::RefCell;
use std::rc::Rc;

use alder_shell_model::launcher::Surface;
use gtk::prelude::*;
use gtk::{gio, glib};
use gtk4 as gtk;

pub(crate) const APP_ID: &str = "dev.alderlinux.Launcher";
const SHORTCUT_PATH: &str = "/dev/alderlinux/Launcher/Shortcut";
const SHORTCUT_XML: &str = r#"
<node>
  <interface name="dev.alderlinux.Launcher1">
    <method name="Toggle"/>
    <method name="ToggleGrid"/>
  </interface>
</node>"#;

fn register_shortcut(app: &gtk::Application, ui: &Rc<ui::Launcher>) {
    let Some(conn) = app.dbus_connection() else {
        tracing::warn!("no session bus; the Super shortcut is unavailable");
        return;
    };
    let Ok(node) = gio::DBusNodeInfo::for_xml(SHORTCUT_XML) else {
        return;
    };
    let Some(iface) = node.lookup_interface("dev.alderlinux.Launcher1") else {
        return;
    };
    let ui = ui.clone();
    let reg = conn
        .register_object(SHORTCUT_PATH, &iface)
        .method_call(move |_, _, _, _, method, _, inv| {
            match method {
                "Toggle" => ui.toggle(Surface::Search),
                "ToggleGrid" => ui.toggle(Surface::Grid),
                _ => {}
            }
            inv.return_value(None);
        })
        .build();
    if let Err(e) = reg {
        tracing::warn!("register {SHORTCUT_PATH}: {e}");
    }
}

/// Super, pressed and released alone, toggles the launcher. KWin 6.8 has no `kwinrc` key for
/// that (its `ModifierOnlyShortcuts` group is gone; measured in the VM): the key is a global
/// shortcut like any other, registered with KWin's own `org.kde.kglobalaccel`. `Qt::Key_Meta`
/// alone is the sequence "Meta". The component is `alder-launcher`; KWin sends
/// `globalShortcutPressed` on `/component/alder_launcher`.
fn register_global_shortcut(conn: &gio::DBusConnection, ui: &Rc<ui::Launcher>) {
    const KEY_META: i32 = 0x0100_0022;
    const SET_PRESENT_NO_AUTOLOAD: u32 = 2 | 4;
    let action = [
        "alder-launcher",
        "toggle-search",
        "Alder Launcher",
        "Toggle the launcher",
    ];
    let call = |method: &str, args: glib::Variant| {
        conn.call_sync(
            Some("org.kde.kglobalaccel"),
            "/kglobalaccel",
            "org.kde.KGlobalAccel",
            method,
            Some(&args),
            None,
            gio::DBusCallFlags::NONE,
            2000,
            gio::Cancellable::NONE,
        )
    };
    let ids = action.to_vec();
    if let Err(e) = call("doRegister", (ids.clone(),).to_variant()) {
        tracing::warn!("kglobalaccel doRegister: {e}");
        return;
    }
    // `a(ai)`: a list of sequences, each a struct holding an array of up to four key codes.
    let keys: Vec<(Vec<i32>,)> = vec![(vec![KEY_META, 0, 0, 0],)];
    if let Err(e) = call(
        "setShortcutKeys",
        (ids, keys, SET_PRESENT_NO_AUTOLOAD).to_variant(),
    ) {
        tracing::warn!("kglobalaccel setShortcutKeys: {e}");
        return;
    }
    let ui = ui.clone();
    let subscription = conn.subscribe_to_signal(
        Some("org.kde.kglobalaccel"),
        Some("org.kde.kglobalaccel.Component"),
        Some("globalShortcutPressed"),
        Some("/component/alder_launcher"),
        None,
        gio::DBusSignalFlags::NONE,
        move |_| ui.toggle(Surface::Search),
    );
    // Held for the life of the process.
    std::mem::forget(subscription);
    tracing::info!("Super toggles the launcher");
}

fn main() -> glib::ExitCode {
    // Logging comes first, so everything after it can be diagnosed. It fails only if a logger is
    // already installed, which a fresh process cannot have.
    let _sink = alder_log::init(&alder_domain::AppId::new(APP_ID));
    // A service: no window opens at start; `activate` (a second `alder-launcher` run) toggles the panel.
    let app = gtk::Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::IS_SERVICE)
        .build();
    let ui: Rc<RefCell<Option<Rc<ui::Launcher>>>> = Rc::default();

    let u = ui.clone();
    app.connect_startup(move |app| {
        alder_ui::install_stylesheet(alder_ui::blur_enabled());
        // The launcher stays resident, so opening it is instant.
        std::mem::forget(app.hold());
        let l = ui::Launcher::new(app);
        for (name, mode) in [
            ("toggle-search", Surface::Search),
            ("toggle-grid", Surface::Grid),
        ] {
            let act = gio::SimpleAction::new(name, None);
            let l = l.clone();
            act.connect_activate(move |_, _| l.toggle(mode));
            app.add_action(&act);
        }
        app.add_action(l.mode_action());
        register_shortcut(app, &l);
        if let Some(conn) = app.dbus_connection() {
            let l2 = l.clone();
            // KWin owns org.kde.kglobalaccel; it may appear after this service starts.
            let _ = gio::bus_watch_name_on_connection(
                &conn,
                "org.kde.kglobalaccel",
                gio::BusNameWatcherFlags::NONE,
                move |c, _, _| register_global_shortcut(&c, &l2),
                |_, _| {},
            );
        }
        *u.borrow_mut() = Some(l);
    });
    app.connect_activate(move |_| {
        let ui = ui.borrow();
        if let Some(l) = ui.as_ref() {
            l.toggle(Surface::Search);
        }
    });
    app.run()
}
