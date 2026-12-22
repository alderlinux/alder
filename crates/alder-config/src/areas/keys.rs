//! `keys.toml`: the desk's shortcuts that differ from the defaults, in the shape
//! [`alder_command::Keymap`] reads for overrides: a command id and a chord, or `none` to unbind it.
//!
//! ```toml
//! [keys]
//! "shell.launcher" = "Super+Space"
//! "shell.lock" = "none"
//! ```
//!
//! An app keeps its own overrides in its own file under `[keys]`, with the same shape.

use alder_command::{Chord, CommandId, CommandTable, Keymap};

use crate::config::Config;
use crate::schema::{Area, Fallback, Key, Schema};
use crate::value::{Kind, Value};

pub const AREA: Area = Area::new("keys");

/// `keys`: command id to chord, or `"none"`.
pub static BINDINGS: Key = Key {
    path: "keys",
    kind: Kind::Table(&Kind::Binding),
    fallback: Fallback::Empty,
    description: "Shortcuts that differ from the defaults: a command id and a chord, or \"none\" to unbind.",
    earlier: &[],
};

static KEYS: [Key; 1] = [BINDINGS];

/// A desk command that ships with a shortcut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeskKey {
    /// The command's id in `[keys]`.
    pub id: &'static str,
    /// The chord it answers when the file says nothing.
    pub chord: &'static str,
    /// What it does.
    pub title: &'static str,
}

/// The desk's shortcuts and their defaults: the one list, read by the shell and printed in the
/// image's `keys.toml`.
pub static DESK: [DeskKey; 2] = [
    DeskKey {
        id: "shell.screenshot",
        chord: "Print",
        title: "Take a screenshot of the screen",
    },
    DeskKey {
        id: "shell.screenshot-window",
        chord: "Alt+Print",
        title: "Take a screenshot of the window",
    },
];

pub static SCHEMA: Schema = Schema::new(AREA, &KEYS);

/// The overrides in `config` as [`Keymap::new`] takes them, and the ids the table does not know
/// (an app update may have removed a command; such a line is a note, not an error).
pub fn overrides(
    config: &Config,
    table: &CommandTable,
) -> (Vec<(CommandId, Option<Chord>)>, Vec<String>) {
    overrides_of(&config.table(&BINDINGS), table)
}

/// [`overrides`] for a table of bindings read from any file's `[keys]`.
pub fn overrides_of(
    bindings: &std::collections::BTreeMap<String, Value>,
    table: &CommandTable,
) -> (Vec<(CommandId, Option<Chord>)>, Vec<String>) {
    let mut known = Vec::new();
    let mut unknown = Vec::new();
    for (name, value) in bindings {
        let (Ok(id), Value::Text(text)) = (CommandId::new(name.as_str()), value) else {
            unknown.push(name.clone());
            continue;
        };
        if table.get(&id).is_none() {
            unknown.push(name.clone());
            continue;
        }
        let chord = if text == "none" {
            None
        } else {
            match Chord::parse(text) {
                Ok(c) => Some(c),
                Err(_) => {
                    unknown.push(name.clone());
                    continue;
                }
            }
        };
        known.push((id, chord));
    }
    (known, unknown)
}

/// The keymap `table` gives with the overrides in `config`. An ambiguous chord is
/// [`CommandError::Ambiguous`](alder_command::CommandError::Ambiguous), which names the commands
/// that share it; the caller shows it as the file's diagnostic.
///
/// # Errors
///
/// [`alder_command::CommandError`] when two commands end up on one chord.
pub fn keymap(config: &Config, table: CommandTable) -> Result<Keymap, alder_command::CommandError> {
    let (known, _) = overrides(config, &table);
    Keymap::new(table, known)
}
