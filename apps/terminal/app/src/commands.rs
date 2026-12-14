//! Resolve in the capture phase, before the focused grid can consume a Terminal key.
use crate::search::Action;
use alder_command::{Chord, Command, CommandError, CommandId, CommandTable, Context, Keymap};
use alder_terminal_model::{Axis, Direction, Event, MenuKey};
use libadwaita::gtk::{self, gdk, glib, prelude::*};

pub const RESIZE: &str = "pane.resize";

#[derive(Clone)]
pub struct Commands {
    keys: Keymap,
    app: Context,
    search: Context,
}

impl Commands {
    pub fn new() -> Result<Self, CommandError> {
        let app = Context::new("app")?;
        let search = Context::new("search")?;
        let mut entries = Vec::new();
        for (id, title, chord) in [
            ("tab.new", "New tab", "Ctrl+Shift+T"),
            ("tab.menu", "New tab options", "Ctrl+Shift+Down"),
            ("tab.host", "New tab in Alder (system)", "Ctrl+Alt+0"),
            ("pane.search", "Search in pane", "Ctrl+Shift+F"),
            ("pane.close", "Close pane", "Ctrl+Shift+W"),
            ("pane.split-right", "Split right", "Ctrl+Shift+D"),
            ("pane.split-down", "Split down", "Ctrl+Shift+S"),
            ("pane.focus-left", "Focus pane on the left", "Alt+Left"),
            ("pane.focus-right", "Focus pane on the right", "Alt+Right"),
            ("pane.focus-up", "Focus pane above", "Alt+Up"),
            ("pane.focus-down", "Focus pane below", "Alt+Down"),
            ("tab.previous", "Previous tab", "Ctrl+PageUp"),
            ("tab.next", "Next tab", "Ctrl+PageDown"),
        ] {
            entries.push(
                Command::new(CommandId::new(id)?, title, app.clone())?
                    .with_chord(Chord::parse(chord)?),
            );
        }
        for (id, title, chord) in [
            ("search.close", "Close search", "Esc"),
            ("search.next", "Next match", "Enter"),
            ("search.previous", "Previous match", "Shift+Enter"),
        ] {
            entries.push(
                Command::new(CommandId::new(id)?, title, search.clone())?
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
        for (id, title) in [
            ("grove.new", "New grove…"),
            ("tab.close", "Close tab"),
            (RESIZE, "Resize panes"),
        ] {
            entries.push(Command::new(CommandId::new(id)?, title, app.clone())?);
        }
        let table = CommandTable::new(super::APP_ID, entries)?;
        Ok(Self {
            keys: Keymap::new(table, [])?,
            app,
            search,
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

    fn command(&self, key: gdk::Key, mods: gdk::ModifierType) -> Option<&str> {
        use gdk::ModifierType as M;
        let mods = mods & !M::LOCK_MASK;
        let search_key = matches!(
            key,
            gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::Escape
        );
        let prefix = if search_key && mods.is_empty() {
            ""
        } else if search_key && mods == M::SHIFT_MASK {
            "Shift+"
        } else if mods == M::CONTROL_MASK {
            "Ctrl+"
        } else if mods == M::ALT_MASK {
            "Alt+"
        } else if mods == M::CONTROL_MASK | M::SHIFT_MASK {
            "Ctrl+Shift+"
        } else if mods == M::CONTROL_MASK | M::ALT_MASK {
            "Ctrl+Alt+"
        } else {
            return None;
        };
        let name = match key {
            gdk::Key::Return | gdk::Key::KP_Enter => "Enter".into(),
            gdk::Key::Escape => "Esc".into(),
            gdk::Key::Up | gdk::Key::KP_Up => "Up".into(),
            gdk::Key::Left | gdk::Key::KP_Left => "Left".into(),
            gdk::Key::Right | gdk::Key::KP_Right => "Right".into(),
            gdk::Key::Down | gdk::Key::KP_Down => "Down".into(),
            gdk::Key::Page_Up | gdk::Key::KP_Page_Up => "PageUp".into(),
            gdk::Key::Page_Down | gdk::Key::KP_Page_Down => "PageDown".into(),
            other => other.to_unicode()?.to_string(),
        };
        let chord = Chord::parse(&format!("{prefix}{name}")).ok()?;
        let context = if search_key { &self.search } else { &self.app };
        Some(
            self.keys
                .resolve(std::slice::from_ref(context), &chord)?
                .as_str(),
        )
    }

    fn event(id: &str, numbered: impl FnOnce(MenuKey) -> Option<Event>) -> Option<Event> {
        match id {
            "tab.new" => Some(Event::NewDefaultTab),
            "tab.menu" => Some(Event::ShowMenu),
            "tab.host" => Some(Event::ChooseHost),
            "pane.close" => Some(Event::CloseFocused),
            "pane.split-right" => Some(Event::SplitCurrent(Axis::Horizontal)),
            "pane.split-down" => Some(Event::SplitCurrent(Axis::Vertical)),
            "pane.focus-left" => Some(Event::MoveFocus(Direction::Left)),
            "pane.focus-right" => Some(Event::MoveFocus(Direction::Right)),
            "pane.focus-up" => Some(Event::MoveFocus(Direction::Up)),
            "pane.focus-down" => Some(Event::MoveFocus(Direction::Down)),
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
        search: impl Fn(Action) -> bool + 'static,
        send: impl Fn(Event) -> bool + 'static,
    ) -> gtk::EventControllerKey {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed(move |_, key, _, mods| {
            let handled = match self.command(key, mods) {
                Some("pane.search") => search(Action::Open),
                Some("search.close") => search(Action::Close),
                Some("search.next") => search(Action::Next),
                Some("search.previous") => search(Action::Previous),
                // A numbered lookup outside the popup completes asynchronously.
                Some(id) => {
                    Self::event(id, &numbered).map_or_else(|| id.starts_with("tab.grove."), &send)
                }
                None => false,
            };
            if handled {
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
        let resolve = |key, mods| Commands::event(commands.command(key, mods)?, |_| None);
        assert_eq!(commands.command(Key::F, both), Some("pane.search"));
        assert_eq!(commands.command(Key::f, ctrl), None);
        assert_eq!(
            commands.command(Key::KP_Enter, M::SHIFT_MASK),
            Some("search.previous")
        );
        let numbered = ctrl | M::ALT_MASK;
        assert_eq!(
            commands.chord(MenuKey::Host).unwrap().to_string(),
            "Ctrl+Alt+0"
        );
        for (key, dir) in [
            (Key::Left, Direction::Left),
            (Key::Up, Direction::Up),
            (Key::Right, Direction::Right),
            (Key::Down, Direction::Down),
        ] {
            assert_eq!(resolve(key, M::ALT_MASK), Some(Event::MoveFocus(dir)));
            assert_eq!(resolve(key, ctrl), None);
        }
        assert_eq!(
            resolve(Key::D, both),
            Some(Event::SplitCurrent(Axis::Horizontal))
        );
        assert_eq!(
            resolve(Key::S, both),
            Some(Event::SplitCurrent(Axis::Vertical))
        );
        for id in [RESIZE, "tab.close"] {
            assert!(
                commands
                    .keys
                    .table()
                    .get(&CommandId::new(id).unwrap())
                    .unwrap()
                    .chord()
                    .is_none()
            );
        }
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
                Commands::event(commands.command(key, numbered).unwrap(), |choice| (choice
                    == slot)
                    .then_some(Event::ChooseHost)),
                Some(Event::ChooseHost)
            );
        }
        assert_eq!(resolve(Key::T, both), Some(Event::NewDefaultTab));
        assert_eq!(
            resolve(Key::w, both | M::LOCK_MASK),
            Some(Event::CloseFocused)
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
