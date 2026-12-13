//! The service can acknowledge Start before a grove is ready. Keep a watch
//! only until that pane starts, closes or falls back to the host.
use groves_core::{
    fake::FakeGroves,
    kernel::GroveName,
    port::{Change, GroveState, Groves, Subscription},
};
use libadwaita::glib;
use std::{cell::Cell, rc::Rc};

/// #439 replaces this factory with the session client. No service is a normal case.
pub fn port() -> Rc<dyn Groves> {
    Rc::new(FakeGroves::unavailable())
}

pub struct Pending {
    _watch: Subscription,
    deadline: glib::JoinHandle<()>,
    name: GroveName,
    removed: Rc<Cell<bool>>,
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.deadline.abort();
    }
}

impl Pending {
    /// Acknowledgement is not readiness: check again even without a signal.
    pub fn start(&self, port: &dyn Groves) -> Option<GroveState> {
        if self.removed.get() {
            return None;
        }
        port.start(&self.name).ok()?;
        self.status(port)
    }

    /// Read the named row again at delivery, never the possibly new default.
    pub fn status(&self, port: &dyn Groves) -> Option<GroveState> {
        if self.removed.get() {
            return None;
        }
        port.list()
            .ok()?
            .into_iter()
            .find(|g| g.name == self.name)
            .map(|g| g.state)
    }
}

#[derive(Clone, Copy)]
pub enum Wake {
    Check,
    Deadline,
}

/// Queue delivery: the fake can announce a change inside `start`.
pub fn watch(port: &dyn Groves, name: GroveName, wake: impl Fn(Wake) + 'static) -> Pending {
    // Bound the entire wait: a vanished service may never announce a change.
    const START_DEADLINE_SECS: u32 = 30;
    let removed = Rc::new(Cell::new(false));
    let gone = removed.clone();
    let wake = Rc::new(wake);
    let changed = wake.clone();
    let watched = name.clone();
    let subscription = port.watch(Box::new(move |change| match change {
        Change::Changed { name, .. } if name == &watched => changed(Wake::Check),
        Change::Removed(name) if name == &watched => {
            gone.set(true);
            changed(Wake::Check);
        }
        Change::Changed { .. } | Change::Removed(_) => (),
    }));
    wake(Wake::Check);
    let deadline = glib::MainContext::ref_thread_default().spawn_local(async move {
        glib::timeout_future_seconds(START_DEADLINE_SECS).await;
        wake(Wake::Deadline);
    });
    Pending {
        _watch: subscription,
        deadline,
        name,
        removed,
    }
}

/// Open the app, not the door to an existing grove: there is no name yet.
pub fn open_app(port: &dyn Groves) -> Result<(), String> {
    use alder_apps_gio::{Dirs, GioApps, GioLauncher};
    let apps = GioApps::new(Dirs::from_environment());
    // An app activation needs neither MIME handlers nor a preferred terminal.
    let snapshot = alder_apps::open::Snapshot {
        apps: alder_apps::Apps::list(&apps).map_err(|e| e.to_string())?,
        ..Default::default()
    };
    launch(&snapshot, port, &GioLauncher::without_token())
}

fn launch(
    snapshot: &alder_apps::open::Snapshot,
    port: &dyn Groves,
    launcher: &dyn alder_apps::open::Launcher,
) -> Result<(), String> {
    use alder_apps::{door::DoorApp, open};
    let target = open::Target::App(DoorApp::Groves.app_id());
    let offer = open::offers(&target, snapshot, &[])
        .into_iter()
        .find(|offer| offer.label == open::OpenLabel::Open)
        .ok_or("Groves is not installed")?;
    let plan = open::plan(&offer, snapshot, &[]).map_err(|e| format!("{e:?}"))?;
    open::run(&plan, port, launcher).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use groves_core::{
        fake::Request,
        port::{PortError, Row},
    };

    #[test]
    fn new_grove_activates_the_app_not_a_named_grove() {
        use alder_apps::{
            AppEntry,
            door::DoorApp,
            open::{FakeLauncher, Launch, Snapshot},
        };
        let id = DoorApp::Groves.app_id();
        let port = FakeGroves::unavailable();
        let launcher = FakeLauncher::new();
        let mut snapshot = Snapshot::default();
        assert!(launch(&snapshot, &port, &launcher).is_err());
        snapshot.apps.push(AppEntry::new(id.clone(), "Groves"));
        launch(&snapshot, &port, &launcher).unwrap();
        assert_eq!(launcher.launched(), [Launch::Activate(id)]);
        assert!(port.requests().is_empty());
    }

    fn stopped() -> (Rc<FakeGroves>, GroveName) {
        let row = Row {
            name: "work".into(),
            image: "ubuntu:latest".into(),
            state: "stopped".into(),
            updates: -1,
            is_default: true,
        };
        (
            Rc::new(FakeGroves::new("/Groves", &[row])),
            GroveName::parse("work").unwrap(),
        )
    }

    #[test]
    fn subscribes_before_start_rechecks_on_delivery_and_stops_watching_on_drop() {
        let ctx = glib::MainContext::new();
        ctx.with_thread_default(|| {
            let (port, name) = stopped();
            let wakes = Rc::new(Cell::new(0));
            let received = wakes.clone();
            let pending = watch(port.as_ref(), name.clone(), move |_| {
                received.set(received.get() + 1)
            });
            assert!(port.requests().is_empty());
            assert_eq!(pending.status(port.as_ref()), Some(GroveState::Stopped));
            assert_eq!(pending.start(port.as_ref()), Some(GroveState::Running));
            assert_eq!(port.requests(), [Request::Start(name.clone())]);
            // Both the initial recheck and the synchronous change.
            assert_eq!(wakes.get(), 2);
            assert_eq!(pending.status(port.as_ref()), Some(GroveState::Running));
            drop(pending);
            port.set_state(&name, GroveState::Stopped, None);
            assert_eq!(wakes.get(), 2);
        })
        .unwrap();
    }

    #[test]
    fn removal_cancels_entry_and_refused_start_is_not_readiness() {
        let ctx = glib::MainContext::new();
        ctx.with_thread_default(|| {
            let (port, name) = stopped();
            let pending = watch(port.as_ref(), name.clone(), |_| {});
            port.remove(&name);
            assert_eq!(pending.status(port.as_ref()), None);
            assert_eq!(pending.start(port.as_ref()), None);
            assert!(port.requests().is_empty());
            let (port, name) = stopped();
            port.fail_next(PortError::Refused("could not start".into()));
            let pending = watch(port.as_ref(), name, |_| {});
            assert_eq!(pending.start(port.as_ref()), None);
        })
        .unwrap();
    }
}
