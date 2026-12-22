//! Background work. Every blocking call to the engine runs here, on its own thread, and reports
//! back as an [`Outcome`]; nothing the caller does waits for it.

use crate::{Outcome, Sink};
use groves_core::definition::{Definition, LABEL_MANAGER, MANAGER_DISTROBOX};
use groves_engine::{Engine, EngineError};
use groves_kernel::GroveId;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How long a watcher waits before it reconnects, and between two looks at its stop flag.
const RECONNECT: Duration = Duration::from_secs(2);

/// Run `f` on its own thread.
pub fn spawn(f: impl FnOnce() + Send + 'static) {
    std::thread::spawn(f);
}

/// Connect to Podman with the paths of the environment.
pub fn connect(sink: impl Sink) {
    spawn(move || {
        let result = groves_engine::Paths::from_env()
            .ok_or_else(|| EngineError::Launch("HOME is not set".into()))
            .and_then(|p| Engine::connect(p, None));
        sink.emit(connected(result));
    });
}

/// The outcome of a connection attempt: the engine, or its diagnosis.
#[must_use]
pub fn connected(result: Result<Engine, EngineError>) -> Outcome {
    Outcome::Connected(
        result
            .map(Arc::new)
            .map_err(|e| groves_engine::diagnose(&e)),
    )
}

/// Read the definitions and what Podman reports.
pub fn refresh(engine: Arc<Engine>, sink: impl Sink) {
    spawn(move || {
        let result = groves_engine::load_definitions(&engine.paths)
            .and_then(|defs| engine.snapshot(&defs).map(|s| (defs, s)))
            .map_err(|e| e.to_string());
        sink.emit(Outcome::Snapshot(result));
    });
}

/// Container events: any change refreshes the picture at once.
pub fn watch_events(engine: Arc<Engine>, sink: impl Sink, stop: Arc<AtomicBool>) {
    spawn(move || {
        let label = format!("{LABEL_MANAGER}={MANAGER_DISTROBOX}");
        while !stop.load(Ordering::Relaxed) {
            let s = sink.clone();
            if let Err(e) = engine.client.watch_events(&label, &stop, |_| {
                s.emit(Outcome::PodmanChanged);
                true
            }) {
                tracing::warn!("the event stream ended: {e}");
            }
            // Podman restarted or the stream broke: wait, then reconnect.
            std::thread::sleep(RECONNECT);
        }
    });
}

/// Live stats of the running groves, every two seconds. Disk sizes are measured on their own
/// thread, so a slow measurement never delays them.
pub fn watch_stats(
    engine: Arc<Engine>,
    sink: impl Sink,
    running: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
) {
    let (engine2, sink2, stop2) = (engine.clone(), sink.clone(), stop.clone());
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
                        sink2.emit(Outcome::Disk {
                            container_id: i.id,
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
                    sink.emit(Outcome::Stats(samples));
                }
            }
            std::thread::sleep(RECONNECT);
        }
    });
}

/// Measure one grove's writable layer now and report it.
pub fn measure_disk(engine: Arc<Engine>, sink: impl Sink, name: String) {
    spawn(move || {
        if let Ok(i) = engine.client.inspect_container(&name) {
            sink.emit(Outcome::Disk {
                container_id: i.id,
                rw: i.size_rw.and_then(|n| u64::try_from(n).ok()),
            });
        }
    });
}

/// Read a running container's inspection: its cgroup and the limits Podman holds (#349).
pub fn inspect(
    engine: Arc<Engine>,
    sink: impl Sink,
    id: GroveId,
    name: String,
    container_id: String,
) {
    spawn(move || {
        let answer = engine.inspect(&name).ok().map(Box::new);
        sink.emit(Outcome::Inspected(id, container_id, answer));
    });
}

/// Create a grove, or rebuild one from its record over its home.
pub fn create(
    engine: Arc<Engine>,
    sink: impl Sink,
    def: Definition,
    cancel: Arc<AtomicBool>,
    rebuild: bool,
) {
    spawn(move || {
        let id = def.id.clone();
        let s = sink.clone();
        let i = id.clone();
        let mut progress = move |a: String, b: String| s.emit(Outcome::Progress(i.clone(), a, b));
        let result = if rebuild {
            engine.rebuild(&def, &cancel, &mut progress)
        } else {
            engine.create(&def, &cancel, &mut progress)
        };
        sink.emit(Outcome::CreateDone(id, result.map_err(|e| e.to_string())));
    });
}

/// Start a grove's container and report whether it ran.
pub fn start(engine: Arc<Engine>, sink: impl Sink, id: GroveId, name: String) {
    spawn(move || {
        let r = engine.start(&name).map_err(|e| e.to_string());
        sink.emit(Outcome::Started(id, r));
    });
}

/// Stop a grove's container; a failure is a toast, and the picture is refreshed either way.
pub fn stop(engine: Arc<Engine>, sink: impl Sink, name: String) {
    spawn(move || {
        if let Err(e) = engine.stop(&name) {
            sink.emit(Outcome::Toast(format!("Could not stop {name}: {e}")));
        }
        sink.emit(Outcome::PodmanChanged);
    });
}

/// Update a grove's packages, starting it first when it was stopped.
pub fn update(engine: Arc<Engine>, sink: impl Sink, id: GroveId, name: String, start_first: bool) {
    spawn(move || {
        let began = std::time::Instant::now();
        if start_first {
            if let Err(e) = engine.start(&name) {
                sink.emit(Outcome::UpdateDone(id, Err(e.to_string()), began.elapsed()));
                return;
            }
        }
        let s = sink.clone();
        let i = id.clone();
        let s2 = sink.clone();
        let i2 = id.clone();
        let result = engine.update(
            &name,
            &mut move |a, b| s.emit(Outcome::Progress(i.clone(), a, b)),
            &mut move |text| s2.emit(Outcome::UpdateLog(i2.clone(), text.to_owned())),
        );
        let still = engine.check_updates(&name).ok().flatten();
        sink.emit(Outcome::Updates(id.clone(), still));
        sink.emit(Outcome::UpdateDone(
            id,
            result.map_err(|e| e.to_string()),
            began.elapsed(),
        ));
    });
}

/// Stop a grove that an update started only for itself.
pub fn stop_after_update(engine: Arc<Engine>, name: String) {
    spawn(move || {
        if let Err(e) = engine.stop(&name) {
            tracing::warn!("could not stop {name} after its update: {e}");
        }
    });
}

/// Ask a running grove how many updates it has.
pub fn check_updates(engine: Arc<Engine>, sink: impl Sink, id: GroveId, name: String) {
    spawn(move || {
        if let Ok(n) = engine.check_updates(&name) {
            sink.emit(Outcome::Updates(id, n));
        }
    });
}

/// What to do with a deleted grove's home: move it to the Trash, which only the toolkit's
/// library can do. It says why not, on failure.
pub type Trash = Box<dyn FnOnce() -> Result<(), String> + Send>;

/// Remove a grove's container, its exports and, when asked, move its home to the Trash.
pub fn remove(
    engine: Arc<Engine>,
    sink: impl Sink,
    id: GroveId,
    name: String,
    trash: Option<Trash>,
) {
    spawn(move || {
        let result = engine.remove(&name).map_err(|e| e.to_string());
        if result.is_ok() {
            // Exports of a deleted grove would point at nothing.
            engine.unexport_all(&name);
        }
        let mut note = None;
        if result.is_ok() {
            if let Some(trash) = trash {
                if let Err(e) = trash() {
                    note = Some(format!(
                        "The grove was deleted, but its home could not be moved to the Trash: {e}"
                    ));
                }
            }
        }
        sink.emit(Outcome::Removed(id, result, note));
    });
}

/// Ask what VS Code still needs before it can attach to a grove, and whether the user agreed to
/// that before (#308). Reads files and asks Flatpak.
pub fn check_code(engine: Arc<Engine>, sink: impl Sink, id: GroveId, token: Option<String>) {
    spawn(move || {
        let setup = groves_engine::VscodeSetup::detect(&engine.paths);
        sink.emit(Outcome::CodeChecked(
            id,
            setup.missing(),
            setup.consented(),
            token,
        ));
    });
}

/// Set VS Code up for groves: the extension and the way to Podman. The user has agreed.
pub fn prepare_code(engine: Arc<Engine>, sink: impl Sink, id: GroveId, token: Option<String>) {
    spawn(move || {
        let setup = groves_engine::VscodeSetup::detect(&engine.paths);
        let result = setup.set_up().map_err(|e| e.to_string());
        sink.emit(Outcome::CodePrepared(id, result, token));
    });
}

/// Change a grove's limits, then report what was asked for.
pub fn change_limits(
    engine: Arc<Engine>,
    sink: impl Sink,
    def: Definition,
    cpu: Option<u32>,
    memory: Option<u64>,
) {
    spawn(move || {
        let result = engine
            .change_limits(&def, cpu, memory)
            .map_err(|e| e.to_string());
        sink.emit(Outcome::LimitsDone(def.id, result, cpu, memory));
    });
}

/// Read the memory a running grove holds against its limit. `None` when it cannot be read: the
/// reader then treats the use as unknown, never as zero.
pub fn memory_in_use(engine: Arc<Engine>, sink: impl Sink, id: GroveId, name: String) {
    spawn(move || sink.emit(Outcome::LimitsUse(id, engine.memory_in_use(&name).ok())));
}

/// Read the exports from the host's files.
pub fn load_exports(engine: Arc<Engine>, sink: impl Sink) {
    spawn(move || sink.emit(Outcome::Exports(engine.list_exports())));
}

/// Start the grove if it is stopped, then list the apps installed in it.
pub fn list_apps(engine: Arc<Engine>, sink: impl Sink, id: GroveId, name: String) {
    spawn(move || {
        let result = engine
            .start(&name)
            .and_then(|()| engine.list_apps(&name))
            .map_err(|e| e.to_string());
        sink.emit(Outcome::ExportChoices(id, result));
    });
}

/// Export the chosen apps and the command, if one was typed.
pub fn export(
    engine: Arc<Engine>,
    sink: impl Sink,
    id: GroveId,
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
        sink.emit(Outcome::ExportDone(id, result));
    });
}

/// Remove one export, then list what is left.
pub fn unexport(engine: Arc<Engine>, sink: impl Sink, item: groves_engine::Export) {
    spawn(move || {
        if let Err(e) = engine.unexport(&item) {
            sink.emit(Outcome::Toast(format!("Could not remove it: {e}")));
        }
        sink.emit(Outcome::Exports(engine.list_exports()));
    });
}

/// Save the list of groves.
pub fn save(engine: Arc<Engine>, defs: Vec<Definition>, sink: impl Sink) {
    spawn(move || {
        if let Err(e) = groves_engine::save_definitions(&engine.paths, &defs) {
            sink.emit(Outcome::Toast(format!(
                "Could not save the list of groves: {e}"
            )));
        }
    });
}

/// There is no engine yet when this runs (the socket is why), so the mode is detected.
pub fn enable_socket(sink: impl Sink) {
    spawn(
        move || match groves_engine::enable_podman_socket(groves_engine::FlatpakMode::detect()) {
            Ok(()) => sink.emit(Outcome::SocketEnabled),
            Err(e) => sink.emit(Outcome::Toast(e.to_string())),
        },
    );
}
