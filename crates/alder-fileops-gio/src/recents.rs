//! [`Recents`] over the desktop's recent-files list, `recently-used.xbel`, through GLib's
//! bookmark file. GTK apps read and write the same file, so a file opened in any of them is in
//! Alder's list and the other way round.
//!
//! Notes, forgets and clears are written with `g_file_set_contents`, which replaces the file
//! atomically. A change by another program is announced by watching the file's folder and
//! comparing the list before and after.
//!
//! What is assumed (in addition to the crate's list):
//! - Times are stored by GLib in seconds, so [`Recent::opened`] has a one-second resolution.
//! - An entry's app is the application registered with the latest time for it, the one that
//!   opened it last; the list's application names are whatever each program registered (GTK
//!   apps register their display name), read here as an [`AppId`].
//! - A note is a read-modify-write of the file: two programs noting at the same instant can
//!   lose one note, as in GTK itself.
//! - Only `file://` entries are listed; others stay in the file untouched.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc;

use alder_domain::AppId;
use alder_fileops::{
    Mtime, Noted, Path, Recent, Recents, RecentsChange, RecentsError, RecentsEvents, RecentsPolicy,
};
use gio::prelude::*;

use crate::convert;

/// The adapter over one `recently-used.xbel`.
#[derive(Clone, Debug)]
pub struct GioRecents {
    file: PathBuf,
}

impl GioRecents {
    /// The current user's list, `$XDG_DATA_HOME/recently-used.xbel`.
    pub fn new() -> GioRecents {
        GioRecents {
            file: glib::user_data_dir().join("recently-used.xbel"),
        }
    }

    /// A list kept in `file` (tests use a temporary directory).
    pub fn at(file: PathBuf) -> GioRecents {
        GioRecents { file }
    }

    fn load(&self) -> Result<glib::BookmarkFile, RecentsError> {
        let mut bookmarks = glib::BookmarkFile::new();
        match bookmarks.load_from_file(&self.file) {
            Ok(()) => Ok(bookmarks),
            Err(e) if e.matches(glib::FileError::Noent) => Ok(glib::BookmarkFile::new()),
            Err(_e) => Err(RecentsError::Io),
        }
    }

    fn save(&self, bookmarks: &glib::BookmarkFile) -> Result<(), RecentsError> {
        if let Some(dir) = self.file.parent() {
            std::fs::create_dir_all(dir).map_err(|_e| RecentsError::Unavailable)?;
        }
        bookmarks.to_file(&self.file).map_err(|_e| RecentsError::Io)
    }
}

impl Default for GioRecents {
    fn default() -> Self {
        GioRecents::new()
    }
}

fn uri_of(path: &Path) -> String {
    convert::file(path).uri().to_string()
}

fn path_of(uri: &str) -> Option<Path> {
    if !uri.starts_with("file://") {
        return None;
    }
    convert::path_of(&gio::File::for_uri(uri).path()?)
}

fn at(time: Mtime) -> Option<glib::DateTime> {
    glib::DateTime::from_unix_utc(i64::try_from(time.millis() / 1000).unwrap_or(i64::MAX)).ok()
}

fn millis(seconds: i64) -> Mtime {
    Mtime::new(u64::try_from(seconds).unwrap_or(0).saturating_mul(1000))
}

/// The entries of the list: path, uri, when it was last opened, by whom.
fn entries(bookmarks: &glib::BookmarkFile) -> Vec<(Path, String, Mtime, AppId)> {
    let mut out = Vec::new();
    for uri in bookmarks.uris() {
        let Some(path) = path_of(uri.as_str()) else {
            continue;
        };
        let Ok(visited) = bookmarks.visited_date_time(uri.as_str()) else {
            continue;
        };
        let mut latest: Option<(i64, String)> = None;
        for name in bookmarks.applications(uri.as_str()).unwrap_or_default() {
            if let Ok((_exec, _count, stamp)) =
                bookmarks.application_info(uri.as_str(), name.as_str())
                && latest
                    .as_ref()
                    .is_none_or(|(best, _)| stamp.to_unix() > *best)
            {
                latest = Some((stamp.to_unix(), name.to_string()));
            }
        }
        let app = latest.map_or_else(AppId::unknown, |(_, name)| AppId::new(&name));
        out.push((path, uri.to_string(), millis(visited.to_unix()), app));
    }
    out.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
    out
}

impl Recents for GioRecents {
    fn list(&self, limit: usize) -> Result<Vec<Recent>, RecentsError> {
        let bookmarks = self.load()?;
        Ok(entries(&bookmarks)
            .into_iter()
            .take(limit)
            .map(|(path, _uri, opened, app)| Recent {
                present: std::fs::symlink_metadata(path.to_string()).is_ok(),
                path,
                opened,
                app,
            })
            .collect())
    }

    fn note_opened(
        &mut self,
        path: &Path,
        app: &AppId,
        now: Mtime,
        policy: &RecentsPolicy,
    ) -> Result<Noted, RecentsError> {
        if !policy.allows(path) {
            return Ok(Noted::Skipped);
        }
        let mut bookmarks = self.load()?;
        let uri = uri_of(path);
        let stamp = at(now).ok_or(RecentsError::Io)?;
        let visited = match bookmarks.visited_date_time(&uri) {
            Ok(before) if before.to_unix() > stamp.to_unix() => before,
            Ok(_) | Err(_) => stamp.clone(),
        };
        if !bookmarks.has_item(&uri) {
            let (mime, _uncertain) = gio::content_type_guess(Some(path.to_string()), None);
            bookmarks.set_mime_type(&uri, mime.as_str());
            bookmarks.set_added_date_time(&uri, &stamp);
        }
        bookmarks.set_visited_date_time(&uri, &visited);
        bookmarks.set_modified_date_time(&uri, &visited);
        // An earlier time never moves this application's stamp back.
        let (count, app_stamp) = match bookmarks.application_info(&uri, app.as_str()) {
            Ok((_exec, count, before)) if before.to_unix() > stamp.to_unix() => (count, before),
            Ok((_exec, count, _before)) => (count, stamp.clone()),
            Err(_unknown) => (0, stamp.clone()),
        };
        bookmarks
            .set_application_info(
                &uri,
                app.as_str(),
                &format!("{} %u", app.as_str()),
                i32::try_from(count.saturating_add(1)).unwrap_or(i32::MAX),
                Some(&app_stamp),
            )
            .map_err(|_e| RecentsError::Io)?;
        // Keep what the policy keeps: nothing older than `max_age`, and the newest `keep`.
        let mut drop = Vec::new();
        for (index, (_path, entry_uri, opened, _app)) in entries(&bookmarks).iter().enumerate() {
            let too_old = policy
                .max_age
                .is_some_and(|age| opened.millis().saturating_add(age) < now.millis());
            if too_old || index >= policy.keep {
                drop.push(entry_uri.clone());
            }
        }
        for entry_uri in drop {
            if let Err(_absent) = bookmarks.remove_item(&entry_uri) {}
        }
        self.save(&bookmarks)?;
        Ok(Noted::Recorded)
    }

    fn forget(&mut self, path: &Path) -> Result<(), RecentsError> {
        let mut bookmarks = self.load()?;
        let uri = uri_of(path);
        if bookmarks.has_item(&uri) {
            bookmarks.remove_item(&uri).map_err(|_e| RecentsError::Io)?;
            self.save(&bookmarks)?;
        }
        Ok(())
    }

    fn clear(&mut self) -> Result<(), RecentsError> {
        self.save(&glib::BookmarkFile::new())
    }

    fn subscribe(&mut self) -> Result<RecentsEvents, RecentsError> {
        let Some(dir) = self.file.parent().map(std::path::Path::to_path_buf) else {
            return Err(RecentsError::Unavailable);
        };
        std::fs::create_dir_all(&dir).map_err(|_e| RecentsError::Unavailable)?;
        let name = self
            .file
            .file_name()
            .map(std::ffi::OsStr::to_os_string)
            .ok_or(RecentsError::Unavailable)?;
        let snapshot = |reader: &GioRecents| -> BTreeMap<Path, Mtime> {
            reader
                .load()
                .map(|b| {
                    entries(&b)
                        .into_iter()
                        .map(|(p, _u, t, _a)| (p, t))
                        .collect()
                })
                .unwrap_or_default()
        };
        let reader = self.clone();
        let known = std::cell::RefCell::new(snapshot(&reader));
        let context = glib::MainContext::new();
        let main_loop = glib::MainLoop::new(Some(&context), false);
        let slot = std::sync::Arc::new(ThreadSlot::new());
        let (publisher, events) = RecentsEvents::channel_guarded(Some(Box::new(StopLoop {
            main_loop: main_loop.clone(),
            slot: std::sync::Arc::clone(&slot),
        })));
        let (ready, started) = mpsc::channel();
        let handle = std::thread::Builder::new()
            .name("alder-recents-watch".to_string())
            .spawn(move || {
                let outcome = context.with_thread_default(|| {
                    let monitor = gio::File::for_path(&dir).monitor_directory(
                        gio::FileMonitorFlags::WATCH_MOVES,
                        gio::Cancellable::NONE,
                    );
                    let Ok(monitor) = monitor else {
                        if let Err(_gone) = ready.send(false) {}
                        return;
                    };
                    let quit = main_loop.clone();
                    monitor.connect_changed(move |_, file, other, _event| {
                        let ours = |f: &gio::File| f.basename().is_some_and(|b| b == name);
                        if !(ours(file) || other.is_some_and(ours)) {
                            return;
                        }
                        let now = snapshot(&reader);
                        let mut before = known.borrow_mut();
                        for change in diff(&before, &now) {
                            if !publisher.send(change) {
                                quit.quit();
                            }
                        }
                        *before = now;
                    });
                    context.invoke(move || if let Err(_gone) = ready.send(true) {});
                    main_loop.run();
                    drop(monitor);
                });
                if let Err(_owned) = outcome {}
            })
            .map_err(|_| RecentsError::Io)?;
        slot.set(handle);
        match started.recv() {
            Ok(true) => Ok(events),
            Ok(false) | Err(_) => Err(RecentsError::Unavailable),
        }
    }
}

struct ThreadSlot(std::sync::Mutex<Option<std::thread::JoinHandle<()>>>);

impl ThreadSlot {
    fn new() -> Self {
        Self(std::sync::Mutex::new(None))
    }

    fn set(&self, handle: std::thread::JoinHandle<()>) {
        if let Ok(mut guard) = self.0.lock() {
            if let Some(prev) = guard.replace(handle) {
                let _ = prev.join();
            }
        } else {
            let _ = handle.join();
        }
    }

    fn take(&self) -> Option<std::thread::JoinHandle<()>> {
        self.0.lock().ok().and_then(|mut guard| guard.take())
    }
}

impl Drop for ThreadSlot {
    fn drop(&mut self) {
        if let Some(handle) = self.take()
            && handle.thread().id() != std::thread::current().id()
        {
            let _ = handle.join();
        }
    }
}

/// Quits the monitor's loop and joins its thread when the subscription is dropped (`TAU-A020`).
struct StopLoop {
    main_loop: glib::MainLoop,
    slot: std::sync::Arc<ThreadSlot>,
}

impl Drop for StopLoop {
    fn drop(&mut self) {
        let ml = self.main_loop.clone();
        self.main_loop.context().invoke(move || ml.quit());
        self.main_loop.quit();
        if let Some(handle) = self.slot.take()
            && handle.thread().id() != std::thread::current().id()
        {
            let _ = handle.join();
        }
    }
}

/// What changed between two readings of the list.
fn diff(before: &BTreeMap<Path, Mtime>, after: &BTreeMap<Path, Mtime>) -> Vec<RecentsChange> {
    let mut changes = Vec::new();
    for (path, opened) in after {
        if before.get(path) != Some(opened) {
            changes.push(RecentsChange::Noted(path.clone()));
        }
    }
    let gone: Vec<&Path> = before.keys().filter(|p| !after.contains_key(*p)).collect();
    if after.is_empty() && gone.len() > 1 {
        changes.push(RecentsChange::Cleared);
    } else {
        changes.extend(
            gone.into_iter()
                .map(|p| RecentsChange::Forgotten(p.clone())),
        );
    }
    changes
}
