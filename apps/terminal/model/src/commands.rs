//! Terminal's command table (KB1, KB2): the one list of what the app can be told to do, with the
//! chords it ships. The window's key controller and the file the image ships both come from
//! [`table`], so they cannot disagree.
//!
//! The file is `apps/terminal/data/dev.alderlinux.Terminal.commands.json`; a test fails when it
//! differs from the table, and says how to write it again.
//!
//! No chord here is a key a shell uses on its own: every one carries Shift, or is Ctrl+Alt, Alt
//! with an arrow, or a Page key. Ctrl+C, Ctrl+D, Ctrl+Z, Ctrl+R, Ctrl+T and Alt+letter reach the
//! program in the tab (Terminal RFC, replacement row 11).
use alder_command::{Chord, Command, CommandError, CommandId, CommandTable, Context};

/// The application id the table is for.
pub const APP_ID: &str = "dev.alderlinux.Terminal";

/// The window's commands.
pub const APP: &str = "app";
/// The search bar's commands, live only while it is open.
pub const SEARCH: &str = "search";

/// Id, title and chord of every command of the `app` context that has a chord.
const APP_COMMANDS: [(&str, &str, &str); 16] = [
    ("tab.new", "New tab", "Ctrl+Shift+T"),
    ("tab.menu", "New tab options", "Ctrl+Shift+Down"),
    ("tab.host", "New tab in Alder (system)", "Ctrl+Alt+0"),
    ("pane.search", "Search in pane", "Ctrl+Shift+F"),
    ("pane.links", "Open link in pane", "Ctrl+Shift+O"),
    ("pane.close", "Close pane", "Ctrl+Shift+W"),
    ("pane.split-right", "Split right", "Ctrl+Shift+D"),
    ("pane.split-down", "Split down", "Ctrl+Shift+S"),
    ("pane.focus-left", "Focus pane on the left", "Alt+Left"),
    ("pane.focus-right", "Focus pane on the right", "Alt+Right"),
    ("pane.focus-up", "Focus pane above", "Alt+Up"),
    ("pane.focus-down", "Focus pane below", "Alt+Down"),
    ("tab.previous", "Previous tab", "Ctrl+PageUp"),
    ("tab.next", "Next tab", "Ctrl+PageDown"),
    ("edit.copy", "Copy", "Ctrl+Shift+C"),
    ("edit.paste", "Paste", "Ctrl+Shift+V"),
];

const SEARCH_COMMANDS: [(&str, &str, &str); 3] = [
    ("search.close", "Close search", "Esc"),
    ("search.next", "Next match", "Enter"),
    ("search.previous", "Previous match", "Shift+Enter"),
];

/// Commands with no chord.
const UNBOUND: [(&str, &str); 3] = [
    ("grove.new", "New grove…"),
    ("tab.close", "Close tab"),
    ("pane.resize", "Resize panes"),
];

/// The table, in the order the window lists it.
pub fn table() -> Result<CommandTable, CommandError> {
    let app = Context::new(APP)?;
    let search = Context::new(SEARCH)?;
    let mut entries = Vec::new();
    for (id, title, chord) in APP_COMMANDS {
        entries.push(
            Command::new(CommandId::new(id)?, title, app.clone())?.with_chord(Chord::parse(chord)?),
        );
    }
    for (id, title, chord) in SEARCH_COMMANDS {
        entries.push(
            Command::new(CommandId::new(id)?, title, search.clone())?
                .with_chord(Chord::parse(chord)?),
        );
    }
    for n in 1..=9u8 {
        entries.push(
            Command::new(
                CommandId::new(format!("tab.grove.{n}"))?,
                format!("New tab in grove {n}"),
                app.clone(),
            )?
            .with_chord(Chord::parse(&format!("Ctrl+Alt+{n}"))?),
        );
    }
    for (id, title) in UNBOUND {
        entries.push(Command::new(CommandId::new(id)?, title, app.clone())?);
    }
    CommandTable::new(APP_ID, entries)
}

#[cfg(test)]
mod tests;
