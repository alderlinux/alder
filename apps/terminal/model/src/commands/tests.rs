use super::*;
use alder_command::Keymap;
use std::path::PathBuf;

const FILE: &str = "data/dev.alderlinux.Terminal.commands.json";

fn keymap() -> Keymap {
    Keymap::new(table().unwrap(), []).unwrap()
}

fn path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(FILE)
}

#[test]
fn the_shipped_file_is_the_table() {
    let want = format!("{}\n", table().unwrap().to_json().unwrap());
    if std::env::var_os("ALDER_WRITE_COMMANDS").is_some() {
        std::fs::write(path(), &want).unwrap();
    }
    let have = std::fs::read_to_string(path()).unwrap_or_default();
    assert!(
        have == want,
        "apps/terminal/{FILE} is not the table: run `ALDER_WRITE_COMMANDS=1 cargo test -p alder-terminal-model the_shipped_file`"
    );
    assert_eq!(
        CommandTable::from_json(&have).unwrap(),
        table().unwrap(),
        "the file reads back as the table"
    );
}

/// KB2: every enabled command is in the palette, with the chord that runs it.
#[test]
fn kb2_every_enabled_command_is_in_the_palette_with_its_chord() {
    let keys = keymap();
    let palette = keys.palette().unwrap();
    let enabled: Vec<_> = keys
        .table()
        .commands()
        .iter()
        .filter(|c| c.enabled())
        .collect();
    assert_eq!(palette.len(), enabled.len());
    for command in enabled {
        let entry = palette
            .iter()
            .find(|e| e.id.as_str() == command.id().as_str())
            .unwrap_or_else(|| panic!("{} is not in the palette", command.id().as_str()));
        let keycaps = keys
            .chord_of(command.id())
            .map(|chord| chord.keycaps().unwrap())
            .unwrap_or_default();
        assert_eq!(entry.keys, keycaps);
    }
}

#[test]
fn the_ids_and_chords_are_the_ones_the_window_already_binds() {
    let keys = keymap();
    let app = Context::new(APP).unwrap();
    for (id, chord) in [
        ("tab.new", "Ctrl+Shift+T"),
        ("pane.search", "Ctrl+Shift+F"),
        ("pane.links", "Ctrl+Shift+O"),
        ("pane.split-right", "Ctrl+Shift+D"),
        ("tab.grove.9", "Ctrl+Alt+9"),
        ("tab.host", "Ctrl+Alt+0"),
        ("edit.copy", "Ctrl+Shift+C"),
        ("edit.paste", "Ctrl+Shift+V"),
    ] {
        assert_eq!(
            keys.resolve(std::slice::from_ref(&app), &Chord::parse(chord).unwrap())
                .map(CommandId::as_str),
            Some(id)
        );
    }
    assert_eq!(keys.table().commands().len(), 16 + 3 + 9 + 3);
}

/// Replacement row 11: a shell's own keys are never taken from the program in the tab.
#[test]
fn no_chord_takes_a_key_a_shell_uses() {
    let keys = keymap();
    let both = [Context::new(APP).unwrap(), Context::new(SEARCH).unwrap()];
    for key in ["C", "D", "Z", "R", "T", "L", "A", "E", "U", "W", "K"] {
        for chord in [format!("Ctrl+{key}"), format!("Alt+{key}")] {
            assert_eq!(
                keys.resolve(&both, &Chord::parse(&chord).unwrap()),
                None,
                "{chord} must reach the program"
            );
        }
    }
    for command in keys.table().commands() {
        let Some(chord) = command.chord() else {
            continue;
        };
        let text = chord.to_string();
        let plain_letter = (text.starts_with("Ctrl+") || text.starts_with("Alt+"))
            && !text.contains("Shift+")
            && !text.starts_with("Ctrl+Alt+")
            && text
                .rsplit('+')
                .next()
                .is_some_and(|k| k.chars().count() == 1);
        assert!(!plain_letter, "{text} is a shell key");
    }
}
