//! Background work. Every blocking call to the engine runs here, on its own
//! thread, and reports back as a message; nothing in the UI thread waits.

use crate::app::Msg;
use groves_core::definition::{Definition, LABEL_MANAGER, MANAGER_DISTROBOX};
use groves_engine::{Engine, EngineError};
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
                eprintln!("the event stream ended: {e}");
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
            eprintln!("could not stop {name} after its update: {e}");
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

/// Open the host's terminal inside the grove; with `builtin`, or when the host
/// has none (or Groves may not start one), the built-in terminal.
pub fn launch_terminal(engine: Arc<Engine>, tx: Tx, name: String, builtin: bool) {
    spawn(move || {
        if builtin {
            tx.emit(Msg::BuiltinTerminal(name));
            return;
        }
        match groves_engine::open_terminal(&name, engine.mode) {
            Ok(_) => {}
            Err(groves_engine::EngineError::NoTerminal) => tx.emit(Msg::BuiltinTerminal(name)),
            Err(e) => tx.emit(Msg::Toast(e.to_string())),
        }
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

pub fn launch_code(engine: Arc<Engine>, tx: Tx, name: String, folder: String) {
    spawn(move || {
        if let Err(e) = groves_engine::open_vscode(&name, &folder, engine.mode) {
            tx.emit(Msg::Toast(e.to_string()));
        }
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

pub fn enable_socket(tx: Tx) {
    spawn(move || {
        let in_flatpak = std::path::Path::new("/.flatpak-info").exists();
        let mut cmd = if in_flatpak {
            let mut c = std::process::Command::new("flatpak-spawn");
            c.args(["--host", "systemctl"]);
            c
        } else {
            std::process::Command::new("systemctl")
        };
        let out = cmd
            .args(["--user", "enable", "--now", "podman.socket"])
            .output();
        match out {
            Ok(o) if o.status.success() => tx.emit(Msg::Retry),
            Ok(o) => tx.emit(Msg::Toast(format!(
                "systemctl said: {}",
                String::from_utf8_lossy(&o.stderr).trim()
            ))),
            Err(e) => tx.emit(Msg::Toast(format!("Could not run systemctl: {e}"))),
        }
    });
}
