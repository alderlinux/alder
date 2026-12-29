//! Resolve app keys in capture, before the focused text view handles Ctrl+Tab.
use alder_command::{Chord, Command, CommandError, CommandId, CommandTable, Context, Keymap};
use alder_editor_model::{Event, Tab};
use libadwaita::gtk::gdk;

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Document(Event),
    Find,
    Replace,
    Focus,
    QuickOpen,
    Open,
}

pub struct Commands {
    pub keys: Keymap,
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
            ("file.open", "Open", "Ctrl+O"),
            ("file.save", "Save", "Ctrl+S"),
            ("edit.find", "Find", "Ctrl+F"),
            ("edit.replace", "Replace", "Ctrl+H"),
            ("file.quick-open", "Quick open", "Ctrl+P"),
            ("view.split", "Split view", "Ctrl+Backslash"),
            ("view.focus", "Focus mode", "F11"),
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
        let chord = alder_ui::keys::to_chord(key, modifiers).or_else(|| {
            use gdk::ModifierType as M;
            let mods = modifiers & (M::CONTROL_MASK | M::ALT_MASK | M::SHIFT_MASK | M::SUPER_MASK);
            (key == gdk::Key::backslash && mods == M::CONTROL_MASK)
                .then(|| Chord::parse("Ctrl+Backslash").ok())
                .flatten()
        })?;
        let id = self
            .keys
            .resolve(std::slice::from_ref(&self.context), &chord)?;
        Self::action(id.as_str(), tabs)
    }

    pub fn action(id: &str, tabs: &[Tab]) -> Option<Action> {
        let mut iter = tabs.iter();
        let current = iter.find(|tab| tab.current);
        match id {
            "file.quick-open" => Some(Action::QuickOpen),
            "file.open" => Some(Action::Open),
            "view.split" => current.map(|_| Action::Document(Event::SplitToggle)),
            "view.focus" => current.map(|_| Action::Focus),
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
    fn editor_palette_is_complete() {
        use alder_editor_model::quick_open::{Files, Open, Target, results};
        let commands = Commands::new().unwrap();
        let fixture = fixtures::fixture("quick-open").unwrap();
        let script = fixture.script.unwrap();
        let files = Files::new(script.roots, &script.groves);
        let WindowView::Documents { tabs, .. } = view(&fixture.state).unwrap() else {
            panic!("no tabs")
        };
        let found = results(">", &fixture.state, &files, &commands.keys, None, 0).unwrap();
        let entries = &found.view.groups[0].entries;
        let enabled: Vec<_> = commands
            .keys
            .table()
            .commands()
            .iter()
            .filter(|c| c.enabled())
            .collect();
        assert_eq!(entries.len(), enabled.len());
        for command in enabled {
            let row = entries
                .iter()
                .find(|e| e.id.as_str() == command.id().as_str())
                .unwrap();
            assert_eq!(
                found.activate(&row.id, Open::Here),
                Some(Ok(Target::Command(row.id.clone())))
            );
            let chord = commands.keys.chord_of(command.id()).unwrap();
            assert_eq!(row.keys, chord.keycaps().unwrap());
            let parts: Vec<_> = row.keys.iter().map(|k| k.as_str()).collect();
            let (key, mods) = match parts.as_slice() {
                ["Ctrl", "Backslash"] => (Key::backslash, M::CONTROL_MASK),
                ["Ctrl", key] => (Key::from_name(*key).unwrap(), M::CONTROL_MASK),
                ["F11"] => (Key::F11, M::empty()),
                _ => panic!("unhandled binding: {parts:?}"),
            };
            let action = Commands::action(row.id.as_str(), &tabs).unwrap();
            assert_eq!(commands.resolve(key, mods, &tabs), Some(action));
        }
        assert_eq!(
            commands.resolve(Key::p, M::CONTROL_MASK, &[]),
            Some(Action::QuickOpen)
        );
    }

    #[test]
    fn implicit_commands_wait_for_both_file_sources() {
        use alder_editor_model::quick_open::{Files, Open, Target, results};
        use alder_fileops::{MemSearch, Search};
        let commands = Commands::new().unwrap();
        let fixture = fixtures::fixture("quick-open").unwrap();
        let script = fixture.script.unwrap();
        let example = fixture.quick_open.unwrap();
        let mut files = Files::new(script.roots.clone(), &script.groves);
        let rows = |query: &str, files: &Files| {
            results(query, &fixture.state, files, &commands.keys, None, 0).unwrap()
        };
        let close = alder_view::ActionId::new("file.close").unwrap();
        for search_pending in [true, false] {
            files.begin("close", |q| {
                MemSearch::new(&example.fs, script.roots.clone()).search(q)
            });
            if !search_pending {
                files.poll();
            }
            for recents_pending in [true, false] {
                files.recent = (!recents_pending).then(|| Ok(vec![]));
                let mut found = rows("close", &files);
                assert_eq!(found.view.groups[0].entries[0].id, close);
                assert_eq!(rows(">close", &files).view.selected.as_ref(), Some(&close));
                if search_pending || recents_pending {
                    assert_eq!(found.view.selected, None);
                    found.step(true);
                }
                assert_eq!(found.view.selected.as_ref(), Some(&close));
                assert_eq!(
                    found.activate(&close, Open::Here),
                    Some(Ok(Target::Command(close.clone())))
                );
            }
        }
    }

    #[test]
    fn commands_target_the_selected_tab_and_leave_editing_keys_alone() {
        let commands = Commands::new().unwrap();
        let (state, id) = fixtures::lisbon().unwrap();
        let WindowView::Documents { mut tabs, .. } = view(&state).unwrap() else {
            panic!("no tabs")
        };
        let ctrl = M::CONTROL_MASK;
        assert_eq!(commands.keys.palette().unwrap().len(), 10);
        assert_eq!(
            commands.resolve(Key::backslash, ctrl, &tabs),
            Some(Action::Document(Event::SplitToggle))
        );
        assert_eq!(commands.resolve(Key::backslash, ctrl, &[]), None);
        for modifiers in [M::empty(), M::LOCK_MASK] {
            assert_eq!(
                commands.resolve(Key::F11, modifiers, &tabs),
                Some(Action::Focus)
            );
            assert_eq!(commands.resolve(Key::F11, modifiers, &[]), None);
        }
        for modifiers in [ctrl, M::SHIFT_MASK, M::ALT_MASK, M::SUPER_MASK] {
            assert_eq!(commands.resolve(Key::F11, modifiers, &tabs), None);
        }
        assert_eq!(commands.resolve(Key::o, ctrl, &[]), Some(Action::Open));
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
