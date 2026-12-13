//! Resolve app keys in capture, before the focused text view handles Ctrl+Tab.
use alder_command::{Chord, Command, CommandError, CommandId, CommandTable, Context, Keymap};
use alder_editor_model::{Event, Tab};
use libadwaita::gtk::gdk;

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Document(Event),
    Find,
    Replace,
}

pub struct Commands {
    keys: Keymap,
    context: Context,
}

impl Commands {
    pub fn new() -> Result<Self, CommandError> {
        let context = Context::new("app")?;
        let mut commands = Vec::new();
        for (id, name, key) in [
            ("file.new", "New document", "Ctrl+N"),
            ("file.close", "Close document", "Ctrl+W"),
            ("tab.next", "Next tab", "Ctrl+Tab"),
            ("file.save", "Save", "Ctrl+S"),
            ("edit.find", "Find", "Ctrl+F"),
            ("edit.replace", "Replace", "Ctrl+H"),
        ] {
            commands.push(
                Command::new(CommandId::new(id)?, name, context.clone())?
                    .with_chord(Chord::parse(key)?),
            );
        }
        let table = CommandTable::new(super::APP_ID, commands)?;
        Ok(Self {
            context,
            keys: Keymap::new(table, [])?,
        })
    }

    pub fn resolve(
        &self,
        key: gdk::Key,
        modifiers: gdk::ModifierType,
        tabs: &[Tab],
    ) -> Option<Action> {
        use gdk::ModifierType as M;
        if modifiers & !M::LOCK_MASK != M::CONTROL_MASK {
            return None;
        }
        let key = match key {
            gdk::Key::Tab => "Tab".to_owned(),
            key => key.to_unicode()?.to_string(),
        };
        let chord = Chord::parse(&format!("Ctrl+{key}")).ok()?;
        let id = self
            .keys
            .resolve(std::slice::from_ref(&self.context), &chord)?;
        let mut iter = tabs.iter();
        let current = iter.find(|tab| tab.current);
        match id.as_str() {
            "edit.find" => current.map(|_| Action::Find),
            "edit.replace" => current.map(|_| Action::Replace),
            "file.new" => Some(Action::Document(Event::NewUntitled)),
            "file.close" => Some(Action::Document(Event::Close(current?.id))),
            "tab.next" => Some(Action::Document(Event::Select(
                iter.next().or_else(|| tabs.first())?.id,
            ))),
            "file.save" => Some(Action::Document(Event::SaveRequested(current?.id))),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alder_editor_model::{WindowView, fixtures, view};
    use gdk::{Key, ModifierType as M};

    #[test]
    fn commands_target_the_selected_tab_and_leave_editing_keys_alone() {
        let commands = Commands::new().unwrap();
        let (state, id) = fixtures::lisbon().unwrap();
        let WindowView::Documents { mut tabs, .. } = view(&state).unwrap() else {
            panic!("no tabs")
        };
        let ctrl = M::CONTROL_MASK;
        assert_eq!(commands.keys.palette().unwrap().len(), 6);
        assert_eq!(commands.resolve(Key::f, ctrl, &tabs), Some(Action::Find));
        assert_eq!(commands.resolve(Key::h, ctrl, &tabs), Some(Action::Replace));
        assert_eq!(commands.resolve(Key::f, ctrl, &[]), None);
        assert_eq!(
            commands.resolve(Key::n, ctrl, &[]),
            Some(Action::Document(Event::NewUntitled))
        );
        assert_eq!(
            commands.resolve(Key::w, ctrl, &tabs),
            Some(Action::Document(Event::Close(id)))
        );
        assert_eq!(
            commands.resolve(Key::S, ctrl | M::LOCK_MASK, &tabs),
            Some(Action::Document(Event::SaveRequested(id)))
        );
        assert_eq!(
            commands.resolve(Key::Tab, ctrl, &tabs),
            Some(Action::Document(Event::Select(tabs[1].id)))
        );
        tabs.rotate_left(1);
        assert_eq!(
            commands.resolve(Key::Tab, ctrl, &tabs),
            Some(Action::Document(Event::Select(tabs[0].id)))
        );
        assert_eq!(commands.resolve(Key::Tab, ctrl, &[]), None);
        for key in [Key::z, Key::a, Key::c, Key::v, Key::x, Key::u] {
            assert_eq!(commands.resolve(key, ctrl, &tabs), None);
        }
        assert_eq!(commands.resolve(Key::n, M::empty(), &tabs), None);
        assert_eq!(commands.resolve(Key::s, ctrl | M::ALT_MASK, &tabs), None);
    }
}
