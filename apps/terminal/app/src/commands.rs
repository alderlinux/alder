//! Resolve in the capture phase, before the focused grid can consume a Terminal key.
use alder_command::{Chord, Command, CommandError, CommandId, CommandTable, Context, Keymap};
use alder_terminal_model::{Event, Target};
use libadwaita::gtk::{self, gdk, glib, prelude::*};

pub struct Commands {
    keys: Keymap,
    app: Context,
}

impl Commands {
    pub fn new() -> Result<Self, CommandError> {
        let app = Context::new("app")?;
        let mut entries = Vec::new();
        for (id, title, chord) in [
            ("tab.new", "New tab", "Ctrl+Shift+T"),
            ("tab.close", "Close tab", "Ctrl+Shift+W"),
            ("tab.previous", "Previous tab", "Ctrl+PageUp"),
            ("tab.next", "Next tab", "Ctrl+PageDown"),
        ] {
            entries.push(
                Command::new(CommandId::new(id)?, title, app.clone())?
                    .with_chord(Chord::parse(chord)?),
            );
        }
        let table = CommandTable::new(super::APP_ID, entries)?;
        Ok(Self {
            keys: Keymap::new(table, [])?,
            app,
        })
    }

    fn resolve(&self, key: gdk::Key, mods: gdk::ModifierType) -> Option<Event> {
        use gdk::ModifierType as M;
        let mods = mods & !M::LOCK_MASK;
        let prefix = if mods == M::CONTROL_MASK {
            "Ctrl"
        } else if mods == M::CONTROL_MASK | M::SHIFT_MASK {
            "Ctrl+Shift"
        } else {
            return None;
        };
        let name = match key {
            gdk::Key::Page_Up | gdk::Key::KP_Page_Up => "PageUp".into(),
            gdk::Key::Page_Down | gdk::Key::KP_Page_Down => "PageDown".into(),
            other => other.to_unicode()?.to_string(),
        };
        let chord = Chord::parse(&format!("{prefix}+{name}")).ok()?;
        let id = self.keys.resolve(std::slice::from_ref(&self.app), &chord)?;
        match id.as_str() {
            "tab.new" => Some(Event::NewTab(Target::Host)),
            "tab.close" => Some(Event::CloseCurrent),
            "tab.previous" => Some(Event::PreviousTab),
            "tab.next" => Some(Event::NextTab),
            _ => None,
        }
    }

    pub fn controller(self, send: impl Fn(Event) + 'static) -> gtk::EventControllerKey {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed(move |_, key, _, mods| {
            if let Some(event) = self.resolve(key, mods) {
                send(event);
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        keys
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gdk::{Key, ModifierType as M};

    #[test]
    fn only_table_chords_take_keys_from_the_grid() {
        let commands = Commands::new().unwrap();
        let ctrl = M::CONTROL_MASK;
        let both = ctrl | M::SHIFT_MASK;
        assert_eq!(commands.keys.palette().unwrap().len(), 4);
        assert_eq!(
            commands.resolve(Key::T, both),
            Some(Event::NewTab(Target::Host))
        );
        assert_eq!(
            commands.resolve(Key::w, both | M::LOCK_MASK),
            Some(Event::CloseCurrent)
        );
        assert_eq!(
            commands.resolve(Key::Page_Up, ctrl),
            Some(Event::PreviousTab)
        );
        assert_eq!(commands.resolve(Key::Page_Down, ctrl), Some(Event::NextTab));
        for key in [Key::t, Key::w, Key::c, Key::d, Key::r, Key::z] {
            assert_eq!(commands.resolve(key, ctrl), None);
        }
        assert_eq!(commands.resolve(Key::T, both | M::ALT_MASK), None);
        assert_eq!(commands.resolve(Key::Page_Up, M::SHIFT_MASK), None);
    }
}
