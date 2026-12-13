//! Resolve in the capture phase, before the focused grid can consume a Terminal key.
use alder_command::{Chord, Command, CommandError, CommandId, CommandTable, Context, Keymap};
use alder_terminal_model::{Event, MenuKey};
use libadwaita::gtk::{self, gdk, glib, prelude::*};

#[derive(Clone)]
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
            ("tab.menu", "New tab options", "Ctrl+Shift+Down"),
            ("tab.host", "New tab in Alder (system)", "Ctrl+Alt+0"),
            ("tab.close", "Close tab", "Ctrl+Shift+W"),
            ("tab.previous", "Previous tab", "Ctrl+PageUp"),
            ("tab.next", "Next tab", "Ctrl+PageDown"),
        ] {
            entries.push(
                Command::new(CommandId::new(id)?, title, app.clone())?
                    .with_chord(Chord::parse(chord)?),
            );
        }
        for n in 1..=9 {
            entries.push(
                Command::new(
                    CommandId::new(format!("tab.grove.{n}"))?,
                    format!("New tab in grove {n}"),
                    app.clone(),
                )?
                .with_chord(Chord::parse(&format!("Ctrl+Alt+{n}"))?),
            );
        }
        entries.push(Command::new(
            CommandId::new("grove.new")?,
            "New grove…",
            app.clone(),
        )?);
        let table = CommandTable::new(super::APP_ID, entries)?;
        Ok(Self {
            keys: Keymap::new(table, [])?,
            app,
        })
    }

    pub fn menu_label(&self) -> String {
        let label = "New tab options";
        CommandId::new("tab.menu")
            .ok()
            .and_then(|id| self.keys.chord_of(&id))
            .map_or_else(|| label.to_owned(), |chord| format!("{label} ({chord})"))
    }

    pub fn chord(&self, key: MenuKey) -> Option<&Chord> {
        let id = match key {
            MenuKey::Default => CommandId::new("tab.new"),
            MenuKey::Host => CommandId::new("tab.host"),
            MenuKey::Number(n) => CommandId::new(format!("tab.grove.{n}")),
        }
        .ok()?;
        self.keys.chord_of(&id)
    }

    fn resolve(
        &self,
        key: gdk::Key,
        mods: gdk::ModifierType,
        numbered: impl FnOnce(MenuKey) -> Option<Event>,
    ) -> Option<Event> {
        use gdk::ModifierType as M;
        let mods = mods & !M::LOCK_MASK;
        let prefix = if mods == M::CONTROL_MASK {
            "Ctrl"
        } else if mods == M::CONTROL_MASK | M::SHIFT_MASK {
            "Ctrl+Shift"
        } else if mods == M::CONTROL_MASK | M::ALT_MASK {
            "Ctrl+Alt"
        } else {
            return None;
        };
        let name = match key {
            gdk::Key::Down | gdk::Key::KP_Down => "Down".into(),
            gdk::Key::Page_Up | gdk::Key::KP_Page_Up => "PageUp".into(),
            gdk::Key::Page_Down | gdk::Key::KP_Page_Down => "PageDown".into(),
            other => other.to_unicode()?.to_string(),
        };
        let chord = Chord::parse(&format!("{prefix}+{name}")).ok()?;
        let id = self.keys.resolve(std::slice::from_ref(&self.app), &chord)?;
        match id.as_str() {
            "tab.new" => Some(Event::NewDefaultTab),
            "tab.menu" => Some(Event::ShowMenu),
            "tab.host" => Some(Event::ChooseHost),
            "tab.close" => Some(Event::CloseCurrent),
            "tab.previous" => Some(Event::PreviousTab),
            "tab.next" => Some(Event::NextTab),
            other => numbered(MenuKey::Number(
                other.strip_prefix("tab.grove.")?.parse().ok()?,
            )),
        }
    }

    pub fn controller(
        self,
        numbered: impl Fn(MenuKey) -> Option<Event> + 'static,
        send: impl Fn(Event) + 'static,
    ) -> gtk::EventControllerKey {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed(move |_, key, _, mods| {
            if let Some(event) = self.resolve(key, mods, &numbered) {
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
        let resolve = |key, mods| commands.resolve(key, mods, |_| None);
        let numbered = ctrl | M::ALT_MASK;
        assert_eq!(
            commands.chord(MenuKey::Host).unwrap().to_string(),
            "Ctrl+Alt+0"
        );
        assert_eq!(resolve(Key::Down, both), Some(Event::ShowMenu));
        assert!(commands.menu_label().contains("Ctrl+Shift+Down"));
        assert_eq!(resolve(Key::t, numbered), None);
        assert_eq!(resolve(Key::_0, numbered), Some(Event::ChooseHost));
        assert_eq!(resolve(Key::_2, numbered), None);
        assert_eq!(
            commands.chord(MenuKey::Default).unwrap().to_string(),
            "Ctrl+Shift+T"
        );
        for n in 1..=9 {
            let slot = MenuKey::Number(n);
            let chord = commands.chord(slot).unwrap();
            assert_eq!(chord.to_string(), format!("Ctrl+Alt+{n}"));
            let key = Key::from_name(n.to_string()).unwrap();
            assert_eq!(
                commands.resolve(key, numbered, |choice| (choice == slot)
                    .then_some(Event::ChooseHost)),
                Some(Event::ChooseHost)
            );
        }
        assert_eq!(resolve(Key::T, both), Some(Event::NewDefaultTab));
        assert_eq!(
            resolve(Key::w, both | M::LOCK_MASK),
            Some(Event::CloseCurrent)
        );
        assert_eq!(resolve(Key::Page_Up, ctrl), Some(Event::PreviousTab));
        assert_eq!(resolve(Key::Page_Down, ctrl), Some(Event::NextTab));
        for key in [Key::t, Key::w, Key::c, Key::d, Key::r, Key::z] {
            assert_eq!(resolve(key, ctrl), None);
        }
        assert_eq!(resolve(Key::T, both | M::ALT_MASK), None);
        assert_eq!(resolve(Key::Page_Up, M::SHIFT_MASK), None);
    }
}
