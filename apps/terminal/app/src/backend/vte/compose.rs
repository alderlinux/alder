//! Dead keys and the compose key in the grid (#1472). Remove this when plasma-keyboard composes in
//! terminals: docs/kwin-findings.md, "Dead keys and compose".
//!
//! Since GTK 4.20 the Wayland input method leaves composing to the compositor's input method, and
//! plasma-keyboard passes every key through untouched where the field says it is a terminal, which
//! VTE does. So a key that starts a sequence, and the keys that finish it, go to GTK's own composer
//! here before VTE sees them. An input method that composes itself never lets those keys arrive.

use libadwaita::gtk::{self, gdk, glib, prelude::*};
use vte4::{Terminal, prelude::*};

/// Whether this key press opens a compose sequence.
fn starts(key: gdk::Key, state: gdk::ModifierType) -> bool {
    use gdk::ModifierType as M;
    // X11's dead keys are one block of keysyms, dead_grave to the last of the Greek ones.
    const DEAD: std::ops::RangeInclusive<u32> = 0xfe50..=0xfe93;
    !state.intersects(M::CONTROL_MASK | M::ALT_MASK | M::SUPER_MASK)
        && (key == gdk::Key::Multi_key || DEAD.contains(&glib::translate::IntoGlib::into_glib(key)))
}

pub(super) fn attach(terminal: &Terminal) {
    let composer = gtk::IMContextSimple::new();
    composer.set_client_widget(Some(terminal));
    let weak = terminal.downgrade();
    composer.connect_commit(move |_, text| {
        if let Some(terminal) = weak.upgrade()
            && terminal.is_input_enabled()
        {
            terminal.feed_child(text.as_bytes());
        }
    });
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let context = composer.clone();
    keys.connect_key_pressed(move |keys, key, _, state| {
        let composing = !context.preedit_string().0.is_empty();
        match keys.current_event() {
            Some(event) if composing || starts(key, state) => {
                if context.filter_keypress(&event) {
                    glib::Propagation::Stop
                } else {
                    glib::Propagation::Proceed
                }
            }
            _ => glib::Propagation::Proceed,
        }
    });
    terminal.add_controller(keys);
    let focus = gtk::EventControllerFocus::new();
    focus.connect_leave(move |_| composer.reset());
    terminal.add_controller(focus);
}

#[cfg(test)]
mod tests {
    use super::starts;
    use libadwaita::gtk::gdk::{Key, ModifierType as M};

    #[test]
    fn only_dead_keys_and_compose_start_a_sequence() {
        for key in [
            Key::dead_grave,
            Key::dead_acute,
            Key::dead_tilde,
            Key::Multi_key,
        ] {
            assert!(starts(key, M::empty()));
            assert!(starts(key, M::SHIFT_MASK));
            for held in [M::CONTROL_MASK, M::ALT_MASK, M::SUPER_MASK] {
                assert!(!starts(key, held));
            }
        }
        for key in [
            Key::e,
            Key::apostrophe,
            Key::Return,
            Key::Shift_L,
            Key::ISO_Level3_Shift,
        ] {
            assert!(!starts(key, M::empty()));
        }
    }
}
