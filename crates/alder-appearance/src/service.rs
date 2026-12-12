//! The service: carry out a [`Plan`], keep the choice, answer `dev.alderlinux.Appearance1`.

use std::cell::RefCell;
use std::fs;
use std::process::{Command, Stdio};
use std::rc::Rc;

use alder_appearance_core::{Plan, Preference, Root, Style, decide};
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

/// The user's choice, read from the saved state (defaults when there is none).
pub fn load(tokens: &Tokens) -> Preference {
    let text = state_path()
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default();
    Preference::from_state(&text, tokens)
}

fn save(pref: &Preference) {
    let Some(path) = state_path() else { return };
    let tmp = path.with_extension("new");
    let ok = path.parent().is_some_and(|d| fs::create_dir_all(d).is_ok())
        && fs::write(&tmp, pref.to_state()).is_ok()
        && fs::rename(&tmp, &path).is_ok();
    if !ok {
        eprintln!("alder-appearance: could not save {}", path.display());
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
                    eprintln!("alder-appearance: waiting for a helper: {e}");
                }
            });
        }
        Err(e) => eprintln!("alder-appearance: {program}: {e}"),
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
            Ok(Outcome::Written) => eprintln!("alder-appearance: wrote {}", path.display()),
            Ok(Outcome::WrittenAfterBackup { backup }) => eprintln!(
                "alder-appearance: wrote {}; your own file is kept at {}",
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
            eprintln!("alder-appearance: {}.{}: {e}", s.schema, s.key);
        }
    }
    gio::Settings::sync();
}

/// Carry out everything that follows from `pref`.
pub fn apply(tokens: &Tokens, pref: &Preference) -> Result<(), Error> {
    let plan = decide(tokens, pref).ok_or(Error::UnknownChoice)?;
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
}

type Shared = Rc<RefCell<State>>;

fn portal_values(s: &State) -> Option<alder_appearance_core::PortalValues> {
    decide(&s.tokens, &s.pref).map(|p| p.portal)
}

fn emit(shared: &Shared) {
    let s = shared.borrow();
    let Some(conn) = &s.conn else { return };
    let body = (s.pref.style.as_str(), s.pref.accent.as_str());
    if let Err(e) = conn.emit_signal(None, PATH, IFACE, "Changed", Some(&body.to_variant())) {
        eprintln!("alder-appearance: Changed: {e}");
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
        eprintln!("alder-appearance: PropertiesChanged: {e}");
    }
}

fn set(shared: &Shared, method: &str, value: &str) -> Result<(), String> {
    let mut next = shared.borrow().pref.clone();
    match method {
        "SetStyle" => {
            next.style = Style::parse(value).ok_or(format!("`{value}` is not light or dark"))?
        }
        "SetAccent" => next.accent = value.to_owned(),
        _ => return Err(format!("no method {method}")),
    }
    if !next.is_valid(&shared.borrow().tokens) {
        return Err(format!("`{value}` is not defined by the tokens"));
    }
    if next == shared.borrow().pref {
        return Ok(());
    }
    apply(&shared.borrow().tokens, &next).map_err(|e| e.to_string())?;
    save(&next);
    let before = portal_values(&shared.borrow());
    shared.borrow_mut().pref = next;
    emit(shared);
    let s = shared.borrow();
    if let (Some(conn), Some(before), Some(after)) = (&s.conn, before, portal_values(&s)) {
        crate::portal::announce(conn, &before, &after);
    }
    Ok(())
}

/// Apply the saved choice, then own the bus name and serve until killed.
pub fn serve(tokens: Tokens) -> Result<(), Error> {
    let pref = load(&tokens);
    // Files first: the session waits for the name, so apps find them in place.
    if let Err(e) = apply(&tokens, &pref) {
        eprintln!("alder-appearance: {e}");
    }
    flatpak_access();
    let shared: Shared = Rc::new(RefCell::new(State {
        tokens,
        pref,
        conn: None,
    }));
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
                    Err(e) => inv.return_dbus_error("dev.alderlinux.Appearance1.Error.Invalid", &e),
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
            eprintln!("alder-appearance: register {PATH}: {e}");
        }
    };
    gio::bus_own_name(
        gio::BusType::Session,
        NAME,
        gio::BusNameOwnerFlags::NONE,
        on_acquired,
        |_, name| eprintln!("alder-appearance: owns {name}"),
        |_, name| {
            eprintln!("alder-appearance: lost {name}; exiting");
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
