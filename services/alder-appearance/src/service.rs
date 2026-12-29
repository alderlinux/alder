//! The service: carry out a [`Plan`], follow `appearance.toml`, answer `dev.alderlinux.Appearance1`.

use std::cell::RefCell;
use std::fs;
use std::process::{Command, Stdio};
use std::rc::Rc;

use alder_appearance_core::{
    Carryover, Inputs, KdeFile, Plan, Preference, Root, Style, decide_all, plan, set_keys,
};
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
    <property name="Frost" type="b" access="read"/>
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
    let mut pref = Preference::from_config_at(&config, tokens, crate::sun::night_now());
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
    background_env(program, args, &[]);
}

static HELPER_WAITERS: std::sync::OnceLock<std::sync::Mutex<Vec<std::thread::JoinHandle<()>>>> =
    std::sync::OnceLock::new();

fn reap_helper_waiters(pool: &std::sync::Mutex<Vec<std::thread::JoinHandle<()>>>) {
    loop {
        let next = pool.lock().ok().and_then(|mut guard| {
            let pos = guard
                .iter()
                .position(std::thread::JoinHandle::is_finished)?;
            Some(guard.swap_remove(pos))
        });
        let Some(handle) = next else {
            break;
        };
        if handle.join().is_err() {
            tracing::warn!("helper waiter thread panicked");
        }
    }
}

/// [`background`] with environment variables set for the helper.
fn background_env(program: &str, args: &[&str], envs: &[(&str, &str)]) {
    match Command::new(program)
        .args(args)
        .envs(envs.iter().copied())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(mut child) => {
            let pool = HELPER_WAITERS.get_or_init(|| std::sync::Mutex::new(Vec::new()));
            reap_helper_waiters(pool);
            let handle = std::thread::spawn(move || {
                if let Err(e) = child.wait() {
                    tracing::warn!("waiting for a helper: {e}");
                }
            });
            if let Ok(mut guard) = pool.lock() {
                guard.push(handle);
            } else if handle.join().is_err() {
                tracing::warn!("helper waiter thread panicked");
            }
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
        // A number key (cursor size, text scaling factor) takes a number, not its text.
        let want = match schema.key(s.key).value_type().as_str() {
            "i" => s.value.parse::<i32>().ok().map(|n| n.to_variant()),
            "u" => s.value.parse::<u32>().ok().map(|n| n.to_variant()),
            "d" => s.value.parse::<f64>().ok().map(|n| n.to_variant()),
            _ => Some(s.value.to_variant()),
        };
        let Some(want) = want else { continue };
        if settings.value(s.key) != want
            && let Err(e) = settings.set_value(s.key, &want)
        {
            tracing::warn!("{}.{}: {e}", s.schema, s.key);
        }
    }
    gio::Settings::sync();
}

/// The plan for `pref` (the colours) and the other areas of `store` (fonts, icons, cursor, windows,
/// keyboard). Nothing derived is read: only the configurations.
pub fn plan_for(store: &Store, tokens: &Tokens, pref: &Preference) -> Result<Plan, Error> {
    let (appearance_config, _) = store.get(&appearance::SCHEMA);
    let (desk_config, _) = store.get(&alder_config::areas::desk::SCHEMA);
    let (input_config, _) = store.get(&alder_config::areas::input::SCHEMA);
    let (power_config, _) = store.get(&alder_config::areas::power::SCHEMA);
    let inputs = Inputs {
        power: &power_config,
        appearance: &appearance_config,
        desk: &desk_config,
        input: &input_config,
    };
    let mut all = decide_all(tokens, &inputs).ok_or(Error::UnknownChoice)?;
    // `pref` may carry a choice that could not be written to a managed file: its colours win.
    let colours = plan(tokens, pref).ok_or(Error::UnknownChoice)?;
    let (files, settings) = (colours.files.len(), colours.settings.len());
    all.files.splice(..files, colours.files);
    all.settings.splice(..settings, colours.settings);
    all.kde_scheme = colours.kde_scheme;
    all.portal = colours.portal;
    Ok(all)
}

/// Where a shared KDE file is: in the configuration folder.
fn kde_path(file: KdeFile) -> Option<std::path::PathBuf> {
    config_dir().map(|d| d.join(file.name()))
}

/// Set the plan's named keys in KDE's shared files, and nothing else in them. A link is written
/// through to its target, never replaced. Returns the files that changed.
fn write_keys(plan: &Plan) -> Vec<KdeFile> {
    let mut changed = Vec::new();
    let mut files: Vec<KdeFile> = plan.keys.iter().map(|k| k.file).collect();
    files.dedup();
    files.sort_by_key(|f| f.name());
    files.dedup();
    for file in files {
        let Some(path) = kde_path(file) else { continue };
        let target = fs::canonicalize(&path).unwrap_or(path);
        let old = fs::read_to_string(&target).unwrap_or_default();
        let writes: Vec<_> = plan.keys.iter().filter(|k| k.file == file).collect();
        let new = set_keys(&old, &writes);
        if new == old {
            continue;
        }
        let tmp = target.with_extension("alder-new");
        let done = fs::write(&tmp, &new).and_then(|()| fs::rename(&tmp, &target));
        match done {
            Ok(()) => changed.push(file),
            Err(e) => tracing::warn!("{}: {e}", target.display()),
        }
    }
    changed
}

/// Tell KWin and running KDE apps that these files changed (the probe: KWin picks `kwinrc` up
/// only on `reconfigure`).
fn announce(changed: &[KdeFile], plan: &Plan) {
    let Ok(conn) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else {
        return;
    };
    if changed.contains(&KdeFile::Kwinrc)
        || changed.contains(&KdeFile::Kcminputrc)
        || changed.contains(&KdeFile::Kxkbrc)
    {
        conn.call(
            Some("org.kde.KWin"),
            "/KWin",
            "org.kde.KWin",
            "reconfigure",
            None,
            None,
            gio::DBusCallFlags::NONE,
            2000,
            gio::Cancellable::NONE,
            |reply| {
                if let Err(e) = reply {
                    tracing::warn!("KWin reconfigure: {e}");
                }
            },
        );
    }
    // PowerDevil reads its file again only when told to.
    if changed.contains(&KdeFile::Powerdevilrc) {
        for method in ["reparseConfiguration", "refreshStatus"] {
            conn.call(
                Some("org.kde.Solid.PowerManagement"),
                "/org/kde/Solid/PowerManagement",
                "org.kde.Solid.PowerManagement",
                method,
                None,
                None,
                gio::DBusCallFlags::NONE,
                2000,
                gio::Cancellable::NONE,
                |reply| {
                    // Not running is fine: it reads the file when it starts.
                    if let Err(e) = reply {
                        tracing::debug!("PowerDevil: {e}");
                    }
                },
            );
        }
    }
    // KDE's own change notice, which KWin's keyboard layouts (and any KConfigWatcher) listen
    // for: a write by hand is silent. It names the group and the keys of each changed file.
    for file in changed {
        let mut groups: std::collections::BTreeMap<String, Vec<Vec<u8>>> =
            std::collections::BTreeMap::new();
        for k in plan.keys.iter().filter(|k| k.file == *file) {
            groups
                .entry(k.group.to_owned())
                .or_default()
                .push(k.key.as_bytes().to_vec());
        }
        if let Err(e) = conn.emit_signal(
            None,
            &format!("/{}", file.name()),
            "org.kde.kconfig.notify",
            "ConfigChanged",
            Some(&(groups,).to_variant()),
        ) {
            tracing::warn!("ConfigChanged {}: {e}", file.name());
        }
    }
    // KGlobalSettings change types: fonts 1, icons 4, cursor 5.
    let kinds: &[i32] = if changed.contains(&KdeFile::Kdeglobals) {
        &[1, 4]
    } else {
        &[]
    };
    let cursor: &[i32] = if changed.contains(&KdeFile::Kcminputrc) {
        &[5]
    } else {
        &[]
    };
    for kind in kinds.iter().chain(cursor) {
        if let Err(e) = conn.emit_signal(
            None,
            "/KGlobalSettings",
            "org.kde.KGlobalSettings",
            "notifyChange",
            Some(&(*kind, 0i32).to_variant()),
        ) {
            tracing::warn!("notifyChange: {e}");
        }
    }
}

/// Carry out a plan: the generated files, the GNOME keys, the named keys in KDE's files, and the
/// KDE colour scheme if it differs from `before`.
pub fn apply_plan(plan: &Plan, before: Option<&Plan>) -> Result<(), Error> {
    if before == Some(plan) {
        return Ok(());
    }
    let errors = write_files(plan);
    write_settings(plan);
    let changed = write_keys(plan);
    if !changed.is_empty() {
        announce(&changed, plan);
    }
    // Plasma's own tool makes the scheme current and tells KWin and the services to reload it.
    let colours = |p: &Plan| {
        (
            p.kde_scheme.clone(),
            p.files
                .iter()
                .find(|f| f.root == Root::Data)
                .map(|f| f.text.clone()),
        )
    };
    if before.is_none_or(|b| colours(b) != colours(plan)) {
        // The service starts before the compositor (apps must find the files in place), so it has no
        // `WAYLAND_DISPLAY`, and the tool, a Qt application, aborts looking for a display (#215).
        // It only writes `kdeglobals` and sends D-Bus notices: it needs no screen.
        background_env(
            "plasma-apply-colorscheme",
            &[&plan.kde_scheme],
            &[("QT_QPA_PLATFORM", "offscreen")],
        );
    }
    match errors.into_iter().next() {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// Carry out everything that follows from `pref` and the other areas of `store`.
pub fn apply(store: &Store, tokens: &Tokens, pref: &Preference) -> Result<(), Error> {
    apply_plan(&plan_for(store, tokens, pref)?, None)
}

/// Where the real `kdeglobals` lives, below the data directory: derived output in a directory of
/// its own, so a Flatpak sandbox can follow it (see [`link_kdeglobals`]). Not under
/// `~/.config/alder`, which holds only the user's own files and is what their dotfiles back up.
const KDEGLOBALS_DIR: &str = "alder/kde";

/// The directory of the real `kdeglobals`, given the data directory.
fn kdeglobals_dir(data: &std::path::Path) -> std::path::PathBuf {
    data.join(KDEGLOBALS_DIR)
}

/// Make `~/.config/kdeglobals` a link to `kdeglobals` in `dir` (see [`kdeglobals_dir`]).
///
/// A Flatpak shares one file by binding its inode, and `kdeglobals` is replaced by rename (by this
/// service and by `plasma-apply-colorscheme`), so a running sandbox would read the colours it
/// started with for ever: a KDE app open during a light/dark switch repainted only the parts that
/// came through the Settings portal. A directory is shared live. Writers follow the link, so the
/// file is still written where KDE expects it. A link the user made elsewhere is left alone.
fn link_kdeglobals(config: &std::path::Path, dir: &std::path::Path) -> std::io::Result<()> {
    let link = config.join("kdeglobals");
    let real = dir.join("kdeglobals");
    match fs::symlink_metadata(&link) {
        Ok(meta) if meta.file_type().is_symlink() => return Ok(()),
        Ok(_) => {
            fs::create_dir_all(dir)?;
            fs::rename(&link, &real)?;
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => fs::create_dir_all(dir)?,
        Err(e) => return Err(e),
    }
    // The link never dangles: `write_keys` resolves it, and a dangling one would be replaced by a
    // regular file on the first write.
    fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(&real)?;
    std::os::unix::fs::symlink(&real, &link)
}

/// Make the GTK files, and `kdeglobals` for Qt apps, readable inside Flatpak sandboxes, read-only.
/// Idempotent.
pub fn flatpak_access() {
    let mut args = vec![
        "override".to_owned(),
        "--user".to_owned(),
        "--filesystem=xdg-config/gtk-4.0:ro".to_owned(),
        "--filesystem=xdg-config/gtk-3.0:ro".to_owned(),
        // Qt apps in Flatpak read the colour scheme, fonts and icons from `kdeglobals` (KDE's own
        // apps ask for it themselves; this covers every other Qt app). The file is shared as a
        // directory and found through XDG_CONFIG_DIRS, because the single-file grant the apps
        // would otherwise get goes stale at the first rename (see `link_kdeglobals`).
        format!("--filesystem=xdg-data/{KDEGLOBALS_DIR}:ro"),
        "--nofilesystem=xdg-config/kdeglobals".to_owned(),
    ];
    if let Some(dir) = data_dir() {
        args.push(format!(
            "--env=XDG_CONFIG_DIRS=/app/etc/xdg:/etc/xdg:{}",
            kdeglobals_dir(&dir).display()
        ));
    }
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    background("flatpak", &args);
}

struct State {
    tokens: Tokens,
    pref: Preference,
    /// `frost` of `appearance.toml`: whether the shell may draw its surfaces translucent. Nothing
    /// is derived from it; the shell reads it here.
    frost: bool,
    conn: Option<gio::DBusConnection>,
    store: Rc<Store>,
    /// The notification about a mistake in the file, while there is one.
    notice: crate::notice::Notice,
    /// Keeps the service following the areas it derives from.
    following: Vec<Followed>,
    /// The plan last carried out.
    applied: Option<Plan>,
    /// Daylight check timer, armed only while `style = "auto"` (#1459).
    sun_timer: Option<glib::SourceId>,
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
    let (style, accent) = (s.pref.style.as_str(), s.pref.accent.clone());
    drop(s);
    emit_properties(shared, |changed| {
        changed.insert("Style", style);
        changed.insert("Accent", accent);
    });
}

fn emit_properties(shared: &Shared, fill: impl FnOnce(&glib::VariantDict)) {
    let s = shared.borrow();
    let Some(conn) = &s.conn else { return };
    let changed = glib::VariantDict::new(None);
    fill(&changed);
    let props = properties_changed(changed.end());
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

/// The arguments of `PropertiesChanged`, `(sa{sv}as)`. A tuple built from the dictionary as a
/// Rust value would wrap it in a variant.
fn properties_changed(changed: glib::Variant) -> glib::Variant {
    glib::Variant::tuple_from_iter([
        IFACE.to_variant(),
        changed,
        Vec::<String>::new().to_variant(),
    ])
}

/// Take a new effective configuration: apply the plan if the choice changed, and tell the bus.
fn take(shared: &Shared, config: &Config) -> Result<(), String> {
    sync_sun_timer(shared, appearance::follows_sun(config));
    let next = Preference::from_config_at(config, &shared.borrow().tokens, crate::sun::night_now());
    let store = shared.borrow().store.clone();
    let planned = plan_for(&store, &shared.borrow().tokens, &next).map_err(|e| e.to_string())?;
    let before_plan = shared.borrow().applied.clone();
    apply_plan(&planned, before_plan.as_ref()).map_err(|e| e.to_string())?;
    shared.borrow_mut().applied = Some(planned);
    let frost = appearance::frost(config);
    if frost != shared.borrow().frost {
        shared.borrow_mut().frost = frost;
        emit_properties(shared, |changed| changed.insert("Frost", frost));
    }
    if next == shared.borrow().pref {
        return Ok(());
    }
    let before = portal_values(&shared.borrow());
    shared.borrow_mut().pref = next;
    emit(shared);
    let s = shared.borrow();
    if let (Some(conn), Some(before), Some(after)) = (&s.conn, before, portal_values(&s)) {
        crate::portal::announce(conn, &before, &after);
    }
    Ok(())
}

/// Arm the 60s daylight check timer only while `style = "auto"` (#1459).
fn sync_sun_timer(shared: &Shared, follows_sun: bool) {
    if follows_sun {
        if shared.borrow().sun_timer.is_some() {
            return;
        }
        let sun = shared.clone();
        let id = glib::timeout_add_seconds_local(60, move || {
            let store = sun.borrow().store.clone();
            let (config, _) = store.get(&appearance::SCHEMA);
            if !appearance::follows_sun(&config) {
                sun.borrow_mut().sun_timer = None;
                return glib::ControlFlow::Break;
            }
            sun_tick(&sun);
            glib::ControlFlow::Continue
        });
        shared.borrow_mut().sun_timer = Some(id);
    } else {
        let timer = shared.borrow_mut().sun_timer.take();
        if let Some(id) = timer {
            id.remove();
        }
    }
}

/// With `style = "auto"`, switch when the sun's answer changed since the style was last applied.
fn sun_tick(shared: &Shared) {
    let store = shared.borrow().store.clone();
    let (config, _) = store.get(&appearance::SCHEMA);
    if !appearance::follows_sun(&config) {
        return;
    }
    let night = crate::sun::night_now();
    let want = Preference::from_config_at(&config, &shared.borrow().tokens, night).style;
    if want != shared.borrow().pref.style
        && let Err(e) = take(shared, &config)
    {
        tracing::warn!("{e}");
    }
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
            if Style::parse(value).is_none() && value != "auto" {
                return Err((INVALID, format!("`{value}` is not light, dark or auto")));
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

/// Where the keys Alder last set on devices are remembered, so a key removed while the service
/// was off still reverts at the next start.
fn applied_path() -> std::path::PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::Path::new(&h).join(".local/state")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("alder").join("input-applied")
}

fn applied_keys() -> std::collections::BTreeSet<String> {
    std::fs::read_to_string(applied_path())
        .map(|t| t.lines().map(str::to_owned).collect())
        .unwrap_or_default()
}

fn remember_applied(keys: &std::collections::BTreeSet<String>) {
    let path = applied_path();
    if let Some(dir) = path.parent()
        && let Err(e) = std::fs::create_dir_all(dir)
    {
        tracing::info!("could not make {}: {e}", dir.display());
    }
    let text: Vec<&str> = keys.iter().map(String::as_str).collect();
    if let Err(e) = std::fs::write(&path, text.join("\n")) {
        tracing::info!("could not remember the applied input keys: {e}");
    }
}

/// Set what `input.toml` asks of every pointer and touchpad KWin has (#669).
fn apply_devices(store: &Store) {
    let Ok(conn) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else {
        return;
    };
    let port = crate::kwin_input::KwinDevices::new(conn, Some("org.kde.KWin"));
    let (config, _) = store.get(&alder_config::areas::input::SCHEMA);
    let before = applied_keys();
    match alder_appearance_core::devices::apply_remembering(&port, &config, &before) {
        Ok((n, remember)) => {
            if n > 0 {
                tracing::info!("set {n} input device properties");
            }
            remember_applied(&remember);
        }
        Err(e) => tracing::info!("input devices: {e:?}"),
    }
}

/// Apply again whenever KWin announces a device, so one plugged in later gets the settings.
fn watch_devices(store: Rc<Store>) {
    let Ok(conn) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else {
        return;
    };
    let subscription = conn.subscribe_to_signal(
        Some("org.kde.KWin"),
        Some("org.kde.KWin.InputDeviceManager"),
        Some("deviceAdded"),
        Some(crate::kwin_input::MANAGER_PATH),
        None,
        gio::DBusSignalFlags::NONE,
        move |_| {
            let store = store.clone();
            // The device's properties are there a moment after the announcement.
            glib::timeout_add_local_once(std::time::Duration::from_millis(300), move || {
                apply_devices(&store);
            });
        },
    );
    // Held for the life of the process.
    std::mem::forget(subscription);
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
    if let (Some(config), Some(data)) = (config_dir(), data_dir())
        && let Err(e) = link_kdeglobals(&config, &kdeglobals_dir(&data))
    {
        tracing::warn!("kdeglobals link: {e}");
    }
    // Files first: the session waits for the name, so apps find them in place.
    let first = plan_for(&store, &tokens, &pref);
    if let Err(e) = first
        .as_ref()
        .map_err(ToString::to_string)
        .and_then(|p| apply_plan(p, None).map_err(|e| e.to_string()))
    {
        tracing::warn!("{e}");
    }
    flatpak_access();
    let initial_config = store.get(&appearance::SCHEMA).0;
    let shared: Shared = Rc::new(RefCell::new(State {
        tokens,
        pref,
        frost: appearance::frost(&initial_config),
        conn: None,
        store: store.clone(),
        notice: crate::notice::Notice::new(),
        following: Vec::new(),
        applied: first.ok(),
        sun_timer: None,
    }));
    report(&shared, &diagnostics);
    let follower = shared.clone();
    let following = store.follow(&appearance::SCHEMA, move |update| {
        changed(&follower, &update.config, &update.diagnostics);
    });
    shared.borrow_mut().following.push(following);
    apply_devices(&store);
    watch_devices(store.clone());
    // The desk's and the input's areas feed the same plan: a change there is derived too.
    for schema in [
        &alder_config::areas::desk::SCHEMA,
        &alder_config::areas::input::SCHEMA,
        &alder_config::areas::power::SCHEMA,
    ] {
        let follower = shared.clone();
        let followed = store.follow(schema, move |_| {
            let store = follower.borrow().store.clone();
            let (config, _) = store.get(&appearance::SCHEMA);
            if let Err(e) = take(&follower, &config) {
                tracing::warn!("{e}");
            }
            apply_devices(&store);
        });
        shared.borrow_mut().following.push(followed);
    }
    let node = gio::DBusNodeInfo::for_xml(XML).map_err(|e| Error::Other(e.to_string()))?;
    let iface = node
        .lookup_interface(IFACE)
        .ok_or_else(|| Error::Other("interface missing from its own XML".into()))?;
    let for_acquired = shared.clone();
    let on_acquired = move |conn: gio::DBusConnection, _: &str| {
        for_acquired.borrow_mut().conn = Some(conn.clone());
        let for_portal = for_acquired.clone();
        crate::portal::serve(&conn, kde_path(KdeFile::Kdeglobals), move || {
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
                    "Frost" => s.frost.to_variant(),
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
    // `style = "auto"` changes with the sun: only arm the 60s timer while `style = "auto"` (#1459).
    sync_sun_timer(&shared, appearance::follows_sun(&initial_config));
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
    background("alder-settings", &["--page", "appearance"]);
}

#[cfg(test)]
mod signal_tests {
    use super::*;

    #[test]
    fn properties_changed_has_the_standard_signature() {
        let changed = glib::VariantDict::new(None);
        changed.insert("Frost", false);
        let signal = properties_changed(changed.end());
        assert_eq!(signal.type_().as_str(), "(sa{sv}as)");
    }

    #[test]
    fn sun_timer_is_only_armed_when_following_the_sun() {
        let ctx = glib::MainContext::new();
        ctx.with_thread_default(|| {
            let tokens = Tokens::load().expect("tokens");
            let tmp = tempfile::tempdir().expect("tempdir");
            let store = Rc::new(Store::at(
                tmp.path().join("user"),
                tmp.path().join("defaults"),
                tmp.path().join("policy"),
            ));
            let pref =
                Preference::from_config_at(&store.get(&appearance::SCHEMA).0, &tokens, false);
            let shared: Shared = Rc::new(RefCell::new(State {
                tokens,
                pref,
                frost: true,
                conn: None,
                store,
                notice: crate::notice::Notice::new(),
                following: Vec::new(),
                applied: None,
                sun_timer: None,
            }));
            sync_sun_timer(&shared, false);
            assert!(shared.borrow().sun_timer.is_none());
            sync_sun_timer(&shared, true);
            assert!(shared.borrow().sun_timer.is_some());
            sync_sun_timer(&shared, true);
            assert!(shared.borrow().sun_timer.is_some());
            sync_sun_timer(&shared, false);
            assert!(shared.borrow().sun_timer.is_none());
        })
        .expect("thread default context");
    }
}

#[cfg(test)]
mod link_tests {
    use super::*;

    #[test]
    fn a_regular_file_moves_into_the_directory_and_is_linked_to() {
        let tmp = tempfile::tempdir().unwrap();
        let conf = tmp.path().join("config");
        fs::create_dir_all(&conf).unwrap();
        let dir = kdeglobals_dir(&tmp.path().join("data"));
        fs::write(conf.join("kdeglobals"), "[General]\nColorScheme=A\n").unwrap();
        link_kdeglobals(&conf, &dir).unwrap();
        let link = conf.join("kdeglobals");
        assert!(
            fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(
            fs::read_to_string(&link).unwrap(),
            "[General]\nColorScheme=A\n"
        );
        assert!(dir.join("kdeglobals").is_file());
    }

    #[test]
    fn a_missing_file_gets_the_directory_and_a_link_and_a_second_run_changes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let conf = tmp.path().join("config");
        fs::create_dir_all(&conf).unwrap();
        let dir = kdeglobals_dir(&tmp.path().join("data"));
        link_kdeglobals(&conf, &dir).unwrap();
        link_kdeglobals(&conf, &dir).unwrap();
        let target = fs::read_link(conf.join("kdeglobals")).unwrap();
        assert_eq!(target, dir.join("kdeglobals"));
        // What `write_keys` resolves before it renames over the file.
        assert_eq!(
            fs::canonicalize(conf.join("kdeglobals")).unwrap(),
            fs::canonicalize(dir.join("kdeglobals")).unwrap()
        );
    }

    #[test]
    fn a_link_the_user_made_is_left_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let conf = tmp.path().join("config");
        fs::create_dir_all(&conf).unwrap();
        let dir = kdeglobals_dir(&tmp.path().join("data"));
        std::os::unix::fs::symlink("elsewhere", conf.join("kdeglobals")).unwrap();
        link_kdeglobals(&conf, &dir).unwrap();
        assert_eq!(
            fs::read_link(conf.join("kdeglobals")).unwrap(),
            std::path::Path::new("elsewhere")
        );
    }
}
