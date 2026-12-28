//! The window's side of the one lifecycle writer (#960). The window's process is the service
//! while a window is open: `dev.alderlinux.Groves1` (version 4) is served by the toolkit-free
//! [`groves_backend::host::server::Host`], attached to this process with the runtime lock, and the cards
//! ask it to start a grove and to change the default. The window decides nothing about either: it
//! hears of changes, and shows what Podman and the host report.
//!
//! Still the window's own, until the jobs of #961 and #962 move them into the host: making a
//! grove from a custom image, package updates, Reset, Recreate, Delete, limits and exports.

use crate::ui::app::Msg;
use crate::ui::channel::Sender;
use groves_backend::host::lock::RuntimeLock;
use groves_backend::host::run::{Attached, Hooks};
use groves_backend::host::server::Config;
use groves_kernel::GroveId;
use groves_model::coordinator::{Intent, Outcome};
use libadwaita as adw;

/// Why the host did not take a start.
#[derive(Debug)]
pub enum Refusal {
    /// Not yet: Podman has not been read since the grove was last touched.
    NotReady,
    /// Refused, in words.
    Other(String),
}

/// The host attached to this process, once the window has its connection.
#[derive(Default)]
pub struct Guest {
    attached: Option<Attached>,
}

impl Guest {
    /// Attach the host to the application's connection. `lock` is the runtime lock taken before
    /// the window began (see [`take_lock`]).
    pub fn attach(&mut self, app: &adw::Application, sender: &Sender<Msg>, lock: RuntimeLock) {
        use gio::prelude::*;
        let Some(conn) = app.dbus_connection() else {
            tracing::warn!("no session bus: Groves is not served and writes nothing");
            return;
        };
        let Some(paths) = groves_backend::engine::Paths::from_env() else {
            tracing::warn!("HOME is not set: Groves is not served");
            return;
        };
        let (changed, terminal) = (sender.clone(), sender.clone());
        let hooks = Hooks {
            changed: Box::new(move || changed.emit(Msg::HostChanged)),
            open_terminal: Box::new(move |id| terminal.emit(Msg::OpenTerminal(id))),
        };
        let config = Config {
            paths,
            epoch: 0,
            socket: None,
            idle: groves_backend::host::server::IDLE,
            retry: groves_backend::host::server::RETRY,
        };
        match Attached::attach(&conn, lock, config, hooks) {
            Ok(attached) => self.attached = Some(attached),
            Err(code) => tracing::warn!("could not serve Groves1: {code:?}"),
        }
    }

    /// Tell the host whether the window is on screen.
    pub fn set_shown(&self, shown: bool) {
        if let Some(a) = &self.attached {
            a.with(|h| h.set_shown(shown));
        }
    }

    /// Whether the host has work in flight (a start, a job): Groves stays up for it.
    pub fn working(&self) -> bool {
        self.attached
            .as_ref()
            .is_some_and(|a| a.with(|h| h.working()))
    }

    /// Start a grove through the host's reducer: one job however many ask, ended by a fresh
    /// reading.
    ///
    /// # Errors
    ///
    /// [`Refusal::NotReady`] while the host has not read Podman since it last touched this grove
    /// (a stop a moment ago): ask again shortly. Otherwise why it refused, or that there is no
    /// host at all.
    pub fn start(&self, id: &GroveId) -> Result<(), Refusal> {
        let Some(a) = &self.attached else {
            return Err(Refusal::Other(
                "Groves is not serving: another service holds the lock".into(),
            ));
        };
        a.with(|h| h.start(id, Intent::Start))
            .map(|_| ())
            .map_err(|f| {
                if f.name.ends_with("NotReady") {
                    Refusal::NotReady
                } else {
                    Refusal::Other(f.message)
                }
            })
    }

    /// Stop a grove through the host.
    ///
    /// # Errors
    ///
    /// Why the host refused, or that there is no host.
    pub fn stop(&self, id: &GroveId) -> Result<(), String> {
        let Some(a) = &self.attached else {
            return Err("Groves is not serving: another service holds the lock".into());
        };
        a.with(|h| h.stop(id)).map_err(|f| f.message)
    }

    /// How the host's last start of this grove ended, if it has.
    pub fn outcome(&self, id: &GroveId) -> Option<Outcome> {
        self.attached.as_ref()?.with(|h| h.last_outcome(id))
    }

    /// Choose the grove new terminals open in (`None`: none), committed by the host.
    ///
    /// # Errors
    ///
    /// Why it could not be written.
    pub fn set_default(&self, chosen: Option<GroveId>) -> Result<(), String> {
        let Some(a) = &self.attached else {
            return Err("Groves is not serving: another service holds the lock".into());
        };
        a.with(|h| h.set_default_id(chosen)).map_err(|f| f.message)
    }

    /// The default as the host holds it, once the host has read it (`None` before then).
    pub fn default_if_ready(&self) -> Option<Option<GroveId>> {
        self.attached.as_ref()?.with(|h| {
            matches!(h.link(), groves_backend::host::server::Link::Ready)
                .then(|| h.default_id().cloned())
        })
    }
}

thread_local! {
    static LOCK: std::cell::RefCell<Option<RuntimeLock>> = const { std::cell::RefCell::new(None) };
}

/// Take the runtime lock before anything is shown or written: one writer for each user. Called
/// once, before the application starts.
///
/// # Errors
///
/// The words to print and the status to exit with: 73 when another service holds the lock, 74
/// when there is no safe runtime directory.
pub fn take_lock() -> Result<(), (String, u8)> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").ok_or_else(|| {
        (
            "groves: XDG_RUNTIME_DIR is not set; use the logged-in user's session".to_owned(),
            74,
        )
    })?;
    match RuntimeLock::acquire(std::path::Path::new(&dir)) {
        Ok(lock) => {
            LOCK.with(|l| *l.borrow_mut() = Some(lock));
            Ok(())
        }
        Err(groves_backend::host::lock::LockError::Busy(path)) => Err((
            format!(
                "groves: another Groves service is running ({} is held); close it first",
                path.display()
            ),
            73,
        )),
        Err(e) => Err((format!("groves: {e}"), 74)),
    }
}

/// The lock [`take_lock`] took.
pub fn lock() -> Option<RuntimeLock> {
    LOCK.with(|l| l.borrow_mut().take())
}
