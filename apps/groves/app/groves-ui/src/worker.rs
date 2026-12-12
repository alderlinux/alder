//! Background work. Every blocking call to the engine runs here, on its own
//! thread, and reports back as a message; nothing in the UI thread waits.

use crate::app::Msg;
use groves_core::definition::{Definition, LABEL_MANAGER, MANAGER_DISTROBOX};
use groves_core::location::Roots;
use groves_engine::{Engine, EngineError};
use groves_kernel::GroveId;
use relm4::Sender;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub type Tx = Sender<Msg>;

pub fn spawn(f: impl FnOnce() + Send + 'static) {
    std::thread::spawn(f);
}

pub fn connect(tx: Tx) {
    spawn(move || {
        let result = groves_engine::Paths::from_env()
            .ok_or_else(|| EngineError::Launch("HOME is not set".into()))
            .and_then(|p| Engine::connect(p, None))
            .map(Arc::new)
            .map_err(|e| groves_engine::diagnose(&e));
        tx.emit(Msg::Connected(result));
    });
}

pub fn refresh(engine: Arc<Engine>, tx: Tx) {
    spawn(move || {
        let result = groves_engine::load_definitions(&engine.paths)
            .and_then(|defs| engine.snapshot(&defs).map(|s| (defs, s)))
            .map_err(|e| e.to_string());
        tx.emit(Msg::Snapshot(result));
    });
}

/// Container events: any change refreshes the picture at once.
pub fn watch_events(engine: Arc<Engine>, tx: Tx, stop: Arc<AtomicBool>) {
    spawn(move || {
        let label = format!("{LABEL_MANAGER}={MANAGER_DISTROBOX}");
        while !stop.load(Ordering::Relaxed) {
            let t = tx.clone();
            if let Err(e) = engine.client.watch_events(&label, &stop, |_| {
                t.emit(Msg::PodmanChanged);
                true
            }) {
                tracing::warn!("the event stream ended: {e}");
            }
            // Podman restarted or the stream broke: wait, then reconnect.
            std::thread::sleep(Duration::from_secs(2));
        }
    });
}

/// Live stats of the running groves, every two seconds. Disk sizes are
/// measured on their own thread, so a slow measurement never delays them.
pub fn watch_stats(
    engine: Arc<Engine>,
    tx: Tx,
    running: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
) {
    let (engine2, tx2, stop2) = (engine.clone(), tx.clone(), stop.clone());
    spawn(move || {
        let mut waited = 0u32;
        while !stop2.load(Ordering::Relaxed) {
            if waited == 0 {
                let all = engine2
                    .client
                    .list_containers(&format!("{LABEL_MANAGER}={MANAGER_DISTROBOX}"))
                    .unwrap_or_default();
                // Each size is sent the moment it is known.
                for c in all {
                    if let Ok(i) = engine2.client.inspect_container(c.name()) {
                        tx2.emit(Msg::Disk {
                            name: c.name().to_owned(),
                            rw: i.size_rw.and_then(|n| u64::try_from(n).ok()),
                        });
                    }
                }
            }
            waited = if waited >= 30 {
                0
            } else {
                waited.saturating_add(1)
            };
            std::thread::sleep(Duration::from_secs(1));
        }
    });
    spawn(move || {
        while !stop.load(Ordering::Relaxed) {
            let names = running.lock().map(|g| g.clone()).unwrap_or_default();
            if !names.is_empty() {
                if let Ok(samples) = engine.stats(&names) {
                    tx.emit(Msg::Stats(samples));
                }
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    });
}

/// Measure one grove's writable layer now and report it.
pub fn measure_disk(engine: Arc<Engine>, tx: Tx, name: String) {
    spawn(move || {
        if let Ok(i) = engine.client.inspect_container(&name) {
            tx.emit(Msg::Disk {
                name,
                rw: i.size_rw.and_then(|n| u64::try_from(n).ok()),
            });
        }
    });
}

pub fn create(
    engine: Arc<Engine>,
    tx: Tx,
    def: Definition,
    cancel: Arc<AtomicBool>,
    rebuild: bool,
) {
    spawn(move || {
        let id = def.id.clone();
        let t = tx.clone();
        let i = id.clone();
        let mut progress = move |a: String, b: String| t.emit(Msg::Progress(i.clone(), a, b));
        let result = if rebuild {
            engine.rebuild(&def, &cancel, &mut progress)
        } else {
            engine.create(&def, &cancel, &mut progress)
        };
        tx.emit(Msg::CreateDone(id, result.map_err(|e| e.to_string())));
    });
}

pub fn start(
    engine: Arc<Engine>,
    tx: Tx,
    id: groves_kernel::GroveId,
    name: String,
    then: Option<Msg>,
) {
    spawn(move || {
        let r = engine.start(&name).map_err(|e| e.to_string());
        let ok = r.is_ok();
        tx.emit(Msg::Started(id, r));
        if ok {
            if let Some(m) = then {
                tx.emit(m);
            }
        }
    });
}

pub fn stop(engine: Arc<Engine>, tx: Tx, name: String) {
    spawn(move || {
        if let Err(e) = engine.stop(&name) {
            tx.emit(Msg::Toast(format!("Could not stop {name}: {e}")));
        }
        tx.emit(Msg::PodmanChanged);
    });
}

pub fn update(
    engine: Arc<Engine>,
    tx: Tx,
    id: groves_kernel::GroveId,
    name: String,
    start_first: bool,
) {
    spawn(move || {
        let began = std::time::Instant::now();
        if start_first {
            if let Err(e) = engine.start(&name) {
                tx.emit(Msg::UpdateDone(id, Err(e.to_string()), began.elapsed()));
                return;
            }
        }
        let t = tx.clone();
        let i = id.clone();
        let t2 = tx.clone();
        let i2 = id.clone();
        let result = engine.update(
            &name,
            &mut move |a, b| t.emit(Msg::Progress(i.clone(), a, b)),
            &mut move |text| t2.emit(Msg::UpdateLog(i2.clone(), text.to_owned())),
        );
        let still = engine.check_updates(&name).ok().flatten();
        tx.emit(Msg::Updates(id.clone(), still));
        tx.emit(Msg::UpdateDone(
            id,
            result.map_err(|e| e.to_string()),
            began.elapsed(),
        ));
    });
}

pub fn stop_after_update(engine: Arc<Engine>, name: String) {
    spawn(move || {
        if let Err(e) = engine.stop(&name) {
            tracing::warn!("could not stop {name} after its update: {e}");
        }
    });
}

pub fn check_updates(engine: Arc<Engine>, tx: Tx, id: groves_kernel::GroveId, name: String) {
    spawn(move || {
        if let Ok(n) = engine.check_updates(&name) {
            tx.emit(Msg::Updates(id, n));
        }
    });
}

pub fn remove(
    engine: Arc<Engine>,
    tx: Tx,
    id: groves_kernel::GroveId,
    name: String,
    trash_home: Option<std::path::PathBuf>,
) {
    spawn(move || {
        let result = engine.remove(&name).map_err(|e| e.to_string());
        if result.is_ok() {
            // Exports of a deleted grove would point at nothing.
            engine.unexport_all(&name);
        }
        let mut note = None;
        if result.is_ok() {
            if let Some(home) = trash_home {
                use relm4::gtk::gio::prelude::FileExt;
                if let Err(e) =
                    relm4::gtk::gio::File::for_path(&home).trash(relm4::gtk::gio::Cancellable::NONE)
                {
                    note = Some(format!(
                        "The grove was deleted, but its home could not be moved to the Trash: {e}"
                    ));
                }
            }
        }
        tx.emit(Msg::Removed(id, result, note));
    });
}

/// Carry out an `alder-apps` offer for a grove: what is installed is read now, the plan comes
/// from [`crate::open::launches`], and the adapter's launcher starts it. A refusal or a failed
/// launch is a toast in the words of the typed error. `token` is the `xdg-activation` token the
/// caller took on the main thread at the click, so the launched app may take focus.
pub fn launch(
    tx: Tx,
    job: crate::open::Job,
    subject: crate::open::Subject,
    roots: Roots,
    token: Option<String>,
) {
    spawn(move || {
        use alder_apps::open::{Launcher, Snapshot};
        use alder_apps_gio::{Dirs, GioApps, GioLauncher};
        let apps = GioApps::new(Dirs::from_environment());
        let snapshot = Snapshot::read(&apps, &[]).unwrap_or_default();
        let plan = match crate::open::launches(job, &subject, &roots, &snapshot) {
            Ok(plan) => plan,
            Err(words) => return tx.emit(Msg::Toast(words)),
        };
        let launcher = GioLauncher::new(move || token.clone());
        for step in &plan {
            if let Err(e) = launcher.launch(step) {
                return tx.emit(Msg::Toast(crate::open::failed(job, &e)));
            }
        }
    });
}

/// Is VS Code here the Flatpak?
fn code_is_flatpak() -> bool {
    std::process::Command::new("flatpak")
        .args(["info", groves_engine::VSCODE_FLATPAK_ID])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Ask what VS Code still needs before it can attach to a grove, and whether the user agreed to
/// that before (#308). Reads files and asks Flatpak, so it runs off the main thread.
pub fn check_code(engine: Arc<Engine>, tx: Tx, id: GroveId, token: Option<String>) {
    spawn(move || {
        let setup = groves_engine::VscodeSetup::new(&engine.paths, code_is_flatpak());
        tx.emit(Msg::CodeChecked(
            id,
            setup.missing(),
            setup.consented(),
            token,
        ));
    });
}

/// Set VS Code up for groves: the extension and the way to Podman. The user has agreed.
pub fn prepare_code(engine: Arc<Engine>, tx: Tx, id: GroveId, token: Option<String>) {
    spawn(move || {
        let setup = groves_engine::VscodeSetup::new(&engine.paths, code_is_flatpak());
        let result = setup
            .record_consent()
            .and_then(|()| {
                setup.apply(setup.missing(), &mut |argv| {
                    let (program, args) = argv.split_first().ok_or("nothing to run")?;
                    let out = std::process::Command::new(program)
                        .args(args)
                        .output()
                        .map_err(|e| e.to_string())?;
                    if out.status.success() {
                        Ok(())
                    } else {
                        Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
                    }
                })
            })
            .map_err(|e| e.to_string());
        tx.emit(Msg::CodePrepared(id, result, token));
    });
}

/// Change a grove's limits, then report what was asked for.
pub fn change_limits(
    engine: Arc<Engine>,
    tx: Tx,
    def: Definition,
    cpu: Option<u32>,
    memory: Option<u64>,
) {
    spawn(move || {
        let result = engine
            .change_limits(&def, cpu, memory)
            .map_err(|e| e.to_string());
        tx.emit(Msg::LimitsDone(def.id, result, cpu, memory));
    });
}

/// Read the memory a running grove holds against its limit, for the Limits sheet. `None` when it
/// cannot be read: the sheet then treats the use as unknown, never as zero.
pub fn memory_in_use(engine: Arc<Engine>, tx: Tx, id: GroveId, name: String) {
    spawn(move || tx.emit(Msg::LimitsUse(id, engine.memory_in_use(&name).ok())));
}

/// Read the exports from the host's files.
pub fn load_exports(engine: Arc<Engine>, tx: Tx) {
    spawn(move || tx.emit(Msg::Exports(engine.list_exports())));
}

/// Start the grove if it is stopped, then list the apps installed in it.
pub fn list_apps(engine: Arc<Engine>, tx: Tx, id: groves_kernel::GroveId, name: String) {
    spawn(move || {
        let result = engine
            .start(&name)
            .and_then(|()| engine.list_apps(&name))
            .map_err(|e| e.to_string());
        tx.emit(Msg::ExportChoices(id, result));
    });
}

/// Export the chosen apps and the command, if one was typed.
pub fn export(
    engine: Arc<Engine>,
    tx: Tx,
    id: groves_kernel::GroveId,
    name: String,
    apps: Vec<groves_core::export::App>,
    command: Option<String>,
) {
    spawn(move || {
        let mut done = Vec::new();
        let mut failure = None;
        for app in &apps {
            match engine.export_app(&name, app) {
                Ok(()) => done.push(app.name.clone()),
                Err(e) => {
                    failure = Some(e.to_string());
                    break;
                }
            }
        }
        if failure.is_none() {
            if let Some(cmd) = &command {
                match engine.export_command(&name, cmd) {
                    Ok(()) => done.push(cmd.clone()),
                    Err(e) => failure = Some(e.to_string()),
                }
            }
        }
        let result = match failure {
            Some(e) if done.is_empty() => Err(e),
            // Part done: say what was, and let the next listing show the rest.
            Some(_) | None => Ok(done),
        };
        tx.emit(Msg::ExportDone(id, result));
    });
}

pub fn unexport(engine: Arc<Engine>, tx: Tx, item: groves_engine::Export) {
    spawn(move || {
        if let Err(e) = engine.unexport(&item) {
            tx.emit(Msg::Toast(format!("Could not remove it: {e}")));
        }
        tx.emit(Msg::Exports(engine.list_exports()));
    });
}

pub fn save(engine: Arc<Engine>, defs: Vec<Definition>, tx: Tx) {
    spawn(move || {
        if let Err(e) = groves_engine::save_definitions(&engine.paths, &defs) {
            tx.emit(Msg::Toast(format!(
                "Could not save the list of groves: {e}"
            )));
        }
    });
}

/// There is no engine yet when this runs (the socket is why), so the mode is detected.
pub fn enable_socket(tx: Tx) {
    spawn(
        move || match groves_engine::enable_podman_socket(groves_engine::FlatpakMode::detect()) {
            Ok(()) => tx.emit(Msg::Retry),
            Err(e) => tx.emit(Msg::Toast(e.to_string())),
        },
    );
}
