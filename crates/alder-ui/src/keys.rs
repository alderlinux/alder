//! Single keyboard chord mapper (`gdk::Key` + `gdk::ModifierType` → `alder_command::Chord`)
//! and turnkey Command Palette overlay (`Ctrl+K` / `Ctrl+Shift+P`) shared across Alder apps (#1532).

use std::cell::RefCell;
use std::rc::Rc;

use alder_command::Chord;
use alder_view::{ActionId, Palette};
use gtk4 as gtk;
use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;

use crate::widgets;

/// Translates a GTK key press into an [`alder_command::Chord`], ignoring Caps Lock (`LOCK_MASK`).
/// Returns `None` for modifier-only presses, unsupported modifiers, or unmapped keys.
pub fn to_chord(key: gdk::Key, mods: gdk::ModifierType) -> Option<Chord> {
    use gdk::ModifierType as M;

    // Mask down to the four chord modifiers (ignoring Caps Lock, Num Lock, mouse buttons, etc.).
    let mods = mods & (M::CONTROL_MASK | M::ALT_MASK | M::SHIFT_MASK | M::SUPER_MASK);
    let mut prefix = String::new();
    if mods.contains(M::CONTROL_MASK) {
        prefix.push_str("Ctrl+");
    }
    if mods.contains(M::ALT_MASK) {
        prefix.push_str("Alt+");
    }
    if mods.contains(M::SUPER_MASK) {
        prefix.push_str("Super+");
    }
    if mods.contains(M::SHIFT_MASK) {
        prefix.push_str("Shift+");
    }

    let name: String = match key {
        gdk::Key::Return | gdk::Key::KP_Enter => "Enter".into(),
        gdk::Key::Escape => "Esc".into(),
        gdk::Key::Tab | gdk::Key::ISO_Left_Tab => "Tab".into(),
        gdk::Key::BackSpace => "Backspace".into(),
        gdk::Key::Delete | gdk::Key::KP_Delete => "Delete".into(),
        gdk::Key::space => "Space".into(),
        gdk::Key::Up | gdk::Key::KP_Up => "Up".into(),
        gdk::Key::Down | gdk::Key::KP_Down => "Down".into(),
        gdk::Key::Left | gdk::Key::KP_Left => "Left".into(),
        gdk::Key::Right | gdk::Key::KP_Right => "Right".into(),
        gdk::Key::Page_Up | gdk::Key::KP_Page_Up => "PageUp".into(),
        gdk::Key::Page_Down | gdk::Key::KP_Page_Down => "PageDown".into(),
        gdk::Key::Home | gdk::Key::KP_Home => "Home".into(),
        gdk::Key::End | gdk::Key::KP_End => "End".into(),
        gdk::Key::F1 => "F1".into(),
        gdk::Key::F2 => "F2".into(),
        gdk::Key::F3 => "F3".into(),
        gdk::Key::F4 => "F4".into(),
        gdk::Key::F5 => "F5".into(),
        gdk::Key::F6 => "F6".into(),
        gdk::Key::F7 => "F7".into(),
        gdk::Key::F8 => "F8".into(),
        gdk::Key::F9 => "F9".into(),
        gdk::Key::F10 => "F10".into(),
        gdk::Key::F11 => "F11".into(),
        gdk::Key::F12 => "F12".into(),
        other => {
            let ch = other.to_unicode()?;
            if ch.is_control() {
                return None;
            }
            ch.to_string()
        }
    };
    Chord::parse(&format!("{prefix}{name}")).ok()
}

/// Returns true if `chord` is one of Alder's standard command palette shortcuts (`Ctrl+K` or
/// `Ctrl+Shift+P`).
pub fn is_palette_shortcut(chord: &Chord) -> bool {
    let text = chord.to_string();
    text == "Ctrl+K" || text == "Ctrl+Shift+P"
}

/// Creates a capture-phase [`gtk::EventControllerKey`] that translates key presses through
/// [`to_chord`] and stops propagation when `on_chord` returns `true`.
pub fn capture_controller(on_chord: impl Fn(Chord) -> bool + 'static) -> gtk::EventControllerKey {
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(move |_, key, _, mods| {
        if to_chord(key, mods).is_some_and(&on_chord) {
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    keys
}

/// A reusable overlay host for [`widgets::palette`]: mounts a scrim over a `gtk::Overlay`,
/// closes on scrim click or Escape, and swaps the palette panel in place as the user types.
#[derive(Clone)]
pub struct PaletteHost {
    overlay: gtk::Overlay,
    scrim: Rc<RefCell<Option<gtk::Widget>>>,
}

impl PaletteHost {
    /// Attaches a palette host to `overlay`.
    pub fn new(overlay: gtk::Overlay) -> Self {
        Self {
            overlay,
            scrim: Rc::new(RefCell::new(None)),
        }
    }

    /// Whether the palette is currently shown.
    pub fn is_open(&self) -> bool {
        self.scrim.borrow().is_some()
    }

    /// Hides the palette if it is open.
    pub fn close(&self) {
        let layer = self.scrim.borrow_mut().take();
        if let Some(layer) = layer {
            self.overlay.remove_overlay(&layer);
        }
    }

    /// Shows or refreshes the palette with `view`, invoking `on_query` on search changes,
    /// `on_select` when selection moves, `on_activate` when an entry is chosen, and `on_close`
    /// when dismissed.
    pub fn show(
        &self,
        view: &Palette,
        on_query: impl Fn(&str) + 'static,
        on_select: impl Fn(&ActionId) + 'static,
        on_activate: impl Fn(&ActionId) + 'static,
        on_close: impl Fn() + 'static,
    ) {
        self.close();
        let on_close = Rc::new(on_close);
        let dismiss_from_widget = {
            let host = self.clone();
            let cb = Rc::clone(&on_close);
            move || {
                host.close();
                cb();
            }
        };
        let panel = widgets::palette(view, on_query, on_select, on_activate, dismiss_from_widget);
        panel.set_halign(gtk::Align::Center);
        panel.set_valign(gtk::Align::Start);

        let scrim = gtk::Box::new(gtk::Orientation::Vertical, 0);
        scrim.add_css_class("alder-pal-scrim");
        scrim.set_hexpand(true);
        scrim.set_vexpand(true);
        scrim.append(&panel);

        let click = gtk::GestureClick::new();
        let host = self.clone();
        let cb = Rc::clone(&on_close);
        let panel_ref = panel.clone();
        click.connect_released(move |_, _, x, y| {
            let outside = panel_ref
                .compute_bounds(&scrim_parent(&panel_ref))
                .is_none_or(|b| !b.contains_point(&gtk::graphene::Point::new(x as f32, y as f32)));
            if outside {
                host.close();
                cb();
            }
        });
        scrim.add_controller(click);

        let widget: gtk::Widget = scrim.upcast();
        self.overlay.add_overlay(&widget);
        self.scrim.replace(Some(widget));
    }
}

fn scrim_parent(widget: &gtk::Widget) -> gtk::Widget {
    widget.parent().unwrap_or_else(|| widget.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gdk::{Key, ModifierType as M};

    #[test]
    fn translates_letters_specials_and_function_keys() {
        assert_eq!(
            to_chord(Key::f, M::CONTROL_MASK).map(|c| c.to_string()),
            Some("Ctrl+F".to_owned())
        );
        assert_eq!(
            to_chord(Key::F, M::CONTROL_MASK | M::SHIFT_MASK).map(|c| c.to_string()),
            Some("Ctrl+Shift+F".to_owned())
        );
        assert_eq!(
            to_chord(Key::c, M::CONTROL_MASK | M::SHIFT_MASK | M::LOCK_MASK).map(|c| c.to_string()),
            Some("Ctrl+Shift+C".to_owned())
        );
        assert_eq!(
            to_chord(Key::F11, M::empty()).map(|c| c.to_string()),
            Some("F11".to_owned())
        );
        assert_eq!(
            to_chord(Key::Tab, M::CONTROL_MASK).map(|c| c.to_string()),
            Some("Ctrl+Tab".to_owned())
        );
        assert_eq!(
            to_chord(Key::KP_Enter, M::SHIFT_MASK).map(|c| c.to_string()),
            Some("Shift+Enter".to_owned())
        );
        assert_eq!(
            to_chord(Key::Escape, M::empty()).map(|c| c.to_string()),
            Some("Esc".to_owned())
        );
        assert_eq!(
            to_chord(Key::Left, M::ALT_MASK).map(|c| c.to_string()),
            Some("Alt+Left".to_owned())
        );
        assert_eq!(
            to_chord(Key::Page_Up, M::CONTROL_MASK).map(|c| c.to_string()),
            Some("Ctrl+PageUp".to_owned())
        );
    }

    #[test]
    fn recognizes_standard_palette_shortcuts() {
        assert!(is_palette_shortcut(
            &to_chord(Key::k, M::CONTROL_MASK).unwrap()
        ));
        assert!(is_palette_shortcut(
            &to_chord(Key::P, M::CONTROL_MASK | M::SHIFT_MASK).unwrap()
        ));
        assert!(!is_palette_shortcut(
            &to_chord(Key::p, M::CONTROL_MASK).unwrap()
        ));
    }
}
