//! The service: carry out a [`Plan`], follow `appearance.toml`, answer `dev.alderlinux.Appearance1`.

use std::cell::RefCell;
use std::fs;
use std::process::{Command, Stdio};
use std::rc::Rc;

use alder_appearance_core::{Carryover, Plan, Preference, Root, Style, plan};
use alder_config::areas::appearance;
use alder_config::{
    Config, ConfigStore, Diagnostic, Key, Origin, Severity, Source, StoreError, Value,
};
use alder_config_gio::{Followed, Store};
use alder_theme_bridges::Tokens;
use gio::prelude::*;

use crate::{Error, Outcome, config_dir, data_dir, install, state_path};

pub const NAME: &str = "dev.alderlinux.Appearance1";
pub const PATH: &str = "/dev/alderlinux/Appearance1";
const IFACE: &str = "dev.alderlinux.Appearance1";

const XML: &str = r#"<node>
  <interface name="dev.alderlinux.Appearance1">
    <method name="SetStyle"><arg type="s" name="style" direction="in"/></method>
    <method name="SetAccent"><arg type="s" name="name" direction="in"/></method>
    <property name="Style" type="s" access="read"/>
    <property name="Accent" type="s" access="read"/>
    <signal name="Changed">
      <arg type="s" name="style"/><arg type="s" name="accent"/>
    </signal>
  </interface>
</node>"#;

/// The user's choice and the problems with their file, read from `appearance.toml`.
///
/// If the file gives neither style nor accent and the old state file exists, its values are used
/// for this session and written to `appearance.toml` once; the state file is left alone and never
/// written again. If `appearance.toml` is managed (a link into a dotfiles tool) the values are
/// used and nothing is written.
pub fn load(store: &Store, tokens: &Tokens) -> (Preference, Vec<Diagnostic>) {
    let old = state_path().and_then(|p| fs::read_to_string(p).ok());
    load_with(store, tokens, old.as_deref())
}

/// [`load`], with the old state file's text (if there is one) given.
pub fn load_with(
    store: &Store,
    tokens: &Tokens,
    old_state: Option<&str>,
) -> (Preference, Vec<Diagnostic>) {
    let (config, diagnostics) = store.get(&appearance::SCHEMA);
    let mut pref = Preference::from_config(&config, tokens);
    let given = |key| config.origin(key) != Origin::Default;
    if !given(&appearance::STYLE) && !given(&appearance::ACCENT) {
        let old = old_state
            .map(|t| Carryover::parse(t, tokens))
            .unwrap_or_default();
        if !old.is_empty() {
            pref = old.onto(&pref, false, false);
            if let Some(style) = old.style {
                carry(store, &appearance::STYLE, style.as_str());
            }
            if let Some(accent) = &old.accent {
                carry(store, &appearance::ACCENT, accent);
            }
        }
    }
    (pref, diagnostics)
}

fn carry(store: &Store, key: &Key, value: &str) {
    match store.set(&appearance::SCHEMA, key, Value::Text(value.to_owned())) {
        Ok(_) => tracing::info!("carried {} over to appearance.toml", key.path),
        Err(e) => tracing::info!("kept {} for this session only: {e:?}", key.path),
    }
}

/// Run a helper in the background and reap it; a missing helper is not an error.
fn background(program: &str, args: &[&str]) {
    match Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(mut child) => {
            std::thread::spawn(move || {
                if let Err(e) = child.wait() {
                    tracing::warn!("waiting for a helper: {e}");
                }
            });
        }
        Err(e) => tracing::warn!("{program}: {e}"),
    }
}

/// Write the plan's files. Returns what could not be written.
fn write_files(plan: &Plan) -> Vec<Error> {
    let mut errors = Vec::new();
    for f in &plan.files {
        let base = match f.root {
            Root::Config => config_dir(),
            Root::Data => data_dir(),
        };
        let Some(base) = base else {
            errors.push(Error::Io(
                "$HOME".into(),
                std::io::Error::other("no home directory"),
            ));
            continue;
        };
        let path = base.join(f.path);
        match install(&path, &f.text) {
            Ok(Outcome::Unchanged) => {}
            Ok(Outcome::Written) => tracing::info!("wrote {}", path.display()),
            Ok(Outcome::WrittenAfterBackup { backup }) => tracing::info!(
                "wrote {}; your own file is kept at {}",
                path.display(),
                backup.display()
            ),
            Err(e) => errors.push(e),
        }
    }
    errors
}

fn write_settings(plan: &Plan) {
    let Some(source) = gio::SettingsSchemaSource::default() else {
        return;
    };
    for s in &plan.settings {
        let Some(schema) = source.lookup(s.schema, true) else {
            continue;
        };
        if !schema.has_key(s.key) {
            continue;
        }
        let settings = gio::Settings::new(s.schema);
        if settings.string(s.key) != s.value
            && let Err(e) = settings.set_string(s.key, &s.value)
        {
            tracing::warn!("{}.{}: {e}", s.schema, s.key);
        }
    }
    gio::Settings::sync();
}

/// Carry out everything that follows from `pref`.
pub fn apply(tokens: &Tokens, pref: &Preference) -> Result<(), Error> {
    let plan = plan(tokens, pref).ok_or(Error::UnknownChoice)?;
    let errors = write_files(&plan);
    write_settings(&plan);
    // Plasma's own tool makes the scheme current and tells KWin and the services to reload it.
    background("plasma-apply-colorscheme", &[&plan.kde_scheme]);
    match errors.into_iter().next() {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// Make the GTK files readable inside Flatpak sandboxes, read-only. Idempotent.
pub fn flatpak_access() {
    background(
        "flatpak",
        &[
            "override",
            "--user",
            "--filesystem=xdg-config/gtk-4.0:ro",
            "--filesystem=xdg-config/gtk-3.0:ro",
        ],
    );
}

struct State {
    tokens: Tokens,
    pref: Preference,
    conn: Option<gio::DBusConnection>,
    store: Rc<Store>,
    /// The notification about a mistake in the file, while there is one.
    notice: crate::notice::Notice,
    /// Keeps the service following `appearance.toml`.
    following: Option<Followed>,
}

type Shared = Rc<RefCell<State>>;

fn portal_values(s: &State) -> Option<alder_appearance_core::PortalValues> {
    plan(&s.tokens, &s.pref).map(|p| p.portal)
}

fn emit(shared: &Shared) {
    let s = shared.borrow();
    let Some(conn) = &s.conn else { return };
    let body = (s.pref.style.as_str(), s.pref.accent.as_str());
    if let Err(e) = conn.emit_signal(None, PATH, IFACE, "Changed", Some(&body.to_variant())) {
        tracing::warn!("Changed: {e}");
    }
    let changed = glib::VariantDict::new(None);
    changed.insert("Style", s.pref.style.as_str());
    changed.insert("Accent", s.pref.accent.as_str());
    let props = (IFACE, changed.end(), Vec::<String>::new()).to_variant();
    if let Err(e) = conn.emit_signal(
        None,
        PATH,
        "org.freedesktop.DBus.Properties",
        "PropertiesChanged",
        Some(&props),
    ) {
        tracing::warn!("PropertiesChanged: {e}");
    }
}

/// Take a new effective configuration: apply the plan if the choice changed, and tell the bus.
fn take(shared: &Shared, config: &Config) -> Result<(), String> {
    let next = Preference::from_config(config, &shared.borrow().tokens);
    if next == shared.borrow().pref {
        return Ok(());
    }
    apply(&shared.borrow().tokens, &next).map_err(|e| e.to_string())?;
    let before = portal_values(&shared.borrow());
    shared.borrow_mut().pref = next;
    emit(shared);
    let s = shared.borrow();
    if let (Some(conn), Some(before), Some(after)) = (&s.conn, before, portal_values(&s)) {
        crate::portal::announce(conn, &before, &after);
    }
    Ok(())
}

/// What the bus methods answer when `appearance.toml` cannot be written.
fn refusal(e: &StoreError) -> (&'static str, String) {
    match e {
        StoreError::Managed { link, target } => (
            "dev.alderlinux.Appearance1.Error.Managed",
            format!("{link} is managed by a dotfiles tool ({target}); nothing was changed"),
        ),
        StoreError::Unwritable(path) => (
            "dev.alderlinux.Appearance1.Error.Managed",
            format!("{path} cannot be written; nothing was changed"),
        ),
        StoreError::Edit(_) | StoreError::Io(_) => (
            "dev.alderlinux.Appearance1.Error.Failed",
            format!("appearance.toml could not be written: {e:?}"),
        ),
    }
}

/// `SetStyle` and `SetAccent`: an edit of `appearance.toml`, the one path every change takes.
fn set(shared: &Shared, method: &str, value: &str) -> Result<(), (&'static str, String)> {
    const INVALID: &str = "dev.alderlinux.Appearance1.Error.Invalid";
    let key = match method {
        "SetStyle" => {
            if Style::parse(value).is_none() {
                return Err((INVALID, format!("`{value}` is not light or dark")));
            }
            &appearance::STYLE
        }
        "SetAccent" => {
            let known = shared.borrow().tokens.accent(value).is_some();
            if !known {
                return Err((INVALID, format!("`{value}` is not defined by the tokens")));
            }
            &appearance::ACCENT
        }
        _ => return Err((INVALID, format!("no method {method}"))),
    };
    let store = shared.borrow().store.clone();
    store
        .set(&appearance::SCHEMA, key, Value::Text(value.to_owned()))
        .map_err(|e| refusal(&e))?;
    let (config, _) = store.get(&appearance::SCHEMA);
    take(shared, &config).map_err(|e| ("dev.alderlinux.Appearance1.Error.Failed", e))
}

/// The file changed: apply the choice it now gives, and say what is wrong with it, if anything.
fn changed(shared: &Shared, config: &Config, diagnostics: &[Diagnostic]) {
    if let Err(e) = take(shared, config) {
        tracing::warn!("{e}");
    }
    report(shared, diagnostics);
}

fn report(shared: &Shared, diagnostics: &[Diagnostic]) {
    let store = shared.borrow().store.clone();
    let file = store.file(&appearance::SCHEMA, Source::User);
    let mistakes: Vec<Diagnostic> = diagnostics
        .iter()
        .filter(|d| d.severity() == Severity::Error)
        .cloned()
        .collect();
    let text = crate::notice::describe(&file.to_string_lossy(), &mistakes);
    shared.borrow_mut().notice.show(text);
}

/// Apply the choice in `appearance.toml`, then follow the file, own the bus name and serve until killed.
pub fn serve(tokens: Tokens) -> Result<(), Error> {
    let store = Rc::new(Store::open());
    let (pref, diagnostics) = load(&store, &tokens);
    // Files first: the session waits for the name, so apps find them in place.
    if let Err(e) = apply(&tokens, &pref) {
        tracing::warn!("{e}");
    }
    flatpak_access();
    let shared: Shared = Rc::new(RefCell::new(State {
        tokens,
        pref,
        conn: None,
        store: store.clone(),
        notice: crate::notice::Notice::new(),
        following: None,
    }));
    report(&shared, &diagnostics);
    let follower = shared.clone();
    let following = store.follow(&appearance::SCHEMA, move |update| {
        changed(&follower, &update.config, &update.diagnostics);
    });
    shared.borrow_mut().following = Some(following);
    let node = gio::DBusNodeInfo::for_xml(XML).map_err(|e| Error::Other(e.to_string()))?;
    let iface = node
        .lookup_interface(IFACE)
        .ok_or_else(|| Error::Other("interface missing from its own XML".into()))?;
    let for_acquired = shared.clone();
    let on_acquired = move |conn: gio::DBusConnection, _: &str| {
        for_acquired.borrow_mut().conn = Some(conn.clone());
        let for_portal = for_acquired.clone();
        crate::portal::serve(&conn, move || {
            portal_values(&for_portal.borrow()).unwrap_or(alder_appearance_core::PortalValues {
                color_scheme: 0,
                accent: (0.0, 0.0, 0.0),
                contrast: 0,
            })
        });
        let calls = for_acquired.clone();
        let props = for_acquired.clone();
        let reg = conn
            .register_object(PATH, &iface)
            .method_call(move |_c, _sender, _path, _i, method, params, inv| {
                let value = params.get::<(String,)>().map(|(v,)| v).unwrap_or_default();
                match set(&calls, method, &value) {
                    Ok(()) => inv.return_value(None),
                    Err((name, why)) => inv.return_dbus_error(name, &why),
                }
            })
            .property(move |_c, _sender, _path, _i, name| {
                let s = props.borrow();
                match name {
                    "Style" => s.pref.style.as_str().to_variant(),
                    "Accent" => s.pref.accent.to_variant(),
                    _ => "".to_variant(),
                }
            })
            .build();
        if let Err(e) = reg {
            tracing::warn!("register {PATH}: {e}");
        }
    };
    gio::bus_own_name(
        gio::BusType::Session,
        NAME,
        gio::BusNameOwnerFlags::NONE,
        on_acquired,
        |_, name| tracing::info!("owns {name}"),
        |_, name| {
            tracing::error!("lost {name}; exiting");
            std::process::exit(1);
        },
    );
    glib::MainLoop::new(None, false).run();
    Ok(())
}

/// Ask the running service to change one thing. `what` is `style` or `accent`.
pub fn ask(what: &str, value: &str) -> Result<(), String> {
    let method = match what {
        "style" => "SetStyle",
        "accent" => "SetAccent",
        _ => return Err(format!("`{what}` is not style or accent")),
    };
    let conn = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)
        .map_err(|e| e.to_string())?;
    conn.call_sync(
        Some(NAME),
        PATH,
        IFACE,
        method,
        Some(&(value,).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        5000,
        gio::Cancellable::NONE,
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// Open Settings, for the notification's action.
pub fn open_settings() {
    background("systemsettings", &["kcm_colors"]);
}
