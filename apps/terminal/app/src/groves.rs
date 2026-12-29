//! Keep a single subscription and deadline through lookup, revalidation and Start.
mod lookup;
use alder_terminal_model::{Event, PaneId, Placement};
use groves_core::{
    kernel::GroveName,
    port::{GroveInfo, Groves},
};
use libadwaita::{gio, glib};
pub use lookup::{INITIAL, Lookup, Lookups, WAIT};
use std::{cell::Cell, rc::Rc, time::Instant};

pub fn roots(home: std::path::PathBuf) -> groves_core::location::Roots {
    groves_core::location::Roots {
        groves: home.join("Groves"),
        home,
    }
}

pub enum Read {
    Default,
    Named(GroveName, Placement),
}

pub async fn rows(
    lookup: Option<&Lookup>,
    name: Option<&GroveName>,
    end: Instant,
) -> Vec<GroveInfo> {
    let Some(lookup) = lookup else { return vec![] };
    lookup.rows(name, end).await.unwrap_or_default()
}

impl Read {
    pub async fn answer(
        self,
        lookup: Option<&Lookup>,
        end: Instant,
    ) -> (Event, Option<Vec<GroveInfo>>) {
        match self {
            Self::Default => match lookup {
                Some(lookup) => match lookup.rows(None, end).await {
                    Some(list) => {
                        let default = list.iter().find(|row| row.is_default).cloned();
                        (Event::DefaultRead(Ok(default)), Some(list))
                    }
                    None => (
                        Event::DefaultRead(Err(groves_core::port::PortError::Unavailable(
                            "Groves is unavailable".into(),
                        ))),
                        Some(Vec::new()),
                    ),
                },
                None => (
                    Event::DefaultRead(Err(groves_core::port::PortError::Unavailable(
                        "Groves is unavailable".into(),
                    ))),
                    Some(Vec::new()),
                ),
            },
            Self::Named(name, place) => {
                let list = rows(lookup, Some(&name), end).await;
                (Event::GroveRead(name, place, list), None)
            }
        }
    }
}

/// Dropping the owner (window, popup or pending pane) cancels delivery.
pub struct Task(glib::JoinHandle<()>);

impl Task {
    pub fn new(work: impl Future<Output = ()> + 'static) -> Self {
        Self(glib::MainContext::ref_thread_default().spawn_local(work))
    }
}

impl Drop for Task {
    fn drop(&mut self) {
        self.0.abort();
    }
}

pub struct Pending {
    _task: Task,
    start: Rc<Cell<bool>>,
}

impl Pending {
    pub fn start(&self) {
        self.start.set(true);
    }

    pub fn new(
        id: PaneId,
        name: GroveName,
        lookup: Rc<Lookup>,
        end: Instant,
        send: crate::header::SendEvent,
    ) -> Self {
        let start = Rc::new(Cell::new(false));
        let requested = start.clone();
        let task = Task::new(async move {
            loop {
                let status = lookup.rows(Some(&name), end).await.and_then(|rows| {
                    rows.into_iter()
                        .find(|row| row.name == name)
                        .map(|row| row.state)
                });
                if end.saturating_duration_since(Instant::now()) <= lookup::FINAL_CHECK {
                    send(Event::GroveDeadline(id, status));
                    return;
                }
                send(Event::GroveStatus(id, status));
                // The reducer alone requests Start, at most once. Even a successful
                // reply only authorises another read, never entry.
                let next = if requested.replace(false) {
                    lookup.start(name.clone(), end).await
                } else {
                    lookup.wait(&name, end).await
                };
                if next.is_none() {
                    send(Event::GroveStatus(id, None));
                    return;
                }
            }
        });
        Self { _task: task, start }
    }
}

/// Open the app, not the door to an existing grove: there is no name yet.
pub async fn open_app(bus: Option<gio::DBusConnection>) -> Result<(), String> {
    use alder_apps_gio::{Dirs, GioApps, GioLauncher};
    let bus = bus.ok_or("No session bus")?;
    // Read the desktop catalogue off GTK; GioLauncher activates asynchronously
    // on the main context. An App plan makes no calls through the Groves port.
    let apps = alder_ui::tasks::spawn_blocking(move || {
        let apps = GioApps::new(Dirs::from_environment());
        alder_apps::Apps::list(&apps).map_err(|e| e.to_string())
    })
    .await
    .map_err(|failure| format!("Cannot list apps: {failure:?}"))??;
    let snapshot = alder_apps::open::Snapshot {
        apps,
        ..Default::default()
    };
    launch(
        &snapshot,
        &lookup::client(bus),
        &GioLauncher::without_token(),
    )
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
mod tests;

#[cfg(test)]
mod launch_tests {
    use super::*;
    use groves_core::fake::FakeGroves;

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
}
