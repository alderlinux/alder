//! The application component: model, messages and the glue between the
//! lifecycle machine and the engine.

use crate::ui::{dialogs, style, widgets, worker};
use groves_backend::engine::{Engine, Snapshot};
use groves_backend::service::roster;
use groves_core::definition::{Definition, Options};
use groves_core::wire::{ContainerStats, ContainerSummary};
use groves_kernel::{
    Cause, Command, DeletePermit, Event, GroveId, GroveName, ImageRef, ResetPermit, State,
    Transition, step,
};
use groves_model::history::{Entry, Kind};
use groves_model::stats::{Memory, MemoryLimit};
use groves_model::view::{CardView, card};
use relm4::adw::prelude::*;
use relm4::prelude::*;
use relm4::{adw, gtk};
use std::collections::{HashMap, VecDeque};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const APP_ID: &str = "dev.alderlinux.Groves";

/// Where the main pane is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Page {
    All,
    Detail(GroveId),
    /// Library: every exported app and command.
    Apps,
    /// Library: the images on this computer.
    Images,
}

/// What the create dialog hands over.
#[derive(Clone, Debug)]
pub struct CreateRequest {
    pub name: GroveName,
    pub image: ImageRef,
    pub options: Options,
}

#[derive(Debug)]
pub enum Msg {
    // Startup and observation.
    Connected(Result<Arc<Engine>, groves_model::diagnosis::Diagnosis>),
    Retry,
    EnableSocket,
    PodmanChanged,
    Snapshot(Result<(Vec<Definition>, Snapshot), String>),
    Stats(Vec<ContainerStats>),
    /// A running container's inspection (its id, and the answer), for `Resources` (#349).
    Inspected(
        GroveId,
        String,
        Option<Box<groves_core::wire::ContainerInspect>>,
    ),
    Disk {
        container_id: String,
        rw: Option<u64>,
    },
    Updates(GroveId, Option<u32>),
    // Navigation.
    Show(Page),
    ShowNamed(String),
    /// The door: show this grove's page, if there is such a grove, and raise the window.
    ShowGrove(String),
    /// Development aid: `name:action` (update, stop, start, delete).
    ActNamed(String),
    Search(String),
    // Dialogs.
    NewGrove(Option<usize>),
    Create(CreateRequest),
    /// A rebuild from a record (Home backup): create this grove over its home.
    /// The window came on screen or left it.
    Shown(bool),
    /// The host attached to this process changed what a snapshot shows, or ended some work.
    HostChanged,
    /// A start the host was not ready for, asked again (the number of times so far).
    RetryStart(GroveId, u8),
    AskDelete(GroveId),
    ConfirmDelete(GroveId, bool),
    AskReset(GroveId),
    ConfirmReset(GroveId),
    AskExport(GroveId),
    /// Ctrl+E: export from the grove whose detail is open.
    AskExportHere,
    ExportChoices(GroveId, Result<Vec<groves_model::export::App>, String>),
    DoExport(GroveId, Vec<groves_model::export::App>, Option<String>),
    ExportDone(GroveId, Result<Vec<String>, String>),
    Unexport(groves_backend::engine::Export),
    Exports(Vec<groves_backend::engine::Export>),
    AskLimits(GroveId),
    /// What the grove holds against its limit now (`None`: unreadable), for the Limits sheet.
    LimitsUse(GroveId, Option<u64>),
    /// Screenshot aid: the stop-it question of the Limits sheet, for the first grove.
    ShowLimitsWarning,
    ChangeLimits(GroveId, Option<u32>, Option<u64>),
    LimitsDone(GroveId, Result<(), String>, Option<u32>, Option<u64>),
    // Actions.
    OpenTerminal(GroveId),
    OpenCode(GroveId),
    /// What VS Code still needs before it can attach (#308), the user's agreement on record, and the
    /// activation token taken at the click.
    CodeChecked(
        GroveId,
        groves_backend::engine::VscodeNeed,
        bool,
        Option<String>,
    ),
    /// The user agreed to set VS Code up.
    CodeSetupConfirmed(GroveId),
    /// VS Code is set up, or why not.
    CodePrepared(GroveId, Result<(), String>, Option<String>),
    OpenHome(GroveId),
    Start(GroveId),
    Stop(GroveId),
    Update(GroveId),
    UpdateAll,
    /// "Update all" from the taskbar icon's menu: waits for the list when it is not read yet.
    UpdateAllAsked,
    Cancel(GroveId),
    TryAgain(GroveId),
    Dismiss(GroveId),
    Recreate(GroveId),
    MakeDefault(GroveId),
    ShowLog(GroveId),
    // From workers.
    Progress(GroveId, String, String),
    CreateDone(GroveId, Result<(), String>),
    Started(GroveId, Result<(), String>),
    UpdateLog(GroveId, String),
    UpdateDone(GroveId, Result<u32, String>, Duration),
    Removed(GroveId, Result<(), String>, Option<String>),
    Toast(String),
}

pub use groves_backend::service::roster::Grove;

/// How the app is doing with Podman.
pub enum Connection {
    Connecting,
    Ready(Arc<Engine>),
    /// `GROVES_FIXTURE`: made-up groves and no engine, so a screenshot needs no Podman.
    Fixture,
    Failed(groves_model::diagnosis::Diagnosis),
}

pub struct App {
    pub connection: Connection,
    pub groves: Vec<Grove>,
    pub image_sizes: Vec<(String, u64)>,
    pub images: Vec<groves_core::wire::ImageSummary>,
    pub exports: Vec<groves_backend::engine::Export>,
    pub page: Page,
    pub search: String,
    pub update_queue: VecDeque<GroveId>,
    pub default_grove: Option<GroveId>,
    pub toast: Option<String>,
    pub toast_seq: u64,
    /// A grove the door named before the list was read: shown when it arrives, if it does.
    pending_show: Option<String>,
    pub refreshing: bool,
    pub refresh_again: bool,
    /// The window is on screen: only then are updates checked for.
    shown: bool,
    /// The service host attached to this process: the one writer of starts and the default.
    host: crate::ui::dbus::Guest,
    /// Starts the host was asked for that have not ended, and what to open when one is ready.
    starts: HashMap<GroveId, Option<(Open, Option<String>)>>,
    /// Held while a grove is being made, updated or deleted, so Groves does not exit mid-job.
    busy_hold: Option<gtk::gio::ApplicationHoldGuard>,
    /// The jobs of the running batch, and what was last sent to the taskbar's icon (#249).
    batch: crate::ui::entry::Batch,
    entry: crate::ui::entry::Sender,
    /// "Update all" asked by the icon's menu before the list was read: done when it arrives.
    pending_update_all: bool,
    running_names: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
}

pub struct Widgets {
    pub ui: widgets::Ui,
    pub rendered: widgets::Rendered,
}

impl App {
    pub fn engine(&self) -> Option<Arc<Engine>> {
        match &self.connection {
            Connection::Ready(e) => Some(e.clone()),
            _ => None,
        }
    }

    fn index(&self, id: &GroveId) -> Option<usize> {
        roster::index(&self.groves, id)
    }

    fn defs_to_save(&self) -> Vec<Definition> {
        roster::defs_to_save(&self.groves)
    }

    fn publish_running(&self) {
        if let Ok(mut guard) = self.running_names.lock() {
            *guard = roster::running_names(&self.groves);
        }
    }

    /// Feed the lifecycle machine; returns the command to carry out.
    fn apply(&mut self, id: &GroveId, event: Event) -> Option<Command> {
        let command = roster::apply(&mut self.groves, id, event);
        if command.is_some() {
            self.publish_running();
        }
        command
    }

    pub fn cards(&self) -> Vec<(GroveId, CardView)> {
        let engine = self.engine();
        self.groves
            .iter()
            .map(|g| {
                let input = g.card_input(
                    &self.image_sizes,
                    engine.as_ref().map(|e| &e.info),
                    self.default_grove.as_ref() == Some(&g.def.id),
                );
                (g.def.id.clone(), card(&input))
            })
            .collect()
    }

    /// Remember something that happened to a grove: in memory and in its log.
    fn record(&mut self, id: &GroveId, kind: Kind) {
        let engine = self.engine();
        roster::record(&mut self.groves, engine.as_deref(), id, kind);
    }

    fn merge(&mut self, snap: Snapshot, sender: &ComponentSender<Self>) {
        self.image_sizes = snap.image_sizes;
        self.images = snap.images;
        let engine = self.engine();
        let tx = worker::Bridge::new(sender.input_sender().clone());
        roster::merge(
            &mut self.groves,
            snap.reconciled,
            engine.as_ref(),
            self.shown,
            &tx,
        );
        self.publish_running();
    }

    fn run_command(&mut self, id: &GroveId, cmd: Command, sender: &ComponentSender<Self>) {
        let Some(engine) = self.engine() else { return };
        let Some(i) = self.index(id) else { return };
        let tx = sender.input_sender().clone();
        let (def, cancel) = match self.groves.get(i) {
            Some(g) => (g.def.clone(), g.cancel.clone()),
            None => return,
        };
        let name = def.name.to_string();
        match cmd {
            Command::None | Command::NotifyUpdated => {}
            Command::CreateContainer => {
                cancel.store(false, Ordering::Relaxed);
                worker::create(engine, tx, def, cancel, false);
            }
            Command::Rebuild => {
                cancel.store(false, Ordering::Relaxed);
                worker::create(engine, tx, def, cancel, true);
            }
            Command::AbortCreation => cancel.store(true, Ordering::Relaxed),
            Command::RemovePartial => {}
            Command::StartContainer => self.start_through_host(id, 0, sender),
            Command::StopContainer => {
                if let Err(e) = self.host.stop(id) {
                    tx.emit(Msg::Toast(format!("Could not stop {name}: {e}")));
                }
            }
            Command::RunUpdate { start_first } => {
                if let Some(g) = self.groves.get_mut(i) {
                    g.log.clear();
                }
                worker::update(engine, tx, id.clone(), name, start_first);
            }
            Command::RemoveContainer { trash_home } => {
                let home = (trash_home && def.options.own_home)
                    .then(|| groves_core::spec::grove_home(&def, &engine.host).into());
                worker::remove(engine, tx, id.clone(), name, home);
            }
        }
    }

    fn do_event(&mut self, id: &GroveId, event: Event, sender: &ComponentSender<Self>) {
        if let Some(cmd) = self.apply(id, event) {
            self.run_command(id, cmd, sender);
        }
    }

    /// Open the grove in `kind`'s app. `token` is the `xdg-activation` token taken on the main
    /// thread at the click, so the launched app may take focus.
    fn open(
        &mut self,
        id: &GroveId,
        kind: Open,
        token: Option<String>,
        sender: &ComponentSender<Self>,
    ) {
        let (Some(engine), Some(i)) = (self.engine(), self.index(id)) else {
            return;
        };
        let Some(g) = self.groves.get(i) else { return };
        let Some((subject, roots)) = open_subject(g, &engine) else {
            return;
        };
        let tx = sender.input_sender().clone();
        let job = kind.job();
        let held_token = token.clone();
        let go = move |_: Arc<Engine>, tx: relm4::Sender<Msg>| {
            worker::launch(tx, job, subject, roots, token)
        };
        if matches!(g.state, State::Stopped) {
            // Either Open action starts a stopped grove first, through the host; it opens when
            // the host's job has ended in a reading that finds the grove running.
            if let Some(Command::StartContainer) = self.apply(id, Event::Start) {
                self.run_command(id, Command::StartContainer, sender);
                if let Some(slot) = self.starts.get_mut(id) {
                    *slot = Some((kind, held_token));
                }
            }
        } else {
            go(engine, tx);
        }
    }
}

impl SimpleComponent for App {
    type Init = ();
    type Input = Msg;
    type Output = ();
    type Root = adw::ApplicationWindow;
    type Widgets = Widgets;

    fn init_root() -> Self::Root {
        adw::ApplicationWindow::builder()
            .title("Groves")
            .default_width(1320)
            .default_height(780)
            .build()
    }

    fn init(_: (), root: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        style::install();
        let ui = widgets::build(&root, &sender);
        let model = App {
            connection: Connection::Connecting,
            groves: Vec::new(),
            image_sizes: Vec::new(),
            images: Vec::new(),
            exports: Vec::new(),
            page: Page::All,
            search: String::new(),
            update_queue: VecDeque::new(),
            default_grove: None,
            toast: None,
            toast_seq: 0,
            pending_show: None,
            refreshing: false,
            refresh_again: false,
            shown: false,
            host: crate::ui::dbus::Guest::default(),
            starts: HashMap::new(),
            busy_hold: None,
            batch: crate::ui::entry::Batch::default(),
            entry: crate::ui::entry::Sender::default(),
            pending_update_all: false,
            running_names: Arc::new(Mutex::new(Vec::new())),
            stop: Arc::new(AtomicBool::new(false)),
        };
        let mut model = model;
        if fixture().is_none()
            && let Some(lock) = crate::ui::dbus::lock()
        {
            model.host.attach(sender.input_sender(), lock);
        }
        if let Some(which) = fixture() {
            model.connection = Connection::Fixture;
            // `GROVES_FIXTURE=empty` is a first run: no groves.
            if which != "empty" {
                model.groves = fixture_groves();
            }
            model.default_grove = model.groves.first().map(|g| g.def.id.clone());
            // Nothing else will say the model changed, so the window is drawn once from here.
            sender.input(Msg::Search(String::new()));
            if let Some(name) = dev_var("GROVES_SHOW") {
                sender.input(Msg::ShowNamed(name));
            }
        } else {
            worker::connect(sender.input_sender().clone());
        }
        autocreate_hook(&sender);
        screenshot_hook(&root, &sender);
        keep_serving(&root);
        let shown = sender.input_sender().clone();
        root.connect_map(move |_| shown.emit(Msg::Shown(true)));
        let hidden = sender.input_sender().clone();
        root.connect_unmap(move |_| hidden.emit(Msg::Shown(false)));
        door(&sender);
        let widgets = Widgets {
            ui,
            rendered: widgets::Rendered::default(),
        };
        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Msg, sender: ComponentSender<Self>) {
        let tx = sender.input_sender().clone();
        self.toast = None;
        self.update_inner(msg, sender.clone(), tx);
        self.publish_dbus();
        if self.toast.is_some() {
            self.toast_seq = self.toast_seq.wrapping_add(1);
        }
    }

    fn update_view(&self, widgets: &mut Self::Widgets, sender: ComponentSender<Self>) {
        widgets::render(self, widgets, &sender);
    }

    fn shutdown(&mut self, _widgets: &mut Self::Widgets, _output: relm4::Sender<()>) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl App {
    /// The taskbar's icon: a bar for the jobs under way, attention for a grove that needs the user.
    /// When the last job of a batch ends with no window open, a notification says so.
    fn publish_entry(&mut self) {
        let busy_now = |g: &&Grove| matches!(g.state, State::Creating | State::Updating(_));
        let running: Vec<f64> = self
            .groves
            .iter()
            .filter(busy_now)
            .map(|g| {
                g.progress
                    .as_ref()
                    .and_then(|(_, b)| crate::ui::entry::fraction(b))
                    .unwrap_or(0.0)
            })
            .collect();
        let queued = u32::try_from(self.update_queue.len()).unwrap_or(u32::MAX);
        let ids = self
            .groves
            .iter()
            .filter(busy_now)
            .map(|g| g.def.id.clone());
        let before = self.batch.finished();
        let finished = self.batch.step(ids.collect(), queued);
        let entry = crate::ui::entry::Entry {
            progress: crate::ui::entry::progress(&running, queued, finished),
            urgent: self
                .groves
                .iter()
                .any(|g| matches!(g.state, State::Error(..))),
        };
        let app = relm4::main_application();
        self.entry.send(app.dbus_connection().as_ref(), entry);
        let ended = running.is_empty() && queued == 0 && finished > before;
        let window_open = app
            .windows()
            .iter()
            .any(gtk::prelude::WidgetExt::is_visible);
        if ended && !window_open {
            let words = match (finished, self.toast.clone()) {
                (1, Some(t)) => t,
                (n, _) => format!("{n} groves are done"),
            };
            let note = gtk::gio::Notification::new("Groves");
            note.set_body(Some(&words));
            app.send_notification(Some("jobs-done"), &note);
        }
    }

    fn publish_dbus(&mut self) {
        let busy = self.host.working()
            || self.groves.iter().any(|g| {
                matches!(
                    g.state,
                    State::Creating | State::Updating(_) | State::Deleting
                )
            });
        if busy && self.busy_hold.is_none() {
            self.busy_hold = Some(relm4::main_application().hold());
        } else if !busy {
            self.busy_hold = None;
        }
        self.publish_entry();
    }

    /// Commit the default through the host, the one writer of the file. Without a host (another
    /// service holds the runtime lock) nothing is written.
    fn save_default(&mut self) {
        if let Err(e) = self.host.set_default(self.default_grove.clone()) {
            tracing::warn!("could not remember the default grove: {e}");
            self.toast = Some(format!("Could not remember the default grove: {e}"));
        }
    }

    /// Ask the host to start a grove. A start refused only because the host has not yet read
    /// Podman since the grove was last touched (a stop a moment ago) is asked again shortly; any
    /// other refusal is the card's error.
    fn start_through_host(&mut self, id: &GroveId, tries: u8, sender: &ComponentSender<Self>) {
        use crate::ui::dbus::Refusal;
        let tx = sender.input_sender().clone();
        match self.host.start(id) {
            Ok(()) => {
                self.starts.entry(id.clone()).or_insert(None);
            }
            Err(Refusal::NotReady) if tries < RETRY_STARTS => {
                self.starts.entry(id.clone()).or_insert(None);
                let id = id.clone();
                gtk::glib::timeout_add_local_once(Duration::from_millis(250), move || {
                    tx.emit(Msg::RetryStart(id, tries.saturating_add(1)));
                });
            }
            Err(Refusal::NotReady) => {
                self.starts.remove(id);
                tx.emit(Msg::Started(
                    id.clone(),
                    Err("Groves could not read Podman in time to start it".into()),
                ));
            }
            Err(Refusal::Other(e)) => {
                self.starts.remove(id);
                tx.emit(Msg::Started(id.clone(), Err(e)));
            }
        }
    }

    /// The host changed something: take its default, and end the starts it has finished.
    fn host_changed(&mut self, sender: &ComponentSender<Self>) {
        if let Some(default) = self.host.default_if_ready() {
            self.default_grove = default;
        }
        let waiting: Vec<GroveId> = self.starts.keys().cloned().collect();
        for id in waiting {
            // An adopted box has no reducer job: a reading that finds it running is its end.
            let adopted_running = self.groves.iter().any(|g| {
                g.def.id == id
                    && g.def.adopted
                    && g.container
                        .as_ref()
                        .is_some_and(ContainerSummary::is_running)
            });
            let outcome = self
                .host
                .outcome(&id)
                .or_else(|| adopted_running.then_some(groves_model::coordinator::Outcome::Ready));
            match outcome {
                None => {}
                Some(groves_model::coordinator::Outcome::Ready) => {
                    if let Some(Some((kind, token))) = self.starts.remove(&id) {
                        self.open(&id, kind, token, sender);
                    }
                }
                Some(other) => {
                    self.starts.remove(&id);
                    sender.input(Msg::Started(
                        id,
                        Err(format!("the start did not finish: {other:?}")),
                    ));
                }
            }
        }
        // What the host did to Podman, or to the definitions, the picture reads again.
        sender.input(Msg::PodmanChanged);
    }

    fn update_inner(&mut self, msg: Msg, sender: ComponentSender<Self>, tx: relm4::Sender<Msg>) {
        match msg {
            Msg::Connected(Ok(engine)) => {
                self.connection = Connection::Ready(engine.clone());
                self.default_grove = groves_backend::engine::load_default(&engine.paths)
                    .and_then(|id| GroveId::parse(&id).ok());
                worker::watch_events(engine.clone(), tx.clone(), self.stop.clone());
                worker::watch_stats(
                    engine.clone(),
                    tx.clone(),
                    self.running_names.clone(),
                    self.stop.clone(),
                );
                worker::refresh(engine, tx);
            }
            Msg::Connected(Err(e)) => self.connection = Connection::Failed(e),
            Msg::Retry => {
                self.connection = Connection::Connecting;
                worker::connect(tx);
            }
            Msg::EnableSocket => worker::enable_socket(tx),
            Msg::Shown(shown) => {
                self.shown = shown;
                self.host.set_shown(shown);
                if shown {
                    sender.input(Msg::PodmanChanged);
                }
            }
            Msg::PodmanChanged => {
                if let Some(engine) = self.engine() {
                    if self.refreshing {
                        self.refresh_again = true;
                    } else {
                        self.refreshing = true;
                        worker::refresh(engine, tx);
                    }
                }
            }
            Msg::Snapshot(Ok((_defs, snap))) => {
                self.merge(snap, &sender);
                if let Some(name) = self.pending_show.take() {
                    sender.input(Msg::ShowGrove(name));
                }
                if std::mem::take(&mut self.pending_update_all) {
                    sender.input(Msg::UpdateAll);
                }
                if let Some(engine) = self.engine() {
                    worker::load_exports(engine, tx.clone());
                }
                self.refreshing = false;
                if std::mem::take(&mut self.refresh_again) {
                    sender.input(Msg::PodmanChanged);
                }
            }
            Msg::Snapshot(Err(e)) => {
                self.refreshing = false;
                self.toast = Some(format!("Could not read Podman's state: {e}"));
            }
            Msg::Stats(samples) => {
                let engine = self.engine();
                for s in samples {
                    if let Some(g) = self.groves.iter_mut().find(|g| {
                        matches!(g.state, State::Running | State::Updating(_))
                            && g.has_container(&s.container_id)
                    }) {
                        g.sample(s, engine.as_ref().map(|e| &e.info));
                    }
                }
            }
            Msg::Inspected(id, container_id, inspect) => {
                roster::note_inspection(&mut self.groves, &id, container_id, inspect);
            }
            Msg::Disk { container_id, rw } => {
                roster::note_disk(&mut self.groves, &container_id, rw);
            }
            Msg::Updates(id, n) => {
                if let Some(i) = self.index(&id) {
                    let before = self.groves.get(i).and_then(|g| g.updates).map(|(n, _)| n);
                    if let Some(g) = self.groves.get_mut(i) {
                        g.updates = n.map(|n| (n, Instant::now()));
                    }
                    // A new finding is history; the same count found again is not.
                    let news = n.filter(|c| {
                        Some(*c) != before
                            && self.groves.get(i).is_some_and(|g| {
                                groves_model::history::finding_is_news(&g.history, *c)
                            })
                    });
                    if let Some(count) = news {
                        self.record(&id, Kind::UpdatesFound { count });
                    }
                }
            }
            Msg::Show(p) => self.page = p,
            Msg::ActNamed(spec) => {
                if let Some((name, act)) = spec.split_once(':')
                    && let Some(id) = self
                        .groves
                        .iter()
                        .find(|g| g.def.name.as_str() == name)
                        .map(|g| g.def.id.clone())
                {
                    match act {
                        "update" => sender.input(Msg::Update(id)),
                        "stop" => sender.input(Msg::Stop(id)),
                        "start" => sender.input(Msg::Start(id)),
                        "delete" => sender.input(Msg::AskDelete(id)),
                        "confirmdelete" => sender.input(Msg::ConfirmDelete(id, false)),
                        "terminal" => sender.input(Msg::OpenTerminal(id)),
                        "limits" => sender.input(Msg::AskLimits(id)),
                        "export" => sender.input(Msg::AskExport(id)),
                        "reset" => sender.input(Msg::AskReset(id)),
                        // Development aid: export XTerm and the git command.
                        "exportdemo" => {
                            if let Some(e) = self.engine() {
                                let (n, t) = (name.to_owned(), tx.clone());
                                std::thread::spawn(move || {
                                    let apps = e.list_apps(&n).unwrap_or_default();
                                    let pick: Vec<_> = apps
                                        .into_iter()
                                        .filter(|a| a.id == "debian-xterm")
                                        .collect();
                                    worker::export(e, t, id, n, pick, Some("git".into()));
                                });
                            }
                        }
                        _ => {}
                    }
                }
            }
            Msg::ShowNamed(n) if n == "@apps" => self.page = Page::Apps,
            Msg::ShowNamed(n) if n == "@images" => self.page = Page::Images,
            Msg::ShowGrove(n) => {
                let known = self.groves.iter().map(|g| g.def.name.as_str());
                if let Some(name) = crate::ui::open::grove_named(known, &n) {
                    if let Some(g) = self.groves.iter().find(|g| g.def.name.as_str() == name) {
                        self.page = Page::Detail(g.def.id.clone());
                    }
                } else if !matches!(self.connection, Connection::Ready(_)) || self.groves.is_empty()
                {
                    // The list is not read yet; the name may be a grove that is about to appear.
                    self.pending_show = Some(n);
                }
            }
            Msg::ShowNamed(n) => {
                if let Some(g) = self.groves.iter().find(|g| g.def.name.as_str() == n) {
                    self.page = Page::Detail(g.def.id.clone());
                }
            }
            Msg::Search(t) => self.search = t,
            Msg::NewGrove(preset) => dialogs::new_grove(
                &sender,
                preset,
                self.groves.iter().map(|g| g.def.name.to_string()).collect(),
            ),
            Msg::Create(req) => {
                if let Some(id) = new_id() {
                    let def = Definition {
                        id,
                        name: req.name,
                        image: req.image,
                        options: req.options,
                        adopted: false,
                    };
                    self.create_with(def, &sender);
                } else {
                    self.toast = Some("Could not make an identity for the grove".into());
                }
            }
            Msg::AskDelete(id) => {
                if let Some(g) = self.groves.iter().find(|g| g.def.id == id) {
                    dialogs::confirm_delete(&sender, &g.def);
                }
            }
            Msg::ConfirmDelete(id, trash) => {
                let permit = DeletePermit::confirmed_by_dialog(trash);
                if matches!(self.page, Page::Detail(_)) {
                    self.page = Page::All;
                }
                self.do_event(&id, Event::Delete(permit), &sender);
            }
            Msg::AskReset(id) => {
                if let Some(g) = self.groves.iter().find(|g| g.def.id == id) {
                    dialogs::confirm_reset(&sender, &g.def);
                }
            }
            Msg::ConfirmReset(id) => {
                if let Some(g) = self.groves.iter_mut().find(|g| g.def.id == id) {
                    g.resetting = true;
                }
                self.do_event(
                    &id,
                    Event::Reset(ResetPermit::confirmed_by_dialog()),
                    &sender,
                );
            }
            Msg::Exports(list) => self.exports = list,
            Msg::AskExportHere => {
                if let Page::Detail(id) = &self.page {
                    sender.input(Msg::AskExport(id.clone()));
                }
            }
            Msg::AskExport(id) => {
                if let (Some(e), Some(g)) =
                    (self.engine(), self.groves.iter().find(|g| g.def.id == id))
                {
                    self.toast = Some(format!("Looking at what {} has installed", g.def.name));
                    worker::list_apps(e, tx.clone(), id.clone(), g.def.name.to_string());
                }
            }
            Msg::ExportChoices(id, result) => match result {
                Ok(apps) => {
                    if let Some(g) = self.groves.iter().find(|g| g.def.id == id) {
                        let done: Vec<String> = self
                            .exports
                            .iter()
                            .filter_map(|x| match x {
                                groves_backend::engine::Export::App(a)
                                    if a.grove == g.def.name.as_str() =>
                                {
                                    Some(a.app_id.clone())
                                }
                                _ => None,
                            })
                            .collect();
                        dialogs::export(&sender, &g.def, apps, &done);
                    }
                }
                Err(e) => self.toast = Some(format!("Could not read the grove's apps: {e}")),
            },
            Msg::DoExport(id, apps, command) => {
                if let (Some(e), Some(g)) =
                    (self.engine(), self.groves.iter().find(|g| g.def.id == id))
                {
                    worker::export(
                        e,
                        tx.clone(),
                        id.clone(),
                        g.def.name.to_string(),
                        apps,
                        command,
                    );
                }
            }
            Msg::ExportDone(id, result) => {
                match result {
                    Ok(names) => {
                        for name in &names {
                            self.record(&id, Kind::Exported { name: name.clone() });
                        }
                        self.toast = Some(match names.as_slice() {
                            [one] => format!("Exported {one}"),
                            many => format!("Exported {} items", many.len()),
                        });
                    }
                    Err(e) => self.toast = Some(format!("Could not export: {e}")),
                }
                if let Some(engine) = self.engine() {
                    worker::load_exports(engine, tx.clone());
                }
            }
            Msg::Unexport(item) => {
                if let Some(engine) = self.engine() {
                    if let Some(id) = self
                        .groves
                        .iter()
                        .find(|g| g.def.name.as_str() == item.grove())
                        .map(|g| g.def.id.clone())
                    {
                        let name = match &item {
                            groves_backend::engine::Export::App(a) => a.name.clone(),
                            groves_backend::engine::Export::Command { command, .. } => {
                                command.clone()
                            }
                        };
                        self.record(&id, Kind::Unexported { name });
                    }
                    worker::unexport(engine, tx.clone(), item);
                }
            }
            Msg::AskLimits(id) => {
                let running = self
                    .groves
                    .iter()
                    .find(|g| g.def.id == id)
                    .is_some_and(|g| g.container.as_ref().is_some_and(|c| c.is_running()));
                if let (Some(e), Some(g)) =
                    (self.engine(), self.groves.iter().find(|g| g.def.id == id))
                {
                    if running {
                        // Judged against memory.current, read now, not the stats figure.
                        worker::memory_in_use(e, tx.clone(), id.clone(), g.def.name.to_string());
                    } else {
                        sender.input(Msg::LimitsUse(id, Some(0)));
                    }
                }
            }
            Msg::LimitsUse(id, used) => {
                if let (Some(e), Some(g)) =
                    (self.engine(), self.groves.iter().find(|g| g.def.id == id))
                {
                    let running = g.container.as_ref().is_some_and(|c| c.is_running());
                    dialogs::change_limits(
                        &sender,
                        &g.def,
                        e.info.cpus,
                        e.info.mem_total,
                        running,
                        used,
                    );
                }
            }
            Msg::ShowLimitsWarning => {
                let (id, name) = self.groves.first().map_or_else(
                    || {
                        (
                            GroveId::parse("a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1"),
                            "work".to_owned(),
                        )
                    },
                    |g| (Ok(g.def.id.clone()), g.def.name.to_string()),
                );
                if let Ok(id) = id {
                    let ask = dialogs::LimitsAsk {
                        id,
                        name,
                        cpu: None,
                        mem: Some(512 * 1000 * 1000),
                        running: true,
                        used: Some(1_200_000_000),
                    };
                    let warning = groves_model::limits::Warning::Below {
                        used: 1_200_000_000,
                        limit: 512 * 1000 * 1000,
                    };
                    dialogs::confirm_limits(sender.input_sender(), &ask, warning);
                }
            }
            Msg::ChangeLimits(id, cpu, memory) => {
                if let (Some(e), Some(g)) =
                    (self.engine(), self.groves.iter().find(|g| g.def.id == id))
                {
                    worker::change_limits(e, tx.clone(), g.def.clone(), cpu, memory);
                }
            }
            Msg::LimitsDone(id, result, cpu, memory) => match result {
                Ok(()) => {
                    if let Some(g) = self.groves.iter_mut().find(|g| g.def.id == id) {
                        g.def.options.cpu_limit = cpu;
                        g.def.options.memory_limit = memory;
                        g.clear_live_readings();
                    }
                    if let Some(engine) = self.engine() {
                        worker::save(engine, self.defs_to_save(), tx.clone());
                    }
                    self.record(&id, Kind::LimitsChanged);
                    self.toast = Some("The limits are changed".into());
                }
                Err(e) => self.toast = Some(format!("Could not change the limits: {e}")),
            },
            Msg::OpenTerminal(id) => {
                // The token is taken on the main thread, at the click: a worker cannot ask the display.
                let token = alder_ui::activation_token();
                self.open(&id, Open::Terminal, token, &sender);
            }
            Msg::OpenCode(id) => {
                let token = alder_ui::activation_token();
                if let Some(engine) = self.engine() {
                    worker::check_code(engine, sender.input_sender().clone(), id, token);
                }
            }
            Msg::CodeChecked(id, need, consented, token) => {
                if need.is_none() {
                    self.open(&id, Open::Code, token, &sender);
                } else if consented {
                    // Agreed before (the extension was removed since): repair it without asking.
                    self.toast = Some("Setting up VS Code for groves".into());
                    if let Some(engine) = self.engine() {
                        worker::prepare_code(engine, sender.input_sender().clone(), id, token);
                    }
                } else {
                    dialogs::confirm_code_setup(&sender, id);
                }
            }
            Msg::CodeSetupConfirmed(id) => {
                self.toast = Some("Setting up VS Code for groves".into());
                let token = alder_ui::activation_token();
                if let Some(engine) = self.engine() {
                    worker::prepare_code(engine, sender.input_sender().clone(), id, token);
                }
            }
            Msg::CodePrepared(id, result, token) => match result {
                Ok(()) => self.open(&id, Open::Code, token, &sender),
                Err(e) => self.toast = Some(e),
            },
            Msg::OpenHome(id) => {
                if let (Some(e), Some(g)) =
                    (self.engine(), self.groves.iter().find(|g| g.def.id == id))
                    && let Some((mut subject, roots)) = open_subject(g, &e)
                {
                    // The grove's home itself, not its Projects folder.
                    subject.folder = groves_core::spec::grove_home(&g.def, &e.host).into();
                    worker::launch(
                        sender.input_sender().clone(),
                        crate::ui::open::Job::Files,
                        subject,
                        roots,
                        alder_ui::activation_token(),
                    );
                }
            }
            Msg::HostChanged => self.host_changed(&sender),
            Msg::RetryStart(id, tries) => {
                if self.starts.contains_key(&id) {
                    self.start_through_host(&id, tries, &sender);
                }
            }
            Msg::Start(id) => self.do_event(&id, Event::Start, &sender),
            Msg::Stop(id) => self.do_event(&id, Event::Stop, &sender),
            Msg::Update(id) => self.do_event(&id, Event::Update, &sender),
            Msg::UpdateAllAsked => {
                if matches!(self.connection, Connection::Ready(_)) && !self.groves.is_empty() {
                    sender.input(Msg::UpdateAll);
                } else {
                    self.pending_update_all = true;
                }
            }
            Msg::UpdateAll => {
                self.update_queue = self
                    .groves
                    .iter()
                    .filter(|g| matches!(g.state, State::Running | State::Stopped))
                    .filter(|g| g.updates.is_none_or(|(n, _)| n > 0))
                    .map(|g| g.def.id.clone())
                    .collect();
                if self.update_queue.is_empty() {
                    self.toast = Some("Every grove is up to date".into());
                } else if let Some(first) = self.update_queue.pop_front() {
                    self.do_event(&first, Event::Update, &sender);
                }
            }
            Msg::Cancel(id) => self.do_event(&id, Event::CancelRequested, &sender),
            Msg::TryAgain(id) => self.do_event(&id, Event::TryAgain, &sender),
            Msg::Dismiss(id) => {
                let running = self
                    .groves
                    .iter()
                    .find(|g| g.def.id == id)
                    .and_then(|g| g.container.as_ref())
                    .is_some_and(ContainerSummary::is_running);
                self.do_event(
                    &id,
                    Event::Dismiss {
                        observed_running: running,
                    },
                    &sender,
                );
            }
            Msg::Recreate(id) => self.do_event(&id, Event::Recreate, &sender),
            Msg::MakeDefault(id) => {
                self.default_grove = if self.default_grove.as_ref() == Some(&id) {
                    None
                } else {
                    Some(id)
                };
                self.save_default();
            }
            Msg::ShowLog(id) => {
                if let Some(g) = self.groves.iter().find(|g| g.def.id == id) {
                    dialogs::show_log(&sender, &g.def.name.to_string(), &g.log);
                }
            }
            Msg::Progress(id, a, b) => {
                if let Some(i) = self.index(&id)
                    && let Some(g) = self.groves.get_mut(i)
                {
                    g.progress = Some((a, b));
                }
            }
            Msg::CreateDone(id, result) => {
                match result {
                    Ok(()) => {
                        let name = self
                            .groves
                            .iter()
                            .find(|g| g.def.id == id)
                            .map(|g| g.def.name.to_string())
                            .unwrap_or_default();
                        self.do_event(&id, Event::Created, &sender);
                        let (resetting, image) = self
                            .groves
                            .iter_mut()
                            .find(|g| g.def.id == id)
                            .map(|g| {
                                (
                                    std::mem::take(&mut g.resetting),
                                    g.def.image.short().to_owned(),
                                )
                            })
                            .unwrap_or_default();
                        self.record(
                            &id,
                            if resetting {
                                Kind::Reset
                            } else {
                                Kind::Created { image }
                            },
                        );
                        self.toast = Some(format!("{name} is ready"));
                        if let Some(engine) = self.engine() {
                            worker::measure_disk(engine, tx.clone(), name.clone());
                        }
                        if let Some(g) = self.groves.iter_mut().find(|g| g.def.id == id) {
                            g.progress = None;
                            g.updates = None;
                        }
                    }
                    Err(e) if e == "cancelled" => {
                        self.do_event(&id, Event::Cancelled, &sender);
                        if let Some(engine) = self.engine() {
                            worker::save(engine, self.defs_to_save(), tx);
                        }
                    }
                    Err(e) => {
                        self.do_event(&id, Event::Failed(Cause(e)), &sender);
                        if let Some(g) = self.groves.iter_mut().find(|g| g.def.id == id) {
                            g.progress = None;
                            g.resetting = false;
                        }
                    }
                }
                sender.input(Msg::PodmanChanged);
            }
            Msg::Started(id, result) => {
                if let Err(e) = result {
                    self.do_event(&id, Event::Failed(Cause(e)), &sender);
                }
            }
            Msg::UpdateLog(id, text) => {
                if let Some(g) = self.groves.iter_mut().find(|g| g.def.id == id) {
                    g.log.push_str(&text);
                }
            }
            Msg::UpdateDone(id, result, took) => {
                let name = self
                    .groves
                    .iter()
                    .find(|g| g.def.id == id)
                    .map(|g| g.def.name.to_string())
                    .unwrap_or_default();
                let was_stopped = self
                    .groves
                    .iter()
                    .find(|g| g.def.id == id)
                    .is_some_and(|g| g.state == State::Updating(groves_kernel::Origin::Stopped));
                match result {
                    Ok(n) => {
                        self.do_event(&id, Event::Finished, &sender);
                        if n > 0 {
                            self.record(&id, Kind::Updated { packages: n });
                        }
                        self.toast = Some(format!(
                            "{name} is up to date. {n} packages updated in {} s.",
                            took.as_secs()
                        ));
                        if was_stopped && let Some(e) = self.engine() {
                            worker::stop_after_update(e, name);
                        }
                    }
                    Err(e) => self.do_event(&id, Event::Failed(Cause(e)), &sender),
                }
                if let Some(g) = self.groves.iter_mut().find(|g| g.def.id == id) {
                    g.progress = None;
                }
                if let Some(next) = self.update_queue.pop_front() {
                    self.do_event(&next, Event::Update, &sender);
                }
                sender.input(Msg::PodmanChanged);
            }
            Msg::Removed(id, result, note) => {
                match result {
                    Ok(()) => {
                        if let Some(engine) = self.engine() {
                            groves_backend::engine::forget_history(&engine.paths, id.as_str());
                        }
                        self.do_event(&id, Event::Deleted, &sender);
                        if let Some(engine) = self.engine() {
                            worker::save(engine, self.defs_to_save(), tx);
                        }
                        self.toast =
                            Some(note.unwrap_or_else(|| {
                                "Grove deleted. Projects were not touched.".into()
                            }));
                    }
                    Err(e) => self.do_event(&id, Event::Failed(Cause(e)), &sender),
                }
                sender.input(Msg::PodmanChanged);
            }
            Msg::Toast(t) => {
                if !t.is_empty() {
                    self.toast = Some(t);
                }
            }
        }
    }
}

/// What an Open action opens.
#[derive(Clone, Copy)]
enum Open {
    Terminal,
    Code,
}

impl Open {
    fn job(self) -> crate::ui::open::Job {
        match self {
            Self::Terminal => crate::ui::open::Job::Terminal,
            Self::Code => crate::ui::open::Job::Code,
        }
    }
}

/// The grove as an `alder-apps` offer needs it, and the places paths are told apart by. A stopped
/// grove is given as running: Groves starts it first, and only then launches.
fn open_subject(
    g: &Grove,
    engine: &Engine,
) -> Option<(crate::ui::open::Subject, groves_core::location::Roots)> {
    use groves_core::port::GroveState;
    let name = groves_kernel::GroveName::parse(g.def.name.as_str()).ok()?;
    let home = std::path::PathBuf::from(groves_core::spec::grove_home(&g.def, &engine.host));
    let state = match g.state {
        State::Running | State::Stopped => GroveState::Running,
        State::Updating(_) => GroveState::Updating,
        State::Creating => GroveState::Creating,
        State::Error(..) => GroveState::Error,
        State::ImageMissing => GroveState::ImageMissing,
        State::Deleting => GroveState::Deleting,
    };
    let user = std::path::PathBuf::from(&engine.host.home);
    let roots = groves_core::location::Roots {
        groves: user.join("Groves"),
        home: user,
    };
    Some((
        crate::ui::open::Subject {
            name,
            folder: crate::ui::open::folder_of(&home),
            state,
        },
        roots,
    ))
}

impl App {
    fn create_with(&mut self, def: Definition, sender: &ComponentSender<Self>) {
        let Some(engine) = self.engine() else { return };
        let id = def.id.clone();
        let mut g = Grove::new(def.clone(), None);
        g.state = State::Creating;
        g.progress = Some((
            format!("Downloading {}", def.image.short()),
            "Starting".into(),
        ));
        if def.options.default_for_tabs {
            self.default_grove = Some(id.clone());
            self.save_default();
        }
        self.groves.push(g);
        self.page = Page::All;
        // Save the definition first: a grove exists from the moment it is asked for.
        worker::save(
            engine.clone(),
            self.defs_to_save(),
            sender.input_sender().clone(),
        );
        if let Some(i) = self.index(&id)
            && let Some(g) = self.groves.get_mut(i)
        {
            // Drive the machine from "absent" for the first transition.
            if let Ok(Transition { state: Some(s), .. }) = step(None, Event::Create) {
                g.state = s;
            }
            g.cancel.store(false, Ordering::Relaxed);
            worker::create(
                engine,
                sender.input_sender().clone(),
                def,
                g.cancel.clone(),
                false,
            );
        }
    }
}

/// 128 random bits as 32 lower-case hex digits, from the system's source.
pub fn new_id() -> Option<GroveId> {
    use std::io::Read;
    let mut bytes = [0u8; 16];
    std::fs::File::open("/dev/urandom")
        .ok()?
        .read_exact(&mut bytes)
        .ok()?;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    GroveId::parse(&hex).ok()
}

/// A development environment variable (`GROVES_FIXTURE`, `GROVES_SHOW`, `GROVES_DIALOG`,
/// `GROVES_DARK`, `GROVES_SCREENSHOT`, `GROVES_ACT`, `GROVES_AUTOCREATE`), read in a debug build
/// only: a release Groves never acts on them, whatever its environment holds.
pub fn dev_var(name: &str) -> Option<String> {
    if cfg!(debug_assertions) {
        std::env::var(name).ok()
    } else {
        None
    }
}

/// `GROVES_FIXTURE`, in a debug build only: a release Groves never draws made-up groves.
pub fn fixture() -> Option<String> {
    dev_var("GROVES_FIXTURE")
}

/// Development aid: `GROVES_FIXTURE=1` shows these groves with no Podman, for `cargo xtask shot`
/// (docs/design-parity.md). Nothing acts on them: there is no engine.
fn fixture_groves() -> Vec<Grove> {
    build_fixture().unwrap_or_default()
}

fn build_fixture() -> Option<Vec<Grove>> {
    let def = |n: u8, name: &str, image: &str, options: Options| {
        Some(Definition {
            id: GroveId::parse(&format!("{n:02x}").repeat(16)).ok()?,
            name: GroveName::parse(name).ok()?,
            image: ImageRef::parse(image).ok()?,
            options,
            adopted: false,
        })
    };
    let gib = 1u64 << 30;
    let mut work = Grove::new(
        def(
            0xa1,
            "work",
            "registry.fedoraproject.org/fedora-toolbox:42",
            Options::default(),
        )?,
        None,
    );
    work.state = State::Running;
    work.cpu_tenths = Some(124);
    work.memory = Some(Memory {
        used: gib * 3 / 2,
        limit: MemoryLimit::Unlimited,
    });
    work.disk_rw = Some(gib * 4);
    work.updates = Some((12, Instant::now()));
    for i in 0..40u64 {
        work.cpu_series.push(40 + (i * 37 % 90));
        work.mem_series.push(gib + i * (gib / 80));
    }
    work.history_loaded = true;
    work.history = vec![
        Entry {
            at: 1_765_000_000,
            kind: Kind::Updated { packages: 12 },
        },
        Entry {
            at: 1_764_000_000,
            kind: Kind::Created {
                image: "registry.fedoraproject.org/fedora-toolbox:42".into(),
            },
        },
    ];
    let mut play = Grove::new(
        def(
            0xb2,
            "playground",
            "docker.io/library/ubuntu:24.04",
            Options::default(),
        )?,
        None,
    );
    play.state = State::Stopped;
    let mut rust = Grove::new(
        def(
            0xc3,
            "rust-dev",
            "docker.io/library/archlinux:latest",
            Options {
                cpu_limit: Some(4),
                memory_limit: Some(gib * 8),
                ..Options::default()
            },
        )?,
        None,
    );
    rust.state = State::Running;
    rust.cpu_tenths = Some(31);
    rust.memory = Some(Memory {
        used: gib * 2,
        limit: MemoryLimit::Bytes(gib * 8),
    });
    rust.disk_rw = Some(gib * 9 / 2);
    rust.updates = Some((0, Instant::now()));
    rust.history_loaded = true;
    Some(vec![work, play, rust])
}

/// How many times a start that the host was not ready for is asked again, a quarter of a second
/// apart.
const RETRY_STARTS: u8 = 40;

/// How long Groves stays up with no window and nothing to do, in milliseconds.
const IDLE_MS: u32 = 30_000;

/// Groves answers on the bus whether or not a window is open (#345). The window is the
/// application's only window and it comes and goes: started by the bus (`--gapplication-service`)
/// it is never shown, closing it hides it, and opening Groves again shows the same window of the
/// same process. With no window and no job running, Groves exits after [`IDLE_MS`].
///
/// The application stays up for a window it owns, so a window that has been opened must never be
/// taken from it (#1379).
fn keep_serving(window: &adw::ApplicationWindow) {
    let app = relm4::main_application();
    app.set_inactivity_timeout(IDLE_MS);
    window.set_hide_on_close(true);
    let w = window.clone();
    window.connect_close_request(move |_| {
        relm4::main_application().remove_window(&w);
        gtk::glib::Propagation::Proceed
    });
    let w = window.clone();
    app.connect_activate(move |app| {
        app.add_window(&w);
        w.present();
    });
    if app.flags().contains(gtk::gio::ApplicationFlags::IS_SERVICE) {
        // The application adds the window after this runs; take it off again once it has. A bus
        // that started Groves in order to open it has its `Activate` handled before this idle, so
        // only a window nobody has opened is taken off.
        let w = window.clone();
        gtk::glib::idle_add_local_once(move || {
            if !w.is_visible() {
                relm4::main_application().remove_window(&w);
            }
        });
    }
}

/// Start the application.
pub fn run() -> ExitCode {
    crate::ui::fonts::install();
    let app = RelmApp::new(APP_ID);
    handle_command_line();
    // Only the primary starts up: a second `groves` hands its arguments over and never gets here.
    // The primary is the one writer, so it holds the runtime lock before it shows or writes
    // anything; if another service holds it (a service with no display, on another bus), this
    // one does not run.
    if fixture().is_none() {
        use gtk::gio::prelude::*;
        relm4::main_application().connect_startup(|_| {
            if let Err((words, status)) = crate::ui::dbus::take_lock() {
                tracing::error!("{words}");
                std::process::exit(i32::from(status));
            }
        });
    }
    app.run::<App>(());
    ExitCode::SUCCESS
}

/// Development aid: with `GROVES_SCREENSHOT=<file.png>` the window is drawn
/// to that file after `GROVES_SCREENSHOT_DELAY` ms (default 7000) and the app
/// quits. `GROVES_SHOW=<grove>` opens that grove's detail first and
/// `GROVES_DIALOG=new` opens the New grove dialog first, `GROVES_DIALOG=limits-warning` the
/// question of the Limits sheet about a limit below the grove's use.
fn screenshot_hook(window: &adw::ApplicationWindow, sender: &ComponentSender<App>) {
    if dev_var("GROVES_DARK").is_some() {
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
    }
    if dev_var("GROVES_DIALOG").as_deref() == Some("limits-warning") {
        let s = sender.input_sender().clone();
        gtk::glib::timeout_add_local_once(Duration::from_millis(150), move || {
            s.emit(Msg::ShowLimitsWarning)
        });
    }
    let Some(path) = dev_var("GROVES_SCREENSHOT") else {
        return;
    };
    let delays: Vec<u64> = dev_var("GROVES_SCREENSHOT_DELAY")
        .unwrap_or_else(|| "7000".into())
        .split(',')
        .filter_map(|d| d.trim().parse().ok())
        .collect();
    let first = delays.first().copied().unwrap_or(7000);
    if let Some(name) = dev_var("GROVES_SHOW") {
        let s = sender.input_sender().clone();
        gtk::glib::timeout_add_local_once(
            Duration::from_millis(first.saturating_sub(2500)),
            move || s.emit(Msg::ShowNamed(name)),
        );
    }
    if dev_var("GROVES_DIALOG").as_deref() == Some("new") {
        let s = sender.input_sender().clone();
        gtk::glib::timeout_add_local_once(
            Duration::from_millis(first.saturating_sub(2000)),
            move || s.emit(Msg::NewGrove(None)),
        );
    }
    if let Some(spec) = dev_var("GROVES_ACT") {
        for (n, item) in spec.split(',').enumerate() {
            let s = sender.input_sender().clone();
            let item = item.to_owned();
            let at = first
                .saturating_sub(4000)
                .saturating_add(u64::try_from(n).unwrap_or(0).saturating_mul(200));
            gtk::glib::timeout_add_local_once(Duration::from_millis(at), move || {
                s.emit(Msg::ActNamed(item))
            });
        }
    }
    let count = delays.len();
    for (n, delay) in delays.into_iter().enumerate() {
        let window = window.clone();
        let path = if count > 1 {
            path.replace(".png", &format!("-{n}.png"))
        } else {
            path.clone()
        };
        let last = n.saturating_add(1) == count;
        gtk::glib::timeout_add_local_once(Duration::from_millis(delay), move || {
            let target: gtk::Window = window.clone().upcast();
            let (w, h) = (target.width(), target.height());
            let paintable = gtk::WidgetPaintable::new(Some(&target));
            let snapshot = gtk::Snapshot::new();
            paintable.snapshot(&snapshot, f64::from(w), f64::from(h));
            if let (Some(node), Some(native)) = (snapshot.to_node(), target.native())
                && let Some(renderer) = native.renderer()
            {
                let texture = renderer.render_texture(node, None);
                if texture.save_to_png(&path).is_err() {
                    tracing::warn!("could not write {path}");
                }
            }
            if last {
                relm4::main_application().quit();
            }
        });
    }
}

/// Development aid: `GROVES_AUTOCREATE="name=image;name=image"` sends the same
/// message the New grove dialog sends, two seconds after start.
fn autocreate_hook(sender: &ComponentSender<App>) {
    let Some(spec) = dev_var("GROVES_AUTOCREATE") else {
        return;
    };
    for (n, item) in spec.split(';').enumerate() {
        let Some((name, image)) = item.split_once('=') else {
            continue;
        };
        let (Ok(name), Ok(image)) = (GroveName::parse(name), ImageRef::parse(image)) else {
            continue;
        };
        let s = sender.input_sender().clone();
        let delay = 2000u64.saturating_add(u64::try_from(n).unwrap_or(0).saturating_mul(300));
        gtk::glib::timeout_add_local_once(Duration::from_millis(delay), move || {
            s.emit(Msg::Create(CreateRequest {
                name,
                image,
                options: Options::default(),
            }));
        });
    }
}

/// Groves' door (#476): `groves --grove NAME`, and the application's `show-grove` action, raise the
/// window on that grove's page. A name that is not a grove raises the window where it was.
const SHOW_GROVE: &str = "show-grove";
const UPDATE_ALL: &str = "update-all";
const NEW_GROVE: &str = "new-grove";

fn door(sender: &ComponentSender<App>) {
    use gtk::gio::prelude::*;
    let app = relm4::main_application();
    let action = gtk::gio::SimpleAction::new(SHOW_GROVE, Some(gtk::glib::VariantTy::STRING));
    let s = sender.input_sender().clone();
    action.connect_activate(move |_, name| {
        if let Some(name) = name.and_then(|v| v.get::<String>()) {
            s.emit(Msg::ShowGrove(name));
        }
    });
    app.add_action(&action);
    // The icon's menu (#249): the desktop file runs `gapplication action ... update-all`. Neither
    // shows the window except New grove, which needs the user.
    let update_all = gtk::gio::SimpleAction::new(UPDATE_ALL, None);
    let s = sender.input_sender().clone();
    update_all.connect_activate(move |_, _| s.emit(Msg::UpdateAllAsked));
    app.add_action(&update_all);
    let new_grove = gtk::gio::SimpleAction::new(NEW_GROVE, None);
    let s = sender.input_sender().clone();
    new_grove.connect_activate(move |_, _| {
        relm4::main_application().activate();
        s.emit(Msg::NewGrove(None));
    });
    app.add_action(&new_grove);
}

/// Read the command line as a door. The first process to run is the application and the others
/// hand their arguments to it; each shows the window and then names the grove.
fn handle_command_line() {
    use gtk::gio::prelude::*;
    let app = relm4::main_application();
    app.set_flags(app.flags() | gtk::gio::ApplicationFlags::HANDLES_COMMAND_LINE);
    app.connect_command_line(|app, line| {
        let args: Vec<std::ffi::OsString> = line.arguments().into_iter().skip(1).collect();
        app.activate();
        if let Some(name) = crate::ui::open::door_grove(&args) {
            app.activate_action(SHOW_GROVE, Some(&name.as_str().to_variant()));
        }
        gtk::glib::ExitCode::SUCCESS
    });
}

#[cfg(test)]
mod serving_tests {
    use super::*;

    fn run_idles() {
        let context = gtk::glib::MainContext::default();
        while context.iteration(false) {}
    }

    /// #1379: a window opened by bus activation was taken from the application, which then left
    /// after [`IDLE_MS`] with the window on screen. An application keeps running for the windows
    /// it owns, so ownership is what is asserted, with no half-minute wait. One test, because GTK
    /// lives on one thread.
    #[test]
    #[ignore = "requires a disposable display"]
    fn a_service_owns_exactly_the_window_it_has_opened() {
        adw::init().unwrap();
        let app = relm4::main_application();
        app.set_flags(
            gtk::gio::ApplicationFlags::IS_SERVICE | gtk::gio::ApplicationFlags::NON_UNIQUE,
        );
        app.register(gtk::gio::Cancellable::NONE).unwrap();
        for opened in [true, false] {
            let window = adw::ApplicationWindow::builder().build();
            keep_serving(&window);
            // The order of a start by the bus: RelmApp adds the window, the queued `Activate`
            // arrives, and only then is the main loop idle.
            app.add_window(&window);
            if opened {
                app.activate();
            }
            run_idles();
            assert_eq!(window.application().is_some(), opened);
            assert_eq!(window.is_visible(), opened);
            window.destroy();
        }
    }
}

#[cfg(test)]
mod reading_tests {
    use super::*;
    use groves_backend::podman::HostInfo;
    use groves_model::view::{Middle, Stat};

    fn stats(g: &Grove, images: &[(String, u64)], host: Option<&HostInfo>) -> [Stat; 4] {
        let Middle::Stats(stats) = card(&g.card_input(images, host, false)).middle else {
            panic!("expected the stats strip");
        };
        *stats
    }

    #[test]
    fn fixture_has_no_image_sizes_or_host_capacity() {
        let groves = build_fixture().unwrap();
        let [disk, cpu, memory, _] = stats(&groves[0], &[], None);
        assert_eq!(disk.value, "4.3 GB");
        assert!(disk.sub.is_empty());
        assert_eq!(cpu.value, "12.4%");
        assert!(cpu.sub.is_empty());
        assert_eq!(memory.sub, "no limit");
        let [disk, cpu, memory, _] = stats(&groves[1], &[], None);
        assert_eq!(disk.sub, "not measured");
        assert_eq!(cpu.value, "—");
        assert_eq!(memory.value, "—");
        let [_, cpu, memory, _] = stats(&groves[2], &[], None);
        assert_eq!(cpu.sub, "of 4 cores");
        assert_eq!(memory.sub, "of 8.6 GB");
    }

    #[test]
    fn disk_follows_current_image_and_container_not_the_name() {
        let mut work = fixture_groves().remove(0);
        let images = [("old".into(), 1000), ("new".into(), 0), (String::new(), 99)];
        assert_eq!(work.disk(&images).image, None);
        let container = |id: &str, image: &str| {
            Some(ContainerSummary {
                id: id.into(),
                image_id: image.into(),
                state: "running".into(),
                ..Default::default()
            })
        };
        work.observe_container(container("a", "old"));
        assert_eq!(stats(&work, &images, None)[0].sub, "1 KB image");
        work.disk_rw = Some(0);
        assert_eq!(work.disk(&images).detail(), "1 KB image · 0 B writable");
        work.observe_container(container("b", "new"));
        assert!(!work.has_container("a"));
        assert_eq!(work.disk(&images).grove, None);
        assert_eq!(work.disk(&images).detail(), "0 B image");
        assert_eq!(stats(&work, &images, None)[0].sub, "0 B image");
        assert_eq!(work.disk(&images[..1]).image, None);
        work.observe_container(container("c", ""));
        assert_eq!(work.disk(&images).image, None);
    }

    #[test]
    fn older_sample_changes_neither_readings_nor_the_next_cpu_interval() {
        let mut work = fixture_groves().remove(0);
        work.observe_container(Some(ContainerSummary {
            id: "a".into(),
            state: "running".into(),
            ..Default::default()
        }));
        let host = HostInfo {
            cpus: 1,
            ..Default::default()
        };
        let sample = |system_nano, cpu_nano, mem_usage| ContainerStats {
            container_id: "a".into(),
            system_nano,
            cpu_nano,
            mem_usage,
            ..Default::default()
        };
        work.sample(sample(10, 1, 100), Some(&host));
        work.sample(sample(20, 6, 200), Some(&host));
        work.sample(sample(15, 2, 150), Some(&host));
        assert_eq!(work.cpu_tenths, Some(500));
        assert_eq!(work.memory.unwrap().used, 200);
        assert_eq!(work.prev_stats, Some(sample(20, 6, 200)));

        work.sample(sample(30, 8, 300), Some(&host));
        assert_eq!(work.cpu_tenths, Some(200));
        assert_eq!(work.cpu_series.values(), [500, 200]);
        assert_eq!(work.mem_series.values(), [100, 200, 300]);
    }

    #[test]
    fn live_memory_keeps_usage_but_only_captions_verified_limits() {
        for (total, mem_limit, caption) in [
            (None, 1_000, ""),
            (Some(0), 1_000, ""),
            (None, 0, "no limit"),
            (Some(2_000), 1_000, "of 1 KB"),
            (Some(1_000), 1_000, "no limit"),
            (Some(500), 1_000, "no limit"),
        ] {
            let mut work = fixture_groves().remove(0);
            let host = total.map(|mem_total| HostInfo {
                mem_total,
                ..Default::default()
            });
            let sample = ContainerStats {
                mem_usage: 250,
                mem_limit,
                ..Default::default()
            };
            work.sample(sample, host.as_ref());
            let [_, _, memory, _] = stats(&work, &[], host.as_ref());
            assert_eq!(memory.value, "250 B");
            assert_eq!(memory.sub, caption);
        }
    }

    #[test]
    fn live_cpu_uses_the_same_capacity_for_calculation_and_caption() {
        for (host, limit, value, sub) in [
            (None, None, "—", "measuring"),
            (Some(0), None, "—", "measuring"),
            (Some(1), None, "100%", "of 1 core"),
            (Some(8), None, "12.5%", "of 8 cores"),
            (Some(8), Some(1), "100%", "of 1 core"),
            (None, Some(4), "25%", "of 4 cores"),
        ] {
            let mut work = fixture_groves().remove(0);
            work.def.options.cpu_limit = limit;
            work.observe_container(Some(ContainerSummary {
                id: "a".into(),
                state: "running".into(),
                ..Default::default()
            }));
            let host = host.map(|cpus| HostInfo {
                cpus,
                ..Default::default()
            });
            let sample = |n| ContainerStats {
                container_id: "a".into(),
                cpu_nano: n,
                system_nano: n,
                ..Default::default()
            };
            work.sample(sample(10), host.as_ref());
            assert_eq!(stats(&work, &[], host.as_ref())[1].value, "—");
            work.sample(sample(20), host.as_ref());
            let [_, cpu, _, _] = stats(&work, &[], host.as_ref());
            assert_eq!(cpu.value, value);
            assert_eq!(cpu.sub, sub);
            work.sample(sample(15), host.as_ref());
            assert_eq!(stats(&work, &[], host.as_ref())[1], cpu);
            work.observe_container(Some(ContainerSummary {
                id: "a".into(),
                state: "running".into(),
                started_at: 42,
                ..Default::default()
            }));
            assert!(work.prev_stats.is_none() && work.memory.is_none());
            assert!(work.cpu_series.is_empty() && work.mem_series.is_empty());
        }
    }
}

#[cfg(test)]
mod dev_env_tests {
    /// Every development variable goes through `dev_var`, which is debug-only: nothing in the
    /// crate reads a `GROVES_` variable directly, so a release build cannot act on one.
    #[test]
    fn no_groves_variable_is_read_outside_dev_var() {
        for (file, text) in [
            ("app.rs", include_str!("app.rs")),
            ("style.rs", include_str!("style.rs")),
            ("widgets.rs", include_str!("widgets.rs")),
            ("dialogs.rs", include_str!("dialogs.rs")),
            ("worker.rs", include_str!("worker.rs")),
        ] {
            for (n, line) in text.lines().enumerate() {
                let reads =
                    line.contains("env::var(\"GROVES_") || line.contains("env::var_os(\"GROVES_");
                let is_dev_var = line.contains("std::env::var(name)");
                assert!(
                    !reads || is_dev_var,
                    "{file}:{} reads a GROVES_ variable directly",
                    n + 1
                );
            }
        }
    }
}
