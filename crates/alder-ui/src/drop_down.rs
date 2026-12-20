//! A surface that drops from the top edge of the focused screen over every window, and the
//! global shortcut that calls it: what the Terminal's quick terminal needs (#376).
//!
//! The shortcut is KWin's, registered with `org.kde.kglobalaccel` exactly as the launcher's Super
//! key is (`docs/kwin-findings.md`). Nothing here grabs a key itself.

use gtk4 as gtk;
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::rc::Rc;

/// Make `window` a layer surface on the overlay layer, hung from the top edge, holding the
/// keyboard exclusively (see [`set_keyboard_exclusive`]). Call before the window is shown.
pub fn drop_down_surface(window: &gtk::Window, namespace: &str) {
    window.init_layer_shell();
    window.set_namespace(Some(namespace));
    window.set_layer(Layer::Overlay);
    window.set_keyboard_mode(KeyboardMode::Exclusive);
    set_expanded(window, false);
}

/// Fill the whole screen (`true`) or hang from the top edge at the window's own size.
pub fn set_expanded(window: &gtk::Window, expanded: bool) {
    for edge in [Edge::Left, Edge::Right, Edge::Bottom] {
        window.set_anchor(edge, expanded);
    }
    window.set_anchor(Edge::Top, true);
}

/// Whether the surface holds the keyboard exclusively (`true`: what is typed goes to it until it
/// is hidden) or only while it is clicked, so another window can take it (`false`).
pub fn set_keyboard_exclusive(window: &gtk::Window, exclusive: bool) {
    window.set_keyboard_mode(if exclusive {
        KeyboardMode::Exclusive
    } else {
        KeyboardMode::OnDemand
    });
}

/// `Qt::Key_F12`.
pub const KEY_F12: i32 = 0x0100_003b;

/// A global shortcut in KWin's own `kglobalaccel`.
#[derive(Clone, Copy, Debug)]
pub struct Shortcut {
    /// The component's unique name; KWin sends the key on `/component/<name>`, `-` as `_`.
    pub component: &'static str,
    /// The action's unique name within the component.
    pub action: &'static str,
    /// What the component is called in KDE's shortcut settings.
    pub component_title: &'static str,
    /// What the action is called there.
    pub action_title: &'static str,
    /// A Qt key code, with its modifiers.
    pub key: i32,
}

const SET_PRESENT_NO_AUTOLOAD: u32 = 2 | 4;

fn call(conn: &gio::DBusConnection, method: &str, args: glib::Variant) -> Result<(), glib::Error> {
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
    .map(drop)
}

/// The object path KWin sends a component's keys on.
pub fn component_path(component: &str) -> String {
    let name: String = component
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    format!("/component/{name}")
}

/// Register `shortcut` with KWin whenever KWin's service is on the bus (it may appear after this
/// process starts, and a restarted KWin forgets nothing it has stored but needs asking again),
/// and call `pressed` for each press. Failures are logged: without KWin there is no shortcut and
/// the app's own action still works.
pub fn watch(conn: &gio::DBusConnection, shortcut: Shortcut, pressed: Rc<dyn Fn()>) {
    let signal = conn.subscribe_to_signal(
        Some("org.kde.kglobalaccel"),
        Some("org.kde.kglobalaccel.Component"),
        Some("globalShortcutPressed"),
        Some(&component_path(shortcut.component)),
        None,
        gio::DBusSignalFlags::NONE,
        move |_| pressed(),
    );
    // Held for the life of the process.
    std::mem::forget(signal);
    // Not unwatched on drop: it lives as long as the process.
    let _watch = gio::bus_watch_name_on_connection(
        conn,
        "org.kde.kglobalaccel",
        gio::BusNameWatcherFlags::NONE,
        move |conn, _, _| {
            let ids = vec![
                shortcut.component,
                shortcut.action,
                shortcut.component_title,
                shortcut.action_title,
            ];
            if let Err(error) = call(&conn, "doRegister", (ids.clone(),).to_variant()) {
                tracing::warn!(%error, "kglobalaccel doRegister");
                return;
            }
            // `a(ai)`: a list of sequences, each a struct holding an array of up to four key codes.
            let keys: Vec<(Vec<i32>,)> = vec![(vec![shortcut.key, 0, 0, 0],)];
            if let Err(error) = call(
                &conn,
                "setShortcutKeys",
                (ids, keys, SET_PRESENT_NO_AUTOLOAD).to_variant(),
            ) {
                tracing::warn!(%error, "kglobalaccel setShortcutKeys");
            }
        },
        |_, _| {},
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_component_path_is_a_valid_object_path() {
        assert_eq!(
            component_path("alder-terminal"),
            "/component/alder_terminal"
        );
        assert_eq!(component_path("a.b c"), "/component/a_b_c");
    }
}
