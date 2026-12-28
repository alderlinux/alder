//! User session update notifier (`alder-updated --notify`, replacing `alder-update-ready.service`).
//!
//! - Listens to `dev.alderlinux.Update1` `Changed` signals on the system bus and checks once at
//!   session start.
//! - Uses `alder_update_core::NoticeState` (Claim U8, `#1430`) to send at most one notification
//!   (`"Alder <version> is ready"`, `"Applies the next time you restart."`) whose default action
//!   opens `alder-settings --page updates`.
//! - When the machine boots into the staged digest (or staging clears / rollback is queued),
//!   immediately calls `org.freedesktop.Notifications.CloseNotification` so stale notices never
//!   linger after reboot (`#1430`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use alder_domain::ImageDigest;
use alder_update_core::{ActiveNotice, Deployment, NoticeAction, NoticeState};
use gio::{
    Cancellable, DBusCallFlags, DBusConnection, DBusSignalFlags, Subprocess, SubprocessFlags,
};
use glib::prelude::ToVariant;
use serde::{Deserialize, Serialize};

use crate::dbus::call_status;
use crate::service::StatusSummary;
use crate::{BUS_NAME, INTERFACE, OBJECT_PATH};

const NOTIFICATIONS_BUS: &str = "org.freedesktop.Notifications";
const NOTIFICATIONS_PATH: &str = "/org/freedesktop/Notifications";
const NOTIFICATIONS_IFACE: &str = "org.freedesktop.Notifications";
const ACTION_DEFAULT: &str = "default";
const ACTION_OPEN_SETTINGS: &str = "open-settings";
const NOTIFY_TIMEOUT_MS: i32 = 5_000;

/// Formats the calm desktop notification summary and body for a staged deployment.
#[must_use]
pub fn format_ready_notice(deployment: &Deployment) -> (String, String) {
    let summary = match deployment.version.as_deref().map(str::trim) {
        Some(ver) if !ver.is_empty() => format!("Alder {ver} is ready"),
        _ => "Alder update is ready".to_owned(),
    };
    let body = "Applies the next time you restart.".to_owned();
    (summary, body)
}

/// Port for sending and closing desktop notifications (`org.freedesktop.Notifications`).
pub trait NotificationBackend {
    /// Displays the "Update ready" notification and returns its assigned notification id.
    ///
    /// # Errors
    ///
    /// Returns an error string if the notification service could not be reached.
    fn send_ready(&mut self, replaces_id: u32, summary: &str, body: &str) -> Result<u32, String>;

    /// Dismisses an active notification by id (`CloseNotification`).
    ///
    /// # Errors
    ///
    /// Returns an error string if closing failed.
    fn close(&mut self, id: u32) -> Result<(), String>;
}

/// Port for opening Settings → System Updates when the user clicks the notification.
pub trait SettingsOpener {
    /// Launches `alder-settings --page updates`.
    ///
    /// # Errors
    ///
    /// Returns an error string if launching fails.
    fn open_updates_page(&mut self) -> Result<(), String>;
}

/// Port for persisting the session notifier's [`NoticeState`] across restarts and reboots.
pub trait NoticeStore {
    /// Loads the persisted state, or returns an empty state if absent or unreadable.
    fn load(&self) -> NoticeState;

    /// Saves `state` atomically.
    fn save(&mut self, state: &NoticeState);
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct StoredNoticeState {
    active_id: Option<u32>,
    active_digest: Option<String>,
    #[serde(default)]
    suppressed: Vec<String>,
}

/// File-backed [`NoticeStore`] under `$XDG_STATE_HOME/alder/update-notice.json`.
#[derive(Clone, Debug)]
pub struct FileNoticeStore {
    path: PathBuf,
}

impl FileNoticeStore {
    /// Creates a store at `path`.
    #[must_use]
    pub const fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// Default path under `$XDG_STATE_HOME/alder/update-notice.json` (or
    /// `$HOME/.local/state/alder/update-notice.json`).
    #[must_use]
    pub fn default_path() -> PathBuf {
        let base = std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".local/state")))
            .unwrap_or_else(std::env::temp_dir);
        base.join("alder").join("update-notice.json")
    }
}

impl NoticeStore for FileNoticeStore {
    fn load(&self) -> NoticeState {
        let Ok(bytes) = fs::read(&self.path) else {
            return NoticeState::new();
        };
        let Ok(stored) = serde_json::from_slice::<StoredNoticeState>(&bytes) else {
            tracing::warn!(path = %self.path.display(), "ignoring unreadable update-notice state");
            return NoticeState::new();
        };
        let active = stored
            .active_digest
            .as_deref()
            .and_then(|d| ImageDigest::parse(d).ok())
            .map(|digest| ActiveNotice {
                digest,
                id: stored.active_id.unwrap_or(0),
            });
        let suppressed = stored
            .suppressed
            .iter()
            .filter_map(|d| ImageDigest::parse(d).ok())
            .collect();
        NoticeState::resume(active, suppressed)
    }

    fn save(&mut self, state: &NoticeState) {
        let stored = StoredNoticeState {
            active_id: state.active().map(|a| a.id),
            active_digest: state.active().map(|a| a.digest.as_str().to_owned()),
            suppressed: state
                .suppressed()
                .iter()
                .map(|d| d.as_str().to_owned())
                .collect(),
        };
        let Ok(bytes) = serde_json::to_vec(&stored) else {
            return;
        };
        if let Some(parent) = self.path.parent()
            && let Err(e) = fs::create_dir_all(parent)
        {
            tracing::warn!(path = %parent.display(), error = %e, "cannot create notice state dir");
            return;
        }
        let tmp = self.path.with_extension("json.tmp");
        if let Err(e) = fs::write(&tmp, &bytes).and_then(|()| fs::rename(&tmp, &self.path)) {
            tracing::warn!(path = %self.path.display(), error = %e, "cannot save notice state");
        }
    }
}

/// In-memory [`NoticeStore`] for tests.
#[derive(Clone, Debug, Default)]
pub struct MemoryNoticeStore {
    pub state: NoticeState,
}

impl NoticeStore for MemoryNoticeStore {
    fn load(&self) -> NoticeState {
        self.state.clone()
    }

    fn save(&mut self, state: &NoticeState) {
        self.state = state.clone();
    }
}

/// Real `org.freedesktop.Notifications` client on the session bus.
pub struct DbusNotifications {
    session: DBusConnection,
}

impl DbusNotifications {
    /// Wraps the session bus connection.
    #[must_use]
    pub const fn new(session: DBusConnection) -> Self {
        Self { session }
    }
}

impl NotificationBackend for DbusNotifications {
    fn send_ready(&mut self, replaces_id: u32, summary: &str, body: &str) -> Result<u32, String> {
        let mut hints: HashMap<String, glib::Variant> = HashMap::new();
        hints.insert(
            "desktop-entry".to_owned(),
            "dev.alderlinux.Settings".to_variant(),
        );
        let actions = vec![ACTION_DEFAULT, "Open Settings"];
        let args = (
            "Alder",
            replaces_id,
            "software-update-available",
            summary,
            body,
            actions,
            hints,
            0i32,
        );
        let reply = self
            .session
            .call_sync(
                Some(NOTIFICATIONS_BUS),
                NOTIFICATIONS_PATH,
                NOTIFICATIONS_IFACE,
                "Notify",
                Some(&args.to_variant()),
                None,
                DBusCallFlags::NONE,
                NOTIFY_TIMEOUT_MS,
                Cancellable::NONE,
            )
            .map_err(|e| format!("Notify failed: {e}"))?;
        reply
            .child_value(0)
            .get::<u32>()
            .ok_or_else(|| "unexpected Notify reply".to_owned())
    }

    fn close(&mut self, id: u32) -> Result<(), String> {
        self.session
            .call_sync(
                Some(NOTIFICATIONS_BUS),
                NOTIFICATIONS_PATH,
                NOTIFICATIONS_IFACE,
                "CloseNotification",
                Some(&(id,).to_variant()),
                None,
                DBusCallFlags::NONE,
                NOTIFY_TIMEOUT_MS,
                Cancellable::NONE,
            )
            .map(|_| ())
            .map_err(|e| format!("CloseNotification({id}) failed: {e}"))
    }
}

/// Real opener launching `alder-settings --page updates` via GLib's child-reaping [`Subprocess`].
#[derive(Clone, Copy, Debug, Default)]
pub struct AlderSettingsOpener;

impl SettingsOpener for AlderSettingsOpener {
    fn open_updates_page(&mut self) -> Result<(), String> {
        let argv = [
            std::ffi::OsStr::new("alder-settings"),
            std::ffi::OsStr::new("--page"),
            std::ffi::OsStr::new("updates"),
        ];
        let _child = Subprocess::newv(&argv, SubprocessFlags::NONE)
            .map_err(|e| format!("could not launch alder-settings --page updates: {e}"))?;
        Ok(())
    }
}

/// Session-side controller reconciling [`StatusSummary`] into desktop notifications.
pub struct SessionNotifier<N, L, S> {
    state: NoticeState,
    notifications: N,
    opener: L,
    store: S,
}

impl<N, L, S> SessionNotifier<N, L, S>
where
    N: NotificationBackend,
    L: SettingsOpener,
    S: NoticeStore,
{
    /// Resumes from `store` and prepares to reconcile status updates.
    pub fn new(notifications: N, opener: L, store: S) -> Self {
        let state = store.load();
        Self {
            state,
            notifications,
            opener,
            store,
        }
    }

    /// Current pure notification state.
    #[must_use]
    pub const fn state(&self) -> &NoticeState {
        &self.state
    }

    /// Access to the notification backend (for tests).
    #[must_use]
    pub const fn notifications(&self) -> &N {
        &self.notifications
    }

    /// Access to the settings opener (for tests).
    #[must_use]
    pub const fn opener(&self) -> &L {
        &self.opener
    }

    /// Consumes the notifier and returns its store (to simulate a session restart / reboot).
    pub fn into_store(self) -> S {
        self.store
    }

    /// Reconciles a live [`StatusSummary`] against [`NoticeState`], sending or closing a
    /// notification as required.
    pub fn handle_status(&mut self, summary: &StatusSummary) {
        let Some(bootc_status) = summary.to_bootc_status() else {
            return;
        };
        let suppressed_before = self.state.suppressed().len();
        match self.state.reconcile(&bootc_status) {
            NoticeAction::Show {
                deployment,
                replaces_id,
            } => {
                let (title, body) = format_ready_notice(&deployment);
                match self.notifications.send_ready(replaces_id, &title, &body) {
                    Ok(id) => {
                        tracing::info!(
                            id,
                            digest = %deployment.digest,
                            "raised update-ready notification"
                        );
                        self.state.mark_shown(deployment.digest, id);
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "could not send update-ready notification");
                    }
                }
                self.store.save(&self.state);
            }
            NoticeAction::Clear(active) => {
                if active.id != 0 {
                    if let Err(e) = self.notifications.close(active.id) {
                        tracing::warn!(
                            id = active.id,
                            error = %e,
                            "could not close stale update-ready notification"
                        );
                    } else {
                        tracing::info!(
                            id = active.id,
                            digest = %active.digest,
                            "closed stale update-ready notification"
                        );
                    }
                }
                self.store.save(&self.state);
            }
            NoticeAction::None => {
                if self.state.suppressed().len() != suppressed_before {
                    self.store.save(&self.state);
                }
            }
        }
    }

    /// Handles `org.freedesktop.Notifications.ActionInvoked(id, action_key)`.
    pub fn handle_action_invoked(&mut self, id: u32, action_key: &str) {
        let matches = self.state.active().is_some_and(|a| a.id == id)
            && matches!(action_key, ACTION_DEFAULT | ACTION_OPEN_SETTINGS);
        if matches {
            tracing::info!(
                id,
                action = action_key,
                "opening Settings -> System Updates"
            );
            if let Err(e) = self.opener.open_updates_page() {
                tracing::warn!(error = %e, "could not open Settings");
            }
        }
    }

    /// Handles `org.freedesktop.Notifications.NotificationClosed(id, reason)`.
    pub fn handle_notification_closed(&mut self, id: u32) {
        let was_active = self.state.active().is_some_and(|a| a.id == id);
        self.state.mark_closed(id);
        if was_active {
            self.store.save(&self.state);
        }
    }
}

/// Runs the user session notifier (`alder-updated --notify`) until the session ends.
#[must_use]
pub fn run_notifier() -> glib::ExitCode {
    let system = match gio::bus_get_sync(gio::BusType::System, Cancellable::NONE) {
        Ok(c) => c,
        Err(e) => {
            tracing::error!(error = %e, "no system bus");
            return glib::ExitCode::FAILURE;
        }
    };
    let session = match gio::bus_get_sync(gio::BusType::Session, Cancellable::NONE) {
        Ok(c) => c,
        Err(e) => {
            tracing::error!(error = %e, "no session bus");
            return glib::ExitCode::FAILURE;
        }
    };

    let notifier = Rc::new(RefCell::new(SessionNotifier::new(
        DbusNotifications::new(session.clone()),
        AlderSettingsOpener,
        FileNoticeStore::new(FileNoticeStore::default_path()),
    )));

    // Listen for clicks on our notification.
    let action_notifier = Rc::clone(&notifier);
    let _action_sub = session.subscribe_to_signal(
        Some(NOTIFICATIONS_BUS),
        Some(NOTIFICATIONS_IFACE),
        Some("ActionInvoked"),
        Some(NOTIFICATIONS_PATH),
        None,
        DBusSignalFlags::NONE,
        move |signal| {
            if let Some((id, key)) = signal.parameters.get::<(u32, String)>() {
                action_notifier.borrow_mut().handle_action_invoked(id, &key);
            }
        },
    );

    // Listen for notification dismissal.
    let close_notifier = Rc::clone(&notifier);
    let _close_sub = session.subscribe_to_signal(
        Some(NOTIFICATIONS_BUS),
        Some(NOTIFICATIONS_IFACE),
        Some("NotificationClosed"),
        Some(NOTIFICATIONS_PATH),
        None,
        DBusSignalFlags::NONE,
        move |signal| {
            if let Some((id, _reason)) = signal.parameters.get::<(u32, u32)>() {
                close_notifier.borrow_mut().handle_notification_closed(id);
            }
        },
    );

    // Listen for `dev.alderlinux.Update1.Changed` on the system bus.
    let changed_notifier = Rc::clone(&notifier);
    let _changed_sub = system.subscribe_to_signal(
        Some(BUS_NAME),
        Some(INTERFACE),
        Some("Changed"),
        Some(OBJECT_PATH),
        None,
        DBusSignalFlags::NONE,
        move |signal| {
            if let Some((json,)) = signal.parameters.get::<(String,)>() {
                match StatusSummary::from_json(&json) {
                    Ok(summary) => changed_notifier.borrow_mut().handle_status(&summary),
                    Err(e) => tracing::warn!(error = %e, "ignoring malformed Changed JSON"),
                }
            }
        },
    );

    // Check once at session start; retry once shortly after if the daemon was still waking up.
    match call_status(&system) {
        Ok(summary) => notifier.borrow_mut().handle_status(&summary),
        Err(e) => {
            tracing::warn!(error = %e, "initial dev.alderlinux.Update1.Status failed; retrying once");
            let retry_system = system.clone();
            let retry_notifier = Rc::clone(&notifier);
            glib::timeout_add_local_once(Duration::from_secs(5), move || {
                match call_status(&retry_system) {
                    Ok(summary) => retry_notifier.borrow_mut().handle_status(&summary),
                    Err(err) => {
                        tracing::warn!(error = %err, "retry dev.alderlinux.Update1.Status failed");
                    }
                }
            });
        }
    }

    glib::MainLoop::new(None, false).run();
    glib::ExitCode::SUCCESS
}
