//! At most one status worker and one pending location. The existing folder
//! monitor supplies the next listing; Git does not install its own watches.
use std::sync::{
    Arc,
    atomic::AtomicBool,
    mpsc::{self, Receiver, TryRecvError},
};

use alder_apps::{
    Apps,
    open::{self, Launcher, Snapshot},
};
use alder_apps_gio::{Dirs, GioApps};
use alder_config::{ConfigStore, Subscription};
use alder_fileops::{EntryKind, Path, Tree};
use alder_fileops_gio::GioFs;
use alder_files_model::{
    Event, RequestId,
    project::{self, FILES, GIT_SHOW, GitStatus, Project},
};
use alder_view::ActionId;
use groves_core::port::Groves;

use crate::{git::Scan, live::groves};

struct Worker {
    id: RequestId,
    scan: Scan,
    result: Receiver<Option<Project>>,
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.scan.cancel();
    }
}

#[derive(Default)]
pub struct Projects {
    settings: Option<Subscription>,
    enabled: bool,
    current: Option<(RequestId, Path)>,
    pending: bool,
    worker: Option<Worker>,
}

pub fn preferences() -> (Subscription, bool) {
    let store = alder_config_gio::Store::open();
    let subscription = store.watch(&FILES);
    (subscription, store.get(&FILES).0.bool(&GIT_SHOW))
}

impl Projects {
    pub fn configure(&mut self, (settings, enabled): (Subscription, bool)) {
        self.settings = Some(settings);
        self.enabled = enabled;
    }

    pub fn listing(&mut self, current: Option<(RequestId, Path)>) {
        if let Some(worker) = &self.worker {
            worker.scan.cancel();
        }
        self.pending = current.is_some();
        self.current = current;
    }

    /// Re-evaluates the current folder's project handoffs (for example when a grove starts or stops).
    pub fn refresh(&mut self) {
        if self.current.is_some() {
            self.listing(self.current.clone());
        }
    }

    pub fn poll(&mut self, home: &Path) -> Option<Event> {
        if let Some(update) = self
            .settings
            .as_ref()
            .and_then(|settings| settings.drain().pop())
        {
            let show = update.config.bool(&GIT_SHOW);
            if show != self.enabled {
                self.enabled = show;
                self.listing(self.current.clone());
                if !show {
                    return self
                        .current
                        .as_ref()
                        .map(|(id, _)| Event::ProjectRead(*id, None));
                }
            }
        }
        if let Some(worker) = &self.worker {
            if worker.scan.expired() {
                worker.scan.cancel();
            }
            let reply = match worker.result.try_recv() {
                Ok(reply) => reply,
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => {
                    tracing::warn!("Git status worker stopped");
                    None
                }
            };
            let source = worker.id;
            self.worker = None;
            if !self.pending && self.enabled {
                let (id, _) = self.current.as_ref()?;
                return (*id == source).then_some(Event::ProjectRead(source, Some(reply?)));
            }
        }
        if self.pending && self.enabled {
            let (id, path) = self.current.clone()?;
            self.pending = false;
            let home = home.clone();
            let (send, result) = mpsc::channel();
            let scan = Scan::new();
            self.worker = Some(Worker {
                id,
                scan: scan.clone(),
                result,
            });
            if let Err(error) = alder_ui::tasks::push_blocking(move || {
                let result = scan.checkout(&path).and_then(|checkout| {
                    let apps = GioApps::new(Dirs::from_environment());
                    let snapshot = Snapshot::read(&apps, &[]).unwrap_or_else(|error| {
                        tracing::warn!(%error, "cannot list project handoffs");
                        Snapshot::default()
                    });
                    let places = groves(&home).list().unwrap_or_default();
                    project::project(
                        checkout,
                        &project::offers(&home, &path, &snapshot, &places),
                        &snapshot,
                    )
                    .ok()
                });
                let _closed = send.send(result);
            }) {
                tracing::warn!(%error, "cannot queue project scan");
            }
        }
        None
    }
}

pub struct Choice {
    pub action: ActionId,
    pub app: alder_domain::AppId,
    pub cancelled: Arc<AtomicBool>,
}

pub fn handoff(
    home: Path,
    folder: Path,
    token: Option<String>,
    choice: Choice,
) -> alder_ui::tasks::BlockingTask<Result<(), String>> {
    alder_ui::tasks::start_blocking(move || {
        let apps = GioApps::new(Dirs::from_environment());
        let service = groves(&home);
        let launcher = crate::live::launcher(token);
        activate(&home, &folder, &choice, &apps, service.as_ref(), &launcher)
    })
}

fn activate(
    home: &Path,
    folder: &Path,
    choice: &Choice,
    apps: &dyn Apps,
    service: &dyn Groves,
    launcher: &dyn Launcher,
) -> Result<(), String> {
    let plan = || {
        let snapshot = Snapshot::read(apps, &[]).map_err(|e| e.to_string())?;
        let places = service.list().unwrap_or_default();
        let offer = project::offers(home, folder, &snapshot, &places)
            .into_iter()
            .find(|o| {
                o.action().is_some_and(|a| a.id == choice.action)
                    && project::resolved(o, &snapshot).as_ref() == Some(&choice.app)
            })
            .ok_or("This action is no longer available.")?;
        if GioFs::new().stat(folder).map_err(|e| e.to_string())?.kind != EntryKind::Folder {
            return Err("This folder is no longer available.".into());
        }
        open::plan(&offer, &snapshot, &places).map_err(|e| e.to_string())
    };
    crate::grove::run_checked(plan()?, plan, &choice.cancelled, service, launcher)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alder_apps::{
        FakeApps, Fixture,
        open::{FakeLauncher, Launch},
        parse_entry,
    };
    use alder_config::{FakeConfig, Value};
    use alder_fileops_gio::convert;
    use alder_files_model::{Command, State, step};
    use std::sync::atomic::Ordering;
    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn git_show_turns_off_and_cancels_the_current_project() -> TestResult {
        let home = Path::parse("/home/test")?;
        let (_, Command::List(id, folder)) = step(State::default(), Event::GoTo(home.clone()))
        else {
            return Err("expected a listing".into());
        };
        let config = FakeConfig::new();
        let mut projects = Projects::default();
        assert_eq!(FILES.area.file(), "apps/files.toml");
        projects.configure((config.watch(&FILES), config.get(&FILES).0.bool(&GIT_SHOW)));
        assert!(projects.enabled);
        projects.listing(Some((id, folder)));
        let scan = Scan::new();
        let (_send, result) = mpsc::channel();
        projects.worker = Some(Worker {
            id,
            scan: scan.clone(),
            result,
        });
        config
            .set(&FILES, &GIT_SHOW, Value::Bool(false))
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(projects.poll(&home), Some(Event::ProjectRead(id, None)));
        assert!(scan.expired());
        assert!(!projects.enabled);
        config
            .set(&FILES, &GIT_SHOW, Value::Bool(true))
            .map_err(|e| format!("{e:?}"))?;
        assert!(projects.poll(&home).is_none());
        assert!(projects.enabled && projects.pending);
        Ok(())
    }

    #[test]
    fn handoff_rechecks_the_folder_and_offer_before_launch() -> TestResult {
        let temp = tempfile::tempdir()?;
        let home = convert::path_of(temp.path()).ok_or("temporary home")?;
        let path = temp.path().join("sample project");
        std::fs::create_dir(&path)?;
        let folder = convert::path_of(&path).ok_or("project")?;
        let apps = FakeApps::new(&Fixture {
            entries: vec![parse_entry("org.example.Code", "[Desktop Entry]\nType=Application\nName=Code\nMimeType=x-scheme-handler/vscode;\n").ok_or("code app")?],
            ..Fixture::default()
        });
        let snapshot = Snapshot::read(&apps, &[])?;
        let offers = project::offers(&home, &folder, &snapshot, &[]);
        let action = offers
            .first()
            .and_then(open::Offer::action)
            .ok_or("missing offer")?;
        let service = groves_core::fake::FakeGroves::unavailable();
        let launcher = FakeLauncher::new();
        let mut choice = Choice {
            action: action.id,
            app: alder_domain::AppId::new("org.example.Replaced"),
            cancelled: Arc::default(),
        };
        assert!(activate(&home, &folder, &choice, &apps, &service, &launcher).is_err());
        choice.app = alder_domain::AppId::new("org.example.Code");
        choice.cancelled.store(true, Ordering::Release);
        assert!(activate(&home, &folder, &choice, &apps, &service, &launcher).is_err());
        choice.cancelled.store(false, Ordering::Release);
        assert!(
            activate(
                &home,
                &folder,
                &choice,
                &FakeApps::default(),
                &service,
                &launcher
            )
            .is_err()
        );
        assert!(launcher.launched().is_empty());
        activate(&home, &folder, &choice, &apps, &service, &launcher)?;
        std::fs::remove_dir(&path)?;
        assert!(activate(&home, &folder, &choice, &apps, &service, &launcher).is_err());
        assert!(
            matches!(launcher.launched().as_slice(), [Launch::OpenWith {paths, ..}] if paths == &[path])
        );
        Ok(())
    }

    #[test]
    fn grove_project_handoff_starts_stopped_grove_before_launching_door() -> TestResult {
        use alder_apps::door::{Door, Place};
        use groves_core::{
            fake::{FakeGroves, Request},
            port::Row,
        };

        let temp = tempfile::tempdir()?;
        let home = convert::path_of(temp.path()).ok_or("temporary home")?;
        let grove_root = temp.path().join("Groves");
        let repo = grove_root.join("rust/alder");
        std::fs::create_dir_all(&repo)?;
        let folder = convert::path_of(&repo).ok_or("repo folder")?;
        let service = FakeGroves::new(
            &grove_root,
            &[Row {
                name: "rust".into(),
                image: "fedora:45".into(),
                state: "stopped".into(),
                updates: -1,
                is_default: false,
            }],
        );
        let places = service.list()?;
        let apps = FakeApps::new(&Fixture {
            entries: vec![
                parse_entry(
                    "dev.alderlinux.Terminal",
                    "[Desktop Entry]\nType=Application\nName=Terminal\nExec=alder-terminal\n",
                )
                .ok_or("terminal app")?,
            ],
            ..Fixture::default()
        });
        let snapshot = Snapshot::read(&apps, &[])?;
        let offers = project::offers(&home, &folder, &snapshot, &places);
        let offer = offers.first().ok_or("missing grove terminal offer")?;
        let action = offer.action().ok_or("missing action")?;
        let app = project::resolved(offer, &snapshot).ok_or("missing app")?;
        let launcher = FakeLauncher::new();
        let choice = Choice {
            action: action.id,
            app,
            cancelled: Arc::default(),
        };
        activate(&home, &folder, &choice, &apps, &service, &launcher)?;
        let rust = alder_fileops::GroveName::parse("rust").map_err(|e| e.to_string())?;
        assert_eq!(service.requests(), [Request::Start(rust.clone())]);
        assert_eq!(
            launcher.launched(),
            [Launch::Door(Door::Terminal {
                place: Place::Grove(rust),
                folder: Some(repo),
            })]
        );
        Ok(())
    }
}
