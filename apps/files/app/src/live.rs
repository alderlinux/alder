//! Blocking local ports. Only the subscription's nonblocking receiver and the
//! current request's cancellation handle are used on the GTK thread.
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use alder_apps::{
    Apps,
    open::{self, Launch, Launcher, OpenLabel, PathTarget, Snapshot, Step, Target},
};
use alder_apps_gio::{Dirs, GioApps, GioLauncher};
use alder_domain::{Timestamp, UtcOffset};
use alder_fileops::{
    Change, EntryKind, FsError, Path, Properties, Stamp, Subscription, Tree, Volume, Volumes, Watch,
};
use alder_fileops_gio::GioFs;
use alder_files_model::{Grove, Listing, Places, RequestId};
use groves_client::{BUS_NAME, GroveClient};
use groves_core::{
    fake::FakeGroves,
    port::{Groves, PortError},
};
use libadwaita::{gio, glib};

/// Live `groves-client` over the session bus, degrading cleanly to an unavailable port when
/// there is no session bus. Never infers groves by scanning Home or shows sample rows.
pub fn groves(home: &Path) -> Rc<dyn Groves> {
    let roots = alder_files_model::groves::roots(home);
    match GroveClient::connect(roots) {
        Ok(client) => Rc::new(client),
        Err(error) => {
            tracing::debug!(%error, "Groves unavailable on the session bus");
            Rc::new(FakeGroves::unavailable())
        }
    }
}

/// One snapshot of the session's groves; intended to run off the GTK main thread.
/// An absent bus or stopped Groves daemon is `Ok(None)`, never an error.
pub fn groves_snapshot(home: &Path) -> Result<Option<Vec<Grove>>, PortError> {
    alder_files_model::groves::snapshot(groves(home).as_ref())
}

/// Watches `dev.alderlinux.Groves` signals (`GroveChanged`, `GroveRemoved`) and bus name
/// appearance/disappearance (`NameOwnerChanged`) on the thread-default GLib main context.
/// Returns `None` gracefully when there is no session bus.
pub fn watch_groves(
    home: &Path,
    on_change: impl Fn() + 'static,
) -> Option<groves_core::port::Subscription> {
    let bus = match gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) {
        Ok(bus) => bus,
        Err(error) => {
            tracing::debug!(%error, "session bus unavailable; not watching Groves");
            return None;
        }
    };
    let on_change: Rc<dyn Fn()> = Rc::new(on_change);
    let client = GroveClient::with_connection(bus.clone(), alder_files_model::groves::roots(home));
    let notify_signal = Rc::clone(&on_change);
    let signals = client.watch(Box::new(move |_| notify_signal()));
    let notify_owner = Rc::clone(&on_change);
    let owner = bus.subscribe_to_signal(
        Some("org.freedesktop.DBus"),
        Some("org.freedesktop.DBus"),
        Some("NameOwnerChanged"),
        Some("/org/freedesktop/DBus"),
        Some(BUS_NAME),
        gio::DBusSignalFlags::NONE,
        move |_| notify_owner(),
    );
    Some(Box::new((signals, owner)))
}

/// Builds a `GioLauncher` carrying an optional Wayland `xdg-activation` token minted on the GTK
/// thread before handing off to a blocking worker.
pub fn launcher(token: Option<String>) -> GioLauncher {
    match token {
        Some(token) => {
            let slot = RefCell::new(Some(token));
            GioLauncher::new(move || slot.borrow_mut().take())
        }
        None => GioLauncher::without_token(),
    }
}

pub struct Live {
    pub home: Path,
    pub projects: RefCell<crate::projects::Projects>,
    cancel: RefCell<Option<Box<dyn FnOnce()>>>,
    watch: RefCell<Option<(RequestId, Subscription)>>,
}

pub struct Reply {
    pub listing: Result<Listing, FsError>,
    pub volumes: Result<Vec<Volume>, FsError>,
    pub watch: Result<Subscription, FsError>,
}

impl Live {
    pub fn new(home: Path) -> Self {
        Self {
            home,
            projects: RefCell::default(),
            cancel: RefCell::default(),
            watch: RefCell::default(),
        }
    }

    pub fn places(&self) -> Places {
        Places {
            home: Some(self.home.clone()),
            ..Places::default()
        }
    }

    pub fn read(&self, path: Path) -> alder_ui::tasks::BlockingTask<Reply> {
        self.stop();
        let fs = GioFs::new();
        let cancel = fs.canceller();
        self.cancel.replace(Some(Box::new(move || cancel.cancel())));
        alder_ui::tasks::start_blocking(move || read(fs, &path))
    }

    pub fn listen(&self, id: RequestId, watch: Subscription) {
        self.watch.replace(Some((id, watch)));
    }

    pub fn change(&self) -> Option<(RequestId, Change)> {
        // Every event concerns the watched folder. One starts a new watched
        // snapshot, subsuming the rest of the burst without a queue on GTK.
        let watch = self.watch.borrow();
        let (id, subscription) = watch.as_ref()?;
        Some((*id, subscription.next()?))
    }

    pub fn stop(&self) {
        self.projects.borrow_mut().listing(None);
        self.watch.take();
        if let Some(cancel) = self.cancel.take() {
            cancel();
        }
    }

    pub fn open(
        &self,
        path: Path,
        stamp: Stamp,
        token: Option<String>,
        cancelled: Arc<AtomicBool>,
    ) -> alder_ui::tasks::BlockingTask<Result<(), String>> {
        let home = self.home.clone();
        alder_ui::tasks::start_blocking(move || {
            let apps = GioApps::new(Dirs::from_environment());
            let launcher = launcher(token);
            activate(&home, &path, stamp, &apps, &launcher, &cancelled)
        })
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        self.stop();
    }
}

fn clock_error(error: impl std::fmt::Display) -> FsError {
    tracing::error!(%error, "cannot read local time");
    FsError::Io
}

fn read(mut fs: GioFs, path: &Path) -> Reply {
    // Subscribe before enumeration: edits during a slow read queue a refresh.
    let watch = fs.watch(path);
    let listing = fs.list(path).and_then(|entries| {
        let local = glib::DateTime::now_local().map_err(clock_error)?;
        let minutes = i32::try_from(local.utc_offset().as_minutes()).map_err(clock_error)?;
        let offset = UtcOffset::from_minutes(minutes).ok_or(FsError::Io)?;
        let elapsed = glib::TimeSpan::from_microseconds(local.to_unix_usec());
        let time = u64::try_from(elapsed.as_milliseconds()).map_err(clock_error)?;
        let mut listing = Listing::local(entries, Timestamp::from_millis(time), offset);
        // Symbolic links resolved, so the status bar asks the filesystem that holds the folder.
        listing.real = std::fs::canonicalize(std::path::Path::new(&path.to_string()))
            .ok()
            .and_then(|real| alder_fileops_gio::convert::path_of(&real))
            .filter(|real| real != path);
        Ok(listing)
    });
    Reply {
        listing,
        watch,
        volumes: fs.volumes(),
    }
}

fn activate(
    home: &Path,
    path: &Path,
    stamp: Stamp,
    apps: &dyn Apps,
    launcher: &dyn Launcher,
    cancelled: &AtomicBool,
) -> Result<(), String> {
    let fs = GioFs::new();
    let check = || {
        if cancelled.load(Ordering::Acquire) {
            return Err("This view has changed.".into());
        }
        let entry = fs.stat(path).map_err(|e| e.to_string())?;
        if entry.kind == EntryKind::Link {
            return Err("Opening symbolic links is not supported yet.".to_owned());
        }
        if entry.kind != EntryKind::File || !entry.stamp.matches(&stamp) {
            return Err("The file has changed. Select it again to open it.".to_owned());
        }
        Ok(())
    };
    check()?;
    let mime = fs.details(path).map_err(|e| e.to_string())?.mime;
    let snapshot = Snapshot::read(apps, std::slice::from_ref(&mime)).map_err(|e| e.to_string())?;
    let roots = alder_files_model::groves::roots(home);
    let target = Target::Path(
        PathTarget::new(path.to_string().into(), open::EntryKind::File, &roots).with_mime(mime),
    );
    let offer = open::offers(&target, &snapshot, &[])
        .into_iter()
        .find(|o| o.label == OpenLabel::Open)
        .ok_or("No application can open this file.")?;
    let steps = open::plan(&offer, &snapshot, &[]).map_err(|e| e.to_string())?;
    let [Step::Launch(request @ Launch::OpenWith { .. })] = steps.as_slice() else {
        return Err("The default application cannot open this file.".into());
    };
    // Catalogue discovery can take time. Don't knowingly pass a replacement.
    check()?;
    if cancelled.load(Ordering::Acquire) {
        return Err("This view has changed.".into());
    }
    launcher.launch(request).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use alder_apps::{FakeApps, Fixture, open::FakeLauncher, parse_entry};
    use alder_fileops_gio::convert;
    use std::{
        fs,
        time::{Duration, Instant},
    };

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn watched_snapshot_refreshes_and_navigation_drops_the_old_subscription() -> TestResult {
        let dir = tempfile::tempdir()?;
        let home = convert::path_of(dir.path()).ok_or("temporary folder")?;
        fs::create_dir(dir.path().join("child"))?;
        fs::write(dir.path().join(".private"), b"hidden")?;
        let live = Live::new(home.clone());
        let context = glib::MainContext::default();
        let first = context
            .block_on(live.read(home.clone()))
            .map_err(|e| format!("read worker: {e:?}"))?;
        assert_eq!(first.listing?.entries.len(), 1);
        assert!(first.volumes?.iter().any(|v| v.mount.is_root()));
        let id = alder_files_model::State::default().request();
        live.listen(id, first.watch?);
        fs::write(dir.path().join("new.txt"), b"hello")?;
        let start = Instant::now();
        loop {
            if let Some((source, change)) = live.change() {
                assert_eq!(source, id);
                assert!(change.concerns(&home));
                break;
            }
            if start.elapsed() > Duration::from_secs(5) {
                return Err("no creation event".into());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let update = context
            .block_on(live.read(home.clone()))
            .map_err(|e| format!("refresh worker: {e:?}"))?;
        assert_eq!(update.listing?.entries.len(), 2);
        let (publisher, watch) = Subscription::channel();
        live.listen(id, watch);
        let missing = home.join(&alder_fileops::Name::new("missing")?);
        let next = live.read(missing.clone());
        assert!(!publisher.send(Change::Gone { path: home }));
        let failed = context
            .block_on(next)
            .map_err(|e| format!("missing folder worker: {e:?}"))?;
        assert_eq!(failed.listing, Err(FsError::NotFound(missing)));
        Ok(())
    }

    #[test]
    fn activation_uses_the_default_offer_and_never_launches_a_changed_file_or_link() -> TestResult {
        let dir = tempfile::tempdir()?;
        let home = convert::path_of(dir.path()).ok_or("temporary folder")?;
        let file = dir.path().join("sample note.txt");
        fs::write(&file, b"sample text")?;
        let path = convert::path_of(&file).ok_or("file path")?;
        let stamp = GioFs::new().stat(&path)?.stamp;
        let desktop = "[Desktop Entry]\nType=Application\nName=Reader\nMimeType=text/plain;\n";
        let reader = parse_entry("org.example.Reader", desktop).ok_or("reader")?;
        let chosen = reader.id.clone();
        let apps = FakeApps::new(&Fixture {
            entries: vec![
                parse_entry("org.example.Alternative", desktop).ok_or("alternative")?,
                reader,
            ],
            defaults: vec![("text/plain".parse()?, chosen.clone())],
            ..Fixture::default()
        });
        let launcher = FakeLauncher::new();
        let cancelled = AtomicBool::new(true);
        assert!(activate(&home, &path, stamp, &apps, &launcher, &cancelled).is_err());
        cancelled.store(false, Ordering::Release);
        assert!(
            activate(
                &home,
                &path,
                stamp,
                &FakeApps::default(),
                &launcher,
                &cancelled
            )
            .is_err()
        );
        assert!(launcher.launched().is_empty());
        activate(&home, &path, stamp, &apps, &launcher, &cancelled)?;
        fs::write(&file, b"replaced by different contents")?;
        assert!(activate(&home, &path, stamp, &apps, &launcher, &cancelled).is_err());
        let link = dir.path().join("link.txt");
        std::os::unix::fs::symlink(&file, &link)?;
        let link = convert::path_of(&link).ok_or("link path")?;
        assert!(
            activate(
                &home,
                &link,
                GioFs::new().stat(&link)?.stamp,
                &apps,
                &launcher,
                &cancelled
            )
            .is_err()
        );
        assert_eq!(
            launcher.launched(),
            [Launch::OpenWith {
                app: chosen,
                paths: vec![file]
            }]
        );
        assert!(apps.requests().is_empty());
        Ok(())
    }

    #[test]
    fn live_groves_and_launcher_degrade_cleanly_without_a_daemon() -> TestResult {
        let dir = tempfile::tempdir()?;
        let home = convert::path_of(dir.path()).ok_or("temporary folder")?;
        // Without a running Groves daemon (or without a session bus), snapshot returns Ok(None)
        // or the live bus's rows, never panicking or failing startup.
        let snapshot = groves_snapshot(&home)?;
        let _ = snapshot;
        let _watch = watch_groves(&home, || {});
        // A launcher carrying an activation token consumes cleanly on spawn.
        let with_token = launcher(Some("alder-test-token".into()));
        with_token.launch(&Launch::Spawn {
            argv: vec!["true".into()],
            cwd: Some(dir.path().to_path_buf()),
        })?;
        let without_token = launcher(None);
        without_token.launch(&Launch::Spawn {
            argv: vec!["true".into()],
            cwd: Some(dir.path().to_path_buf()),
        })?;
        Ok(())
    }
}
