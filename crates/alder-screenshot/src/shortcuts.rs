//! The screenshot keys as KWin global shortcuts (`org.kde.kglobalaccel`), with the chords of
//! `keys.toml`.

use alder_config::areas::keys;
use alder_config::{Config, ConfigStore};
use alder_config_gio::Store;
use alder_shell_model::screenshot::{Target, commands, qt_keys};
use gtk4::gio;
use gtk4::glib;
use gtk4::glib::variant::ToVariant;

const NAME: &str = "org.kde.kglobalaccel";
const COMPONENT: &str = "alder-screenshot";
const PATH: &str = "/component/alder_screenshot";
/// `SetPresent | NoAutoloading`: the file says what the keys are, not what KWin remembers.
const FLAGS: u32 = 2 | 4;

fn call(conn: &gio::DBusConnection, method: &str, args: glib::Variant) -> Result<(), glib::Error> {
    conn.call_sync(
        Some(NAME),
        "/kglobalaccel",
        "org.kde.KGlobalAccel",
        method,
        Some(&args),
        None,
        gio::DBusCallFlags::NONE,
        2000,
        gio::Cancellable::NONE,
    )
    .map(drop)
}

/// How long to wait before telling KWin again, and how often: a session that starts slowly answers
/// late, and keys that were never set stay dead until the next login (#1470).
const RETRY_SECONDS: u32 = 5;
const TRIES: u32 = 60;

/// Register from what `store` holds now, again after a pause while KWin does not take it.
fn register_until_taken(conn: gio::DBusConnection, store: Store, tries: u32) {
    let (config, diagnostics) = store.get(&keys::SCHEMA);
    for d in &diagnostics {
        tracing::warn!("keys.toml: {d:?}");
    }
    let left = tries.saturating_sub(1);
    if !register(&conn, &config) && left > 0 {
        glib::timeout_add_seconds_local_once(RETRY_SECONDS, move || {
            register_until_taken(conn, store, left);
        });
    }
}

/// Tell KWin the chords `config` gives each screenshot command; `none` unbinds it. False if KWin
/// did not take one.
pub fn register(conn: &gio::DBusConnection, config: &Config) -> bool {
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
        let ids = vec![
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
        let done = call(conn, "doRegister", (ids.clone(),).to_variant()).and_then(|()| {
            call(
                conn,
                "setShortcutKeys",
                (ids, sequences, FLAGS).to_variant(),
            )
        });
        if let Err(e) = done {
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
    let _watch = gio::bus_watch_name_on_connection(
        conn,
        NAME,
        gio::BusNameWatcherFlags::NONE,
        move |conn, _, _| register_until_taken(conn, at_start.clone(), TRIES),
        |_, _| {},
    );
    let conn = conn.clone();
    store.follow(&keys::SCHEMA, move |update| {
        register(&conn, &update.config);
    })
}
