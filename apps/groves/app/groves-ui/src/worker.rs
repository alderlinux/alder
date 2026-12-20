//! Background work. The jobs themselves are `groves-service`'s and know no toolkit; this module
//! hands them a [`Sink`] that turns each outcome into a message of the window, and does the two
//! things only the toolkit can: moving a home to the Trash and launching an app.

use crate::app::Msg;
use groves_core::definition::Definition;
use groves_core::location::Roots;
use groves_engine::Engine;
use groves_kernel::GroveId;
use groves_service::jobs;
use groves_service::{Outcome, Sink};
use relm4::Sender;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

pub type Tx = Sender<Msg>;

pub use jobs::spawn;

/// The window's message queue as a place for outcomes.
#[derive(Clone)]
pub struct Bridge(Tx);

impl Bridge {
    pub fn new(tx: Tx) -> Self {
        Self(tx)
    }
}

impl Sink for Bridge {
    fn emit(&self, outcome: Outcome) {
        self.0.emit(Msg::from(outcome));
    }
}

impl From<Outcome> for Msg {
    fn from(outcome: Outcome) -> Self {
        match outcome {
            Outcome::Connected(r) => Msg::Connected(r),
            Outcome::SocketEnabled => Msg::Retry,
            Outcome::PodmanChanged => Msg::PodmanChanged,
            Outcome::Snapshot(r) => Msg::Snapshot(r),
            Outcome::Stats(s) => Msg::Stats(s),
            Outcome::Inspected(id, c, i) => Msg::Inspected(id, c, i),
            Outcome::Disk { container_id, rw } => Msg::Disk { container_id, rw },
            Outcome::Updates(id, n) => Msg::Updates(id, n),
            Outcome::Progress(id, a, b) => Msg::Progress(id, a, b),
            Outcome::CreateDone(id, r) => Msg::CreateDone(id, r),
            Outcome::Started(id, r) => Msg::Started(id, r),
            Outcome::UpdateLog(id, t) => Msg::UpdateLog(id, t),
            Outcome::UpdateDone(id, r, d) => Msg::UpdateDone(id, r, d),
            Outcome::Removed(id, r, note) => Msg::Removed(id, r, note),
            Outcome::Toast(t) => Msg::Toast(t),
            Outcome::Exports(e) => Msg::Exports(e),
            Outcome::ExportChoices(id, r) => Msg::ExportChoices(id, r),
            Outcome::ExportDone(id, r) => Msg::ExportDone(id, r),
            Outcome::LimitsDone(id, r, cpu, mem) => Msg::LimitsDone(id, r, cpu, mem),
            Outcome::LimitsUse(id, n) => Msg::LimitsUse(id, n),
            Outcome::CodeChecked(id, need, agreed, token) => {
                Msg::CodeChecked(id, need, agreed, token)
            }
            Outcome::CodePrepared(id, r, token) => Msg::CodePrepared(id, r, token),
        }
    }
}

pub fn connect(tx: Tx) {
    jobs::connect(Bridge(tx));
}

pub fn refresh(engine: Arc<Engine>, tx: Tx) {
    jobs::refresh(engine, Bridge(tx));
}

pub fn watch_events(engine: Arc<Engine>, tx: Tx, stop: Arc<AtomicBool>) {
    jobs::watch_events(engine, Bridge(tx), stop);
}

pub fn watch_stats(
    engine: Arc<Engine>,
    tx: Tx,
    running: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
) {
    jobs::watch_stats(engine, Bridge(tx), running, stop);
}

pub fn measure_disk(engine: Arc<Engine>, tx: Tx, name: String) {
    jobs::measure_disk(engine, Bridge(tx), name);
}

pub fn create(
    engine: Arc<Engine>,
    tx: Tx,
    def: Definition,
    cancel: Arc<AtomicBool>,
    rebuild: bool,
) {
    jobs::create(engine, Bridge(tx), def, cancel, rebuild);
}

pub fn start(engine: Arc<Engine>, tx: Tx, id: GroveId, name: String) {
    jobs::start(engine, Bridge(tx), id, name);
}

pub fn stop(engine: Arc<Engine>, tx: Tx, name: String) {
    jobs::stop(engine, Bridge(tx), name);
}

pub fn update(engine: Arc<Engine>, tx: Tx, id: GroveId, name: String, start_first: bool) {
    jobs::update(engine, Bridge(tx), id, name, start_first);
}

pub use jobs::stop_after_update;

pub fn check_updates(engine: Arc<Engine>, tx: Tx, id: GroveId, name: String) {
    jobs::check_updates(engine, Bridge(tx), id, name);
}

/// Remove a grove; with `trash_home`, move its home to the Trash (the toolkit's library does that).
pub fn remove(
    engine: Arc<Engine>,
    tx: Tx,
    id: GroveId,
    name: String,
    trash_home: Option<std::path::PathBuf>,
) {
    let trash = trash_home.map(|home| -> jobs::Trash {
        Box::new(move || {
            use relm4::gtk::gio::prelude::FileExt;
            relm4::gtk::gio::File::for_path(&home)
                .trash(relm4::gtk::gio::Cancellable::NONE)
                .map_err(|e| e.to_string())
        })
    });
    jobs::remove(engine, Bridge(tx), id, name, trash);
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

pub fn check_code(engine: Arc<Engine>, tx: Tx, id: GroveId, token: Option<String>) {
    jobs::check_code(engine, Bridge(tx), id, token);
}

pub fn prepare_code(engine: Arc<Engine>, tx: Tx, id: GroveId, token: Option<String>) {
    jobs::prepare_code(engine, Bridge(tx), id, token);
}

pub fn change_limits(
    engine: Arc<Engine>,
    tx: Tx,
    def: Definition,
    cpu: Option<u32>,
    memory: Option<u64>,
) {
    jobs::change_limits(engine, Bridge(tx), def, cpu, memory);
}

pub fn memory_in_use(engine: Arc<Engine>, tx: Tx, id: GroveId, name: String) {
    jobs::memory_in_use(engine, Bridge(tx), id, name);
}

pub fn load_exports(engine: Arc<Engine>, tx: Tx) {
    jobs::load_exports(engine, Bridge(tx));
}

pub fn list_apps(engine: Arc<Engine>, tx: Tx, id: GroveId, name: String) {
    jobs::list_apps(engine, Bridge(tx), id, name);
}

pub fn export(
    engine: Arc<Engine>,
    tx: Tx,
    id: GroveId,
    name: String,
    apps: Vec<groves_core::export::App>,
    command: Option<String>,
) {
    jobs::export(engine, Bridge(tx), id, name, apps, command);
}

pub fn unexport(engine: Arc<Engine>, tx: Tx, item: groves_engine::Export) {
    jobs::unexport(engine, Bridge(tx), item);
}

pub fn save(engine: Arc<Engine>, defs: Vec<Definition>, tx: Tx) {
    jobs::save(engine, defs, Bridge(tx));
}

pub fn enable_socket(tx: Tx) {
    jobs::enable_socket(Bridge(tx));
}

pub fn inspect(engine: Arc<Engine>, tx: Tx, id: GroveId, name: String, container_id: String) {
    jobs::inspect(engine, Bridge(tx), id, name, container_id);
}
