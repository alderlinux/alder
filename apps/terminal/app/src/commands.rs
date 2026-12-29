//! Resolve in the capture phase, before the focused grid can consume a Terminal key.
use crate::search::Action;
use alder_command::{Chord, CommandError, CommandId, Context, Keymap};
use alder_terminal_model::{Axis, Direction, Event, MenuKey};
use libadwaita::gtk::{self, gdk, glib, prelude::*};

pub const RESIZE: &str = "pane.resize";

/// What `edit.copy` and `edit.paste` ask of the focused grid. Neither key reaches the program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clip {
    Copy,
    Paste,
}

#[derive(Clone)]
pub struct Commands {
    keys: Keymap,
    app: Context,
    search: Context,
}

impl Commands {
    pub fn new() -> Result<Self, CommandError> {
        let app = Context::new(alder_terminal_model::commands::APP)?;
        let search = Context::new(alder_terminal_model::commands::SEARCH)?;
        let table = alder_terminal_model::commands::table()?;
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
        let chord = alder_ui::keys::to_chord(key, mods)?;
        let search_key = matches!(
            key,
            gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::Escape
        );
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

    pub(crate) fn dispatch_key(
        &self,
        (key, mods): (gdk::Key, gdk::ModifierType),
        numbered: &impl Fn(MenuKey) -> Option<Event>,
        search: &impl Fn(Action) -> bool,
        links: &impl Fn() -> bool,
        send: &impl Fn(Event) -> bool,
        clip: &impl Fn(Clip) -> bool,
    ) -> bool {
        match self.command(key, mods) {
            Some("pane.search") => search(Action::Open),
            Some("pane.links") => links(),
            Some("search.close") => search(Action::Close),
            Some("search.next") => search(Action::Next),
            Some("search.previous") => search(Action::Previous),
            Some("edit.copy") => clip(Clip::Copy),
            Some("edit.paste") => clip(Clip::Paste),
            Some(id) => Self::event(id, numbered).is_some_and(send),
            None => false,
        }
    }

    pub fn controller(
        self,
        numbered: impl Fn(MenuKey) -> Option<Event> + 'static,
        search: impl Fn(Action) -> bool + 'static,
        links: impl Fn() -> bool + 'static,
        send: impl Fn(Event) -> bool + 'static,
        clip: impl Fn(Clip) -> bool + 'static,
    ) -> gtk::EventControllerKey {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed(move |_, key, _, mods| {
            let handled = self.dispatch_key((key, mods), &numbered, &search, &links, &send, &clip);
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
pub(crate) fn gdk_presses_for_chord(chord: &str) -> Vec<(gdk::Key, gdk::ModifierType)> {
    use gdk::{Key, ModifierType as M};

    let mut mods = M::empty();
    let mut key_name = "";
    for part in chord.split('+') {
        match part {
            "Ctrl" => mods |= M::CONTROL_MASK,
            "Alt" => mods |= M::ALT_MASK,
            "Shift" => mods |= M::SHIFT_MASK,
            "Super" => mods |= M::SUPER_MASK,
            other => key_name = other,
        }
    }
    let shifted = mods.contains(M::SHIFT_MASK);
    match key_name {
        "Enter" => vec![(Key::Return, mods), (Key::KP_Enter, mods)],
        "Esc" => vec![(Key::Escape, mods)],
        "Up" => vec![(Key::Up, mods)],
        "Down" => vec![(Key::Down, mods)],
        "Left" => vec![(Key::Left, mods)],
        "Right" => vec![(Key::Right, mods)],
        "PageUp" => vec![(Key::Page_Up, mods)],
        "PageDown" => vec![(Key::Page_Down, mods)],
        digit if digit.len() == 1 && digit.bytes().all(|b| b.is_ascii_digit()) => {
            vec![(Key::from_name(digit).unwrap(), mods)]
        }
        letter if letter.len() == 1 && letter.bytes().all(|b| b.is_ascii_alphabetic()) => {
            let upper = Key::from_name(letter.to_ascii_uppercase()).unwrap();
            let lower = Key::from_name(letter.to_ascii_lowercase()).unwrap();
            if shifted {
                // GTK delivers uppercase with Shift, and lowercase with Shift+CapsLock.
                vec![(upper, mods), (lower, mods | M::LOCK_MASK)]
            } else {
                vec![(lower, mods), (upper, mods | M::LOCK_MASK)]
            }
        }
        other => panic!("unmapped key in dev.alderlinux.Terminal.commands.json: {other}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alder_command::CommandTable;
    use gdk::{Key, ModifierType as M};
    use glib::translate::IntoGlib;
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    const SHIPPED_JSON: &str = include_str!("../../data/dev.alderlinux.Terminal.commands.json");

    /// Verify EVERY chord in `dev.alderlinux.Terminal.commands.json` against the GTK/VTE
    /// capture-phase dispatch path: no binding drifts, no two chords shadow each other,
    /// search-context chords pass through to VTE when search is closed, and shell control
    /// keys always reach VTE untouched.
    #[test]
    fn shipped_json_chords_all_dispatch_without_shadowing_or_stealing_shell_keys() {
        let shipped = CommandTable::from_json(SHIPPED_JSON).unwrap();
        let commands = Commands::new().unwrap();
        assert_eq!(
            shipped,
            *commands.keys.table(),
            "shipped JSON drifted from Commands table"
        );

        let mut seen: BTreeMap<(String, u32, u32), String> = BTreeMap::new();
        let mut bound_count = 0usize;
        for cmd in shipped.commands() {
            let id = cmd.id().as_str();
            let context = cmd.context().as_str();
            let Some(chord) = cmd.chord() else {
                assert!(
                    matches!(id, "grove.new" | "tab.close" | "pane.resize"),
                    "unexpected unbound command {id}"
                );
                continue;
            };
            bound_count += 1;
            let presses = gdk_presses_for_chord(&chord.to_string());
            assert!(!presses.is_empty(), "no GTK presses for {id} ({chord})");
            for (key, mods) in presses {
                let resolved = commands.command(key, mods);
                assert_eq!(
                    resolved,
                    Some(id),
                    "chord {chord} for {id} resolved to {resolved:?} (key={key:?}, mods={mods:?})"
                );
                let slot = (context.to_owned(), key.into_glib(), mods.bits());
                if let Some(other) = seen.insert(slot, id.to_owned()) {
                    panic!("chord {chord} for {id} shadows {other}");
                }

                // Exercise the exact capture-phase dispatch used by the GTK controller.
                let hit = RefCell::new(Vec::<String>::new());
                let numbered = |menu_key: MenuKey| match menu_key {
                    MenuKey::Number(n) => Some(Event::ChooseGrove(
                        groves_core::kernel::GroveName::parse(&format!("grove-{n}")).unwrap(),
                    )),
                    _ => None,
                };
                let run = |search_open: bool| {
                    hit.borrow_mut().clear();
                    commands.dispatch_key(
                        (key, mods),
                        &numbered,
                        &|action| {
                            if action == Action::Open || search_open {
                                hit.borrow_mut().push(format!("search:{action:?}"));
                                true
                            } else {
                                false
                            }
                        },
                        &|| {
                            hit.borrow_mut().push("links".into());
                            true
                        },
                        &|event| {
                            hit.borrow_mut().push(format!("event:{event:?}"));
                            true
                        },
                        &|clip| {
                            hit.borrow_mut().push(format!("clip:{clip:?}"));
                            true
                        },
                    )
                };

                if context == alder_terminal_model::commands::SEARCH {
                    // When search is closed, Esc / Enter / Shift+Enter must proceed to VTE.
                    assert!(
                        !run(false),
                        "search chord {chord} ({id}) must not steal keys when search is closed"
                    );
                    assert!(hit.borrow().is_empty());
                    // When search is open, the controller intercepts and dispatches it.
                    assert!(
                        run(true),
                        "search chord {chord} ({id}) was not handled when search is open"
                    );
                    assert_eq!(hit.borrow().len(), 1);
                } else {
                    assert!(run(false), "app chord {chord} ({id}) was not dispatched");
                    assert_eq!(hit.borrow().len(), 1);
                }
            }
        }
        assert_eq!(bound_count, 16 + 3 + 9);

        // Shell/VTE control chords must never be intercepted when search is closed.
        let never_handled = |key, mods| {
            commands.dispatch_key(
                (key, mods),
                &|_| Some(Event::ChooseHost),
                &|action| action == Action::Open,
                &|| true,
                &|_| true,
                &|_| true,
            )
        };
        for ch in 'a'..='z' {
            let key = Key::from_name(ch.to_string()).unwrap();
            assert!(
                !never_handled(key, M::CONTROL_MASK),
                "Ctrl+{ch} must reach VTE"
            );
            assert!(!never_handled(key, M::ALT_MASK), "Alt+{ch} must reach VTE");
            assert!(!never_handled(key, M::empty()), "plain {ch} must reach VTE");
        }
        for (key, mods) in [
            (Key::Return, M::empty()),
            (Key::Escape, M::empty()),
            (Key::Tab, M::empty()),
            (Key::BackSpace, M::empty()),
        ] {
            assert!(
                !never_handled(key, mods),
                "key {key:?} ({mods:?}) must reach VTE when search is closed"
            );
        }
    }

    /// KB2 for what is implemented: every chord in the table runs something, through the same
    /// resolver the window uses, and the table the window reads is the one the image ships.
    #[test]
    fn every_bound_command_is_dispatched() {
        let commands = Commands::new().unwrap();
        let table = commands.keys.table();
        assert_eq!(
            table.to_json().unwrap(),
            alder_terminal_model::commands::table()
                .unwrap()
                .to_json()
                .unwrap()
        );
        let searching = [
            "pane.search",
            "pane.links",
            "edit.copy",
            "edit.paste",
            "search.close",
            "search.next",
            "search.previous",
        ];
        for command in table.commands().iter().filter(|c| c.chord().is_some()) {
            let id = command.id().as_str();
            assert!(
                searching.contains(&id)
                    || Commands::event(id, |_| Some(Event::ChooseHost)).is_some(),
                "{id} has a chord and nothing runs it"
            );
        }
    }

    #[test]
    fn only_table_chords_take_keys_from_the_grid() {
        let commands = Commands::new().unwrap();
        let ctrl = M::CONTROL_MASK;
        let both = ctrl | M::SHIFT_MASK;
        let resolve = |key, mods| Commands::event(commands.command(key, mods)?, |_| None);
        assert_eq!(commands.command(Key::F, both), Some("pane.search"));
        assert_eq!(commands.command(Key::f, ctrl), None);
        assert_eq!(commands.command(Key::O, both), Some("pane.links"));
        assert_eq!(commands.command(Key::o, ctrl), None);
        // Ctrl+Shift+C and V are the clipboard; a plain Ctrl+C or Ctrl+V stays the program's.
        assert_eq!(commands.command(Key::C, both), Some("edit.copy"));
        assert_eq!(commands.command(Key::V, both), Some("edit.paste"));
        assert_eq!(
            commands.command(Key::c, both | M::LOCK_MASK),
            Some("edit.copy")
        );
        for key in [Key::c, Key::v] {
            assert_eq!(commands.command(key, ctrl), None);
            assert_eq!(commands.command(key, M::NO_MODIFIER_MASK), None);
        }
        assert_eq!(commands.command(Key::C, both | M::ALT_MASK), None);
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
