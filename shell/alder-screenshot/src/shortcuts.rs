//! The screenshot keys as KWin global shortcuts (`org.kde.kglobalaccel`), with the chords of
//! `keys.toml`.

use alder_config::areas::keys;
use alder_config::{Config, ConfigStore};
use alder_config_gio::Store;
use alder_shell_model::screenshot::{Target, commands, qt_keys};
use alder_ui::global_keys::{Registration, register_shortcut};
use gtk4::gio;

const NAME: &str = "org.kde.kglobalaccel";
const COMPONENT: &str = "alder-screenshot";
const PATH: &str = "/component/alder_screenshot";

/// Tell KWin the chords `config` gives each screenshot command asynchronously; `none` unbinds it.
/// False if KWin did not take one.
async fn register(conn: &gio::DBusConnection, config: &Config) -> bool {
    let table = match commands() {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("the screenshot commands: {e}");
            return true;
        }
    };
    let keymap = match keys::keymap(config, table.clone()) {
        Ok(k) => Some(k),
        Err(e) => {
            tracing::warn!("keys.toml: {e}; the screenshot keys keep their defaults");
            None
        }
    };
    let mut taken = true;
    for command in table.commands() {
        let chord = match &keymap {
            Some(k) => k.chord_of(command.id()),
            None => command.chord(),
        };
        let ids = [
            COMPONENT,
            command.id().as_str(),
            "Screenshots",
            command.title().as_str(),
        ];
        // `a(ai)`: a list of sequences, each a struct holding an array of up to four key codes.
        let sequences: Vec<(Vec<i32>,)> = chord
            .map(qt_keys)
            .unwrap_or_default()
            .into_iter()
            .map(|k| (vec![k, 0, 0, 0],))
            .collect();
        if let Some(c) = chord
            && sequences.is_empty()
        {
            tracing::warn!("keys.toml: {c} cannot be a global shortcut yet");
        }
        if let Err(e) = register_shortcut(conn, ids, sequences).await {
            tracing::warn!("kglobalaccel {}: {e}", command.id().as_str());
            taken = false;
        }
    }
    taken
}

/// Register the keys whenever KWin's service appears, again when `keys.toml` changes, and call
/// `pressed` for each press. What is returned must be kept.
pub fn watch(
    conn: &gio::DBusConnection,
    store: &Store,
    pressed: impl Fn(Target) + 'static,
) -> alder_config_gio::Followed {
    let signal = conn.subscribe_to_signal(
        Some(NAME),
        Some("org.kde.kglobalaccel.Component"),
        Some("globalShortcutPressed"),
        Some(PATH),
        None,
        gio::DBusSignalFlags::NONE,
        move |signal| {
            let action = signal.parameters.child_value(1);
            if let Some(target) = action.str().and_then(Target::of_command) {
                pressed(target);
            }
        },
    );
    // Held for the life of the process.
    std::mem::forget(signal);
    let at_start = store.clone();
    let kept = Registration::keep(conn, move |conn| {
        let store = at_start.clone();
        async move {
            let (config, diagnostics) = store.get(&keys::SCHEMA);
            for d in &diagnostics {
                tracing::warn!("keys.toml: {d:?}");
            }
            register(&conn, &config).await
        }
    });
    store.follow(&keys::SCHEMA, move |_| kept.again())
}
