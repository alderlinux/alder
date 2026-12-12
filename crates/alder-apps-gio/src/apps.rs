use alder_apps::{AppEntry, Apps, AppsError, Change, MimeType, Origin, Subscription, parse_entry};
use alder_domain::AppId;
use gio::prelude::*;
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::files;

const DEFAULTS: &str = "Default Applications";

/// The start of a link-scheme type.
const SCHEME_PREFIX: &str = "x-scheme-handler/";

/// The directories the adapter reads. Every one is a parameter so a test can point them at a
/// temporary directory; [`Dirs::from_environment`] reads the XDG variables.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dirs {
    /// The `applications` directories, most specific first (the user's, then each system one).
    pub applications: Vec<PathBuf>,
    /// The user's configuration directory (`$XDG_CONFIG_HOME`): `mimeapps.list`,
    /// `xdg-terminals.list` and `autostart/`.
    pub config_home: PathBuf,
    /// The system configuration directories (`$XDG_CONFIG_DIRS`), most specific first.
    pub config_dirs: Vec<PathBuf>,
    /// The desktops this session is (`$XDG_CURRENT_DESKTOP`, split on `:`). An entry that says
    /// `OnlyShowIn` without one of them, or `NotShowIn` with one, is not shown. Empty: no entry
    /// is hidden by this.
    pub desktops: Vec<String>,
}

impl Dirs {
    /// From `XDG_DATA_HOME`, `XDG_DATA_DIRS`, `XDG_CONFIG_HOME` and `XDG_CONFIG_DIRS`, with the
    /// specification's defaults. Also the Flatpak export directories, which the data directories
    /// of a session name.
    pub fn from_environment() -> Self {
        let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty());
        let home = env("HOME").map(PathBuf::from).unwrap_or_default();
        let data_home = env("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".local/share"));
        let data_dirs = env("XDG_DATA_DIRS")
            .map(|v| std::env::split_paths(&v).collect::<Vec<_>>())
            .unwrap_or_else(|| vec!["/usr/local/share".into(), "/usr/share".into()]);
        let config_home = env("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"));
        let config_dirs = env("XDG_CONFIG_DIRS")
            .map(|v| std::env::split_paths(&v).collect::<Vec<_>>())
            .unwrap_or_else(|| vec!["/etc/xdg".into()]);
        let mut applications = vec![data_home.join("applications")];
        applications.extend(data_dirs.iter().map(|d| d.join("applications")));
        let desktops = env("XDG_CURRENT_DESKTOP")
            .map(|v| {
                v.to_string_lossy()
                    .split(':')
                    .filter(|d| !d.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        Self {
            applications,
            config_home,
            config_dirs,
            desktops,
        }
    }

    fn config_files(&self, name: &str) -> Vec<PathBuf> {
        std::iter::once(&self.config_home)
            .chain(self.config_dirs.iter())
            .map(|d| d.join(name))
            .collect()
    }

    /// Where a default terminal is named, first to last: the configuration directories, then the
    /// data directories' `xdg-terminal-exec/xdg-terminals.list` (the specification's place for a
    /// distribution's list, which the image ships) and the older `xdg-terminals.list` beside the
    /// applications.
    fn terminal_lists(&self) -> Vec<PathBuf> {
        let mut lists = self.config_files("xdg-terminals.list");
        for data in self.applications.iter().filter_map(|a| a.parent()) {
            lists.push(data.join("xdg-terminal-exec/xdg-terminals.list"));
            lists.push(data.join("xdg-terminals.list"));
        }
        lists
    }

    fn autostart_dirs(&self) -> Vec<PathBuf> {
        std::iter::once(&self.config_home)
            .chain(self.config_dirs.iter())
            .map(|d| d.join("autostart"))
            .collect()
    }
}

/// An entry and the file it came from.
struct Found {
    entry: AppEntry,
    file: PathBuf,
}

/// What the watchers compare: the entries, and the app that opens each type.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Observed {
    entries: Vec<AppEntry>,
    defaults: Vec<(MimeType, AppId)>,
    startup: Vec<AppId>,
}

type Callback = Rc<dyn Fn(&Change)>;

#[derive(Default)]
struct Watch {
    last: Option<Observed>,
    listeners: Vec<(u64, Callback)>,
    next: u64,
}

/// [`Apps`] over the XDG directories: desktop entries, `mimeapps.list`, `xdg-terminals.list` and
/// the autostart directory. Nothing is cached; every call reads the files, so it is as fresh as
/// the disk. Changes announced to watchers come from file monitors, which need the thread's GLib
/// main loop, and from this instance's own setters.
pub struct GioApps {
    dirs: Dirs,
    watch: Rc<RefCell<Watch>>,
}

fn unavailable(what: &str, e: &io::Error) -> AppsError {
    AppsError::Unavailable(format!("{what}: {e}"))
}

fn read(path: &Path) -> Result<String, io::Error> {
    match fs::read_to_string(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        other => other,
    }
}

/// Writes `text` to `path` by writing a sibling and renaming it over, so a reader never sees half.
fn write_atomic(path: &Path, text: &str) -> Result<(), io::Error> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("alder-tmp");
    fs::write(&tmp, text)?;
    fs::rename(&tmp, path)
}

impl GioApps {
    /// Reads the directories `dirs` names.
    pub fn new(dirs: Dirs) -> Self {
        Self {
            dirs,
            watch: Rc::default(),
        }
    }

    fn scan(&self) -> Vec<Found> {
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut out = Vec::new();
        for root in &self.dirs.applications {
            let mut stack = vec![root.clone()];
            while let Some(dir) = stack.pop() {
                let Ok(rd) = fs::read_dir(&dir) else { continue };
                let mut items: Vec<_> = rd.filter_map(Result::ok).collect();
                items.sort_by_key(|e| e.file_name());
                for item in items {
                    let path = item.path();
                    if path.is_dir() {
                        stack.push(path);
                        continue;
                    }
                    let Some(rel) = path
                        .strip_prefix(root)
                        .ok()
                        .and_then(|p| p.to_str())
                        .and_then(files::entry_id)
                    else {
                        continue;
                    };
                    if !seen.insert(rel.clone()) {
                        continue;
                    }
                    let Ok(text) = fs::read_to_string(&path) else {
                        continue;
                    };
                    if let Some(mut entry) = parse_entry(&rel, &text) {
                        entry.shown = entry.shown && files::shown_in(&text, &self.dirs.desktops);
                        let flatpak = path.components().any(|c| c.as_os_str() == "exports");
                        if flatpak && entry.origin == Origin::Host {
                            entry.origin = Origin::Flatpak;
                        }
                        out.push(Found { entry, file: path });
                    }
                }
            }
        }
        out.sort_by(|a, b| {
            let key = |f: &Found| (f.entry.name.to_lowercase(), f.entry.id.as_str().to_owned());
            key(a).cmp(&key(b))
        });
        out
    }

    fn mimeapps(&self) -> String {
        self.dirs
            .config_files("mimeapps.list")
            .iter()
            .filter_map(|p| fs::read_to_string(p).ok())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn handlers(&self, found: &[Found], mime: &MimeType) -> Vec<AppEntry> {
        let mut hs: Vec<AppEntry> = found
            .iter()
            .filter(|f| f.entry.shown && f.entry.opens(mime))
            .map(|f| f.entry.clone())
            .collect();
        let chosen = files::listed(&self.mimeapps(), DEFAULTS, mime.as_str());
        let first = chosen
            .iter()
            .find_map(|id| hs.iter().position(|e| e.id.as_str() == id));
        if let Some(pos) = first {
            let e = hs.remove(pos);
            hs.insert(0, e);
        }
        hs
    }

    fn startup_ids(&self) -> Vec<String> {
        // A user file overrides a system one of the same name; `Hidden=true` removes it.
        let mut state: Vec<(String, bool)> = Vec::new();
        for dir in self.dirs.autostart_dirs() {
            let Ok(rd) = fs::read_dir(&dir) else { continue };
            let mut items: Vec<_> = rd.filter_map(Result::ok).collect();
            items.sort_by_key(|e| e.file_name());
            for item in items {
                let name = item.file_name().to_string_lossy().into_owned();
                let Some(id) = files::entry_id(&name) else {
                    continue;
                };
                if state.iter().any(|(i, _)| *i == id) {
                    continue;
                }
                let text = fs::read_to_string(item.path()).unwrap_or_default();
                let hidden = text.lines().any(|l| l.trim() == "Hidden=true");
                state.push((id, !hidden));
            }
        }
        state
            .into_iter()
            .filter(|(_, on)| *on)
            .map(|(i, _)| i)
            .collect()
    }

    fn observe(&self) -> Observed {
        let found = self.scan();
        let mut mimes: BTreeSet<MimeType> = BTreeSet::new();
        for f in &found {
            mimes.extend(f.entry.mime_types.iter().cloned());
        }
        let defaults = mimes
            .iter()
            .filter_map(|m| {
                self.handlers(&found, m)
                    .into_iter()
                    .next()
                    .map(|e| (m.clone(), e.id))
            })
            .collect();
        let ids = self.startup_ids();
        Observed {
            startup: found
                .iter()
                .filter(|f| ids.iter().any(|i| i == f.entry.id.as_str()))
                .map(|f| f.entry.id.clone())
                .collect(),
            entries: found.into_iter().map(|f| f.entry).collect(),
            defaults,
        }
    }

    /// Compares the disk with what was last seen and announces the difference. Called after this
    /// instance's own changes and by the file monitors.
    fn refresh(&self) {
        let now = self.observe();
        let (before, listeners): (Option<Observed>, Vec<Callback>) = {
            let mut w = self.watch.borrow_mut();
            let before = w.last.replace(now.clone());
            (
                before,
                w.listeners.iter().map(|(_, f)| Rc::clone(f)).collect(),
            )
        };
        let Some(before) = before else { return };
        for change in diff(&before, &now) {
            for f in &listeners {
                f(&change);
            }
        }
    }

    fn require(&self, found: &[Found], app: &AppId) -> Result<AppEntry, AppsError> {
        found
            .iter()
            .find(|f| &f.entry.id == app)
            .map(|f| f.entry.clone())
            .ok_or_else(|| AppsError::UnknownApp(app.clone()))
    }
}

/// What changed between two observations, in a stable order: removals, installs, updates, then
/// default and startup changes.
fn diff(before: &Observed, after: &Observed) -> Vec<Change> {
    let mut out = Vec::new();
    let find = |o: &'_ Observed, id: &AppId| o.entries.iter().find(|e| &e.id == id).cloned();
    for e in &before.entries {
        if find(after, &e.id).is_none() {
            out.push(Change::Removed(e.id.clone()));
        }
    }
    for e in &after.entries {
        match find(before, &e.id) {
            None => out.push(Change::Installed(e.id.clone())),
            Some(old) if old != *e => out.push(Change::Updated(e.id.clone())),
            Some(_) => {}
        }
    }
    let mimes: BTreeSet<&MimeType> = before
        .defaults
        .iter()
        .chain(after.defaults.iter())
        .map(|(m, _)| m)
        .collect();
    for m in mimes {
        let of = |o: &Observed| {
            o.defaults
                .iter()
                .find(|(x, _)| x == m)
                .map(|(_, a)| a.clone())
        };
        if of(before) != of(after) {
            out.push(Change::DefaultChanged(m.clone()));
        }
    }
    let ids: BTreeSet<&AppId> = before.startup.iter().chain(after.startup.iter()).collect();
    for id in ids {
        if before.startup.contains(id) != after.startup.contains(id) {
            out.push(Change::StartupChanged(id.clone()));
        }
    }
    out
}

impl Apps for GioApps {
    fn list(&self) -> Result<Vec<AppEntry>, AppsError> {
        Ok(self.scan().into_iter().map(|f| f.entry).collect())
    }

    fn handlers_for(&self, mime: &MimeType) -> Result<Vec<AppEntry>, AppsError> {
        Ok(self.handlers(&self.scan(), mime))
    }

    fn default_for(&self, mime: &MimeType) -> Result<Option<AppEntry>, AppsError> {
        let found = self.scan();
        if let Some(app) = self.handlers(&found, mime).into_iter().next() {
            return Ok(Some(app));
        }
        // A link scheme is handled by an entry that is hidden by design (Flatpak VS Code's
        // `com.visualstudio.code-url-handler`: `NoDisplay=true`): it still is the handler.
        if mime.as_str().starts_with(SCHEME_PREFIX) {
            return Ok(found.into_iter().map(|f| f.entry).find(|e| e.opens(mime)));
        }
        Ok(None)
    }

    fn set_default(&self, mime: &MimeType, app: &AppId) -> Result<(), AppsError> {
        let found = self.scan();
        let entry = self.require(&found, app)?;
        if !(entry.shown && entry.opens(mime)) {
            return Err(AppsError::NotAHandler {
                app: app.clone(),
                mime: mime.clone(),
            });
        }
        let path = self.dirs.config_home.join("mimeapps.list");
        let text = read(&path).map_err(|e| unavailable("mimeapps.list", &e))?;
        let out = files::with_default(&text, DEFAULTS, mime.as_str(), app.as_str());
        if out != text {
            write_atomic(&path, &out)
                .map_err(|e| AppsError::Refused(format!("mimeapps.list: {e}")))?;
        }
        self.refresh();
        Ok(())
    }

    fn default_terminal(&self) -> Result<Option<AppEntry>, AppsError> {
        let found = self.scan();
        for path in self.dirs.terminal_lists() {
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            for id in files::terminal_ids(&text) {
                if let Some(f) = found.iter().find(|f| f.entry.id.as_str() == id) {
                    return Ok(Some(f.entry.clone()));
                }
            }
        }
        Ok(None)
    }

    fn startup(&self) -> Result<Vec<AppEntry>, AppsError> {
        let ids = self.startup_ids();
        Ok(self
            .scan()
            .into_iter()
            .map(|f| f.entry)
            .filter(|e| ids.iter().any(|i| i == e.id.as_str()))
            .collect())
    }

    fn set_startup(&self, app: &AppId, on: bool) -> Result<(), AppsError> {
        let found = self.scan();
        self.require(&found, app)?;
        let name = format!("{app}.desktop");
        let mine = self.dirs.config_home.join("autostart").join(&name);
        let was = self.startup_ids().iter().any(|i| i == app.as_str());
        if was == on {
            return Ok(());
        }
        let refused = |e: io::Error| AppsError::Refused(format!("autostart/{name}: {e}"));
        if on {
            let source = found
                .iter()
                .find(|f| &f.entry.id == app)
                .map(|f| f.file.clone())
                .ok_or_else(|| AppsError::UnknownApp(app.clone()))?;
            let text = fs::read_to_string(&source).map_err(|e| unavailable("desktop entry", &e))?;
            write_atomic(&mine, &text).map_err(refused)?;
        } else {
            // A system autostart entry is switched off by a user file that hides it; one the user
            // made is simply removed.
            let system = self
                .dirs
                .config_dirs
                .iter()
                .any(|d| d.join("autostart").join(&name).exists());
            if system {
                write_atomic(&mine, "[Desktop Entry]\nType=Application\nHidden=true\n")
                    .map_err(refused)?;
            } else if let Err(e) = fs::remove_file(&mine)
                && e.kind() != io::ErrorKind::NotFound
            {
                return Err(refused(e));
            }
        }
        self.refresh();
        Ok(())
    }

    fn watch(&self, on_change: Box<dyn Fn(&Change)>) -> Subscription {
        let id = {
            let mut w = self.watch.borrow_mut();
            let id = w.next;
            w.next = w.next.saturating_add(1);
            w.listeners.push((id, Rc::from(on_change)));
            id
        };
        if self.watch.borrow().last.is_none() {
            let now = self.observe();
            self.watch.borrow_mut().last = Some(now);
        }
        // File monitors, so changes made by other programs are announced too. They need the
        // thread's GLib main loop; without one they are silent and the instance's own changes are
        // still announced.
        let mut monitors: Vec<gio::FileMonitor> = Vec::new();
        let watched = self
            .dirs
            .applications
            .iter()
            .cloned()
            .chain(std::iter::once(self.dirs.config_home.clone()))
            .chain(self.dirs.autostart_dirs());
        for dir in watched {
            let me = GioApps {
                dirs: self.dirs.clone(),
                watch: Rc::clone(&self.watch),
            };
            match gio::File::for_path(&dir)
                .monitor_directory(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
            {
                Ok(m) => {
                    m.connect_changed(move |_, _, _, _| me.refresh());
                    monitors.push(m);
                }
                Err(e) => {
                    tracing::debug!(dir = %dir.display(), error = %e, "not watching a directory")
                }
            }
        }
        Box::new(Guard {
            watch: Rc::clone(&self.watch),
            id,
            monitors,
        })
    }
}

struct Guard {
    watch: Rc<RefCell<Watch>>,
    id: u64,
    monitors: Vec<gio::FileMonitor>,
}

impl Drop for Guard {
    fn drop(&mut self) {
        for m in &self.monitors {
            m.cancel();
        }
        if let Ok(mut w) = self.watch.try_borrow_mut() {
            w.listeners.retain(|(i, _)| *i != self.id);
        }
    }
}

#[cfg(test)]
#[path = "apps_tests.rs"]
mod tests;
