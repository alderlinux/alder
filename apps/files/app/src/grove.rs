//! Carry out a single, explicitly chosen grove door. No alternate host action.
use alder_apps::open::{self, Launcher, Snapshot, Step};
use alder_apps_gio::{Dirs, GioApps};
use alder_fileops::{EntryKind, Path, Tree};
use alder_fileops_gio::GioFs;
use alder_files_model::doors::{Doors, Pick};
use groves_core::port::Groves;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub fn catalogue() -> Result<Snapshot, String> {
    Snapshot::read(&GioApps::new(Dirs::from_environment()), &[]).map_err(|e| e.to_string())
}

pub struct Choice {
    pub doors: Doors,
    pub pick: Pick,
    pub shown: Arc<Snapshot>,
    pub cancelled: Arc<AtomicBool>,
}

impl Choice {
    pub fn live(self, home: &Path, token: Option<String>) -> Result<(), String> {
        let service = crate::live::groves(home);
        let launcher = crate::live::launcher(token);
        self.run(&GioFs::new(), service.as_ref(), catalogue, &launcher)
    }

    fn check_folder(&self, tree: &dyn Tree) -> Result<(), String> {
        // Location is lexical. A symlink in any component can put the actual
        // folder outside the confirmed home, even for a directory argument.
        let mut path = Path::root();
        for name in self.doors.folder().names() {
            path = path.join(name);
            let entry = tree.stat(&path).map_err(|e| e.to_string())?;
            if entry.kind != EntryKind::Folder
                || (&path == self.doors.folder()
                    && self.doors.stamp().is_some_and(|s| s != entry.stamp))
            {
                return Err("This folder has changed.".into());
            }
        }
        Ok(())
    }

    pub fn run(
        &self,
        tree: &dyn Tree,
        service: &dyn Groves,
        catalogue: impl Fn() -> Result<Snapshot, String>,
        launcher: &dyn Launcher,
    ) -> Result<(), String> {
        let plan = |doors: &Doors| -> Result<Vec<Step>, String> {
            let apps = match self.pick {
                Pick::Start => Snapshot::default(),
                Pick::Open(_) => catalogue()?,
            };
            self.check_folder(tree)?;
            let rows = service.list().map_err(|e| e.to_string())?;
            doors
                .plan(&self.pick, &self.shown, &apps, &rows)
                .ok_or_else(|| "This grove action is no longer available.".into())
        };
        run_checked(
            plan(&self.doors)?,
            || plan(&self.doors.started()),
            &self.cancelled,
            service,
            launcher,
        )
    }
}

// Project offers and grove doors can both require a slow Start. Check the
// exact launch again afterwards, including whether the tab still wants it.
pub fn run_checked(
    steps: Vec<Step>,
    recheck: impl FnOnce() -> Result<Vec<Step>, String>,
    cancelled: &AtomicBool,
    service: &dyn Groves,
    launcher: &dyn Launcher,
) -> Result<(), String> {
    let execute = |steps: &[Step]| {
        if cancelled.load(Ordering::Acquire) {
            return Err("This view has changed.".into());
        }
        open::run(steps, service, launcher).map_err(|e| e.to_string())
    };
    if let [start @ Step::StartGrove(_), launch @ Step::Launch(_)] = steps.as_slice() {
        execute(std::slice::from_ref(start))?;
        let fresh = recheck()?;
        if fresh.as_slice() != std::slice::from_ref(launch) {
            return Err("The grove has changed.".into());
        }
        execute(&fresh)
    } else {
        execute(&steps)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alder_apps::{
        door::{Door, Place},
        open::{FakeLauncher, Launch},
    };
    use alder_fileops::{GroveName, MemFs};
    use alder_files_model::{Event, fixtures, step};
    use alder_view::{Job, Readiness};
    use groves_core::{
        fake::{FakeGroves, Request},
        port::GroveState,
    };
    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn explicit_start_and_stopped_folder_handoffs_use_only_the_named_grove() -> TestResult {
        let (state, tree) = fixtures::grove_rust()?;
        let rust = GroveName::parse("rust").map_err(|e| e.to_string())?;
        let service = fixtures::groves();
        let launcher = FakeLauncher::new();
        let apps = Arc::new(fixtures::catalogue().ok_or("missing apps")?);
        let catalogue = || Ok((*apps).clone());
        service.set_state(&rust, GroveState::Stopped, None);
        let state = step(
            state,
            Event::GrovesChanged(fixtures::sample_places(&service)?),
        )
        .0;
        let home = state.doors(None).ok_or("no home")?;
        let start = Choice {
            doors: home,
            pick: Pick::Start,
            shown: apps.clone(),
            cancelled: Arc::default(),
        };
        start.run(&tree, &service, catalogue, &launcher)?;
        assert_eq!(service.requests(), [Request::Start(rust.clone())]);
        assert!(launcher.launched().is_empty());
        assert!(start.run(&tree, &service, catalogue, &launcher).is_err());
        let doors = state
            .doors(Some(state.selection().first().ok_or("no selection")?))
            .ok_or("missing scratch")?;
        let menu = doors.open_in(&apps)?;
        assert_eq!(
            menu.title.ok_or("no heading")?.as_str(),
            "In the rust grove"
        );
        for item in menu.items {
            assert_eq!(item.readiness, Readiness::StartsGroveFirst);
            service.set_state(&rust, GroveState::Stopped, None);
            let choice = Choice {
                doors: doors.clone(),
                pick: Pick::Open(item.id),
                shown: apps.clone(),
                cancelled: Arc::default(),
            };
            choice.run(&tree, &service, catalogue, &launcher)?;
            assert_eq!(
                service.requests().last(),
                Some(&Request::Start(rust.clone()))
            );
            let recorded = launcher.launched();
            match (item.job, recorded.last()) {
                (
                    Job::Terminal,
                    Some(Launch::Door(Door::Terminal {
                        place: Place::Grove(name),
                        folder,
                    })),
                ) => {
                    assert_eq!(name, &rust);
                    assert_eq!(
                        folder.as_deref().and_then(std::path::Path::to_str),
                        Some("/home/test/Groves/rust/scratch")
                    );
                }
                (Job::VsCode, Some(Launch::Spawn { argv, .. })) => {
                    assert_eq!(
                        argv.last(),
                        Some(&groves_core::launch::vscode_folder_uri(
                            "rust",
                            "/home/test/Groves/rust/scratch"
                        ))
                    );
                }
                _ => return Err("wrong recorded action".into()),
            }
        }
        assert_eq!(service.requests().len(), 3);
        assert_eq!(launcher.launched().len(), 2);
        assert!(service.terminals_opened().is_empty());
        Ok(())
    }

    #[test]
    fn stale_or_unavailable_doors_fail_closed_without_a_launch() -> TestResult {
        let (state, mut tree) = fixtures::grove_rust()?;
        let rust = GroveName::parse("rust").map_err(|e| e.to_string())?;
        let service = fixtures::groves();
        let launcher = FakeLauncher::new();
        let apps = Arc::new(fixtures::catalogue().ok_or("missing apps")?);
        let catalogue = || Ok((*apps).clone());
        let doors = state
            .doors(Some(state.selection().first().ok_or("no selection")?))
            .ok_or("missing scratch")?;
        let item = doors
            .open_in(&apps)?
            .items
            .into_iter()
            .next()
            .ok_or("no terminal")?;
        let choice = Choice {
            doors,
            pick: Pick::Open(item.id),
            shown: apps.clone(),
            cancelled: Arc::default(),
        };
        choice.cancelled.store(true, Ordering::Release);
        assert!(choice.run(&tree, &service, catalogue, &launcher).is_err());
        choice.cancelled.store(false, Ordering::Release);
        assert!(
            choice
                .run(&tree, &FakeGroves::unavailable(), catalogue, &launcher)
                .is_err()
        );
        assert!(
            choice
                .run(&tree, &service, || Ok(Snapshot::default()), &launcher)
                .is_err()
        );
        let other = fixtures::groves();
        other.remove(&rust);
        assert!(choice.run(&tree, &other, catalogue, &launcher).is_err());
        let link = MemFs::build().link("/home/test/Groves").finish()?;
        assert!(choice.run(&link, &service, catalogue, &launcher).is_err());
        tree.outside_rename(
            choice.doors.folder(),
            &Path::parse("/home/test/Groves/rust/old")?,
        )?;
        tree.create_folder(choice.doors.folder())?;
        assert!(choice.run(&tree, &service, catalogue, &launcher).is_err());
        assert!(launcher.launched().is_empty() && service.requests().is_empty());
        Ok(())
    }

    #[test]
    fn cancelling_during_start_prevents_even_an_unchanged_launch() -> TestResult {
        let service = fixtures::groves();
        let rust = GroveName::parse("rust").map_err(|e| e.to_string())?;
        service.set_state(&rust, GroveState::Stopped, None);
        let launcher = FakeLauncher::new();
        let cancelled = Arc::new(AtomicBool::new(false));
        let flag = cancelled.clone();
        let _watch = service.watch(Box::new(move |_| flag.store(true, Ordering::Release)));
        let launch = Step::Launch(Launch::Door(Door::Terminal {
            place: Place::Grove(rust.clone()),
            folder: Some("/home/test/Groves/rust".into()),
        }));
        assert!(
            run_checked(
                vec![Step::StartGrove(rust.clone()), launch.clone()],
                || Ok(vec![launch]),
                &cancelled,
                &service,
                &launcher,
            )
            .is_err()
        );
        assert_eq!(service.requests(), [Request::Start(rust)]);
        assert!(launcher.launched().is_empty());
        Ok(())
    }

    #[test]
    fn removal_during_start_prevents_the_second_step() -> TestResult {
        let (state, tree) = fixtures::grove_rust()?;
        let rust = GroveName::parse("rust").map_err(|e| e.to_string())?;
        let service = fixtures::groves();
        service.set_state(&rust, GroveState::Stopped, None);
        let state = step(
            state,
            Event::GrovesChanged(fixtures::sample_places(&service)?),
        )
        .0;
        let doors = state.doors(None).ok_or("no home")?;
        let apps = Arc::new(fixtures::catalogue().ok_or("missing apps")?);
        let action = doors
            .open_in(&apps)?
            .items
            .into_iter()
            .find(|i| i.job == Job::Terminal)
            .ok_or("no terminal")?;
        let choice = Choice {
            doors,
            pick: Pick::Open(action.id),
            shown: apps.clone(),
            cancelled: Arc::default(),
        };
        let launcher = FakeLauncher::new();
        let script = service.clone();
        let _watch = service.watch(Box::new(move |change| {
            if let groves_core::port::Change::Changed { name, .. } = change {
                script.remove(name);
            }
        }));
        assert!(
            choice
                .run(&tree, &service, || Ok((*apps).clone()), &launcher)
                .is_err()
        );
        assert_eq!(service.requests(), [Request::Start(rust)]);
        assert!(launcher.launched().is_empty());
        Ok(())
    }
}
