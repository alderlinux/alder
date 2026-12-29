//! The job host and the job popover (#402).
//!
//! [`Host`] is app-wide: it owns the model's [`Jobs`], runs each job on its own thread through
//! `alder_files_model::jobs::drive`, and holds the application while one runs, so a job outlives
//! the last window. [`Ui`] is one window's ring and popover; it is built from the model's
//! [`JobsView`] and sends [`Act`]s, and decides nothing. It is the only piece other apps' jobs
//! (#785, #789) need: give it a view and an `Act` handler.
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

use alder_domain::{Timestamp, UtcOffset};
use alder_fileops::{
    Device, DeviceEvent, DeviceId, Devices, Feed, FsError, JobId, Trash, Tree,
    job::{JobOp, Question, Request},
};
use alder_fileops_gio::GioFs;
use alder_files_model::devices;
use alder_files_model::jobs::{self as model, Jobs, JobsView, Message};
use alder_ui::widgets;
use alder_view::{ActionId, Toast};
use libadwaita::{self as adw, gio, glib, gtk, prelude::*};

use crate::browser::Browser;

/// The wall clock, in the model's terms.
pub fn wall() -> Timestamp {
    Timestamp::from_millis(u64::try_from(glib::real_time() / 1000).unwrap_or(0))
}

fn local_offset() -> UtcOffset {
    glib::DateTime::now_local()
        .ok()
        .and_then(|d| i32::try_from(d.utc_offset().as_minutes()).ok())
        .and_then(UtcOffset::from_minutes)
        .unwrap_or(UtcOffset::UTC)
}

/// What the app's jobs share: the model, the application hold and the windows to tell.
pub struct Host {
    jobs: RefCell<Jobs>,
    app: adw::Application,
    hold: RefCell<Option<gio::ApplicationHoldGuard>>,
    windows: RefCell<Vec<Weak<Browser>>>,
    /// The Devices port, once followed. Borrowed only while mounting or ejecting, which run a
    /// nested main loop: nothing else may touch it, so events come from `events` and `list`.
    port: RefCell<Option<Box<dyn Devices>>>,
    events: RefCell<Option<Feed<DeviceEvent>>>,
    list: RefCell<Vec<Device>>,
    /// A recorded sample: the clock stands still and nothing can be started.
    sample: Cell<Option<Timestamp>>,
    workers: alder_ui::tasks::WorkerBag,
    /// The sample's own job, kept waiting for an answer nobody gives.
    #[cfg(feature = "fixture")]
    _parked: RefCell<Option<(model::Job, model::Link)>>,
}

impl Host {
    pub fn new(app: &adw::Application) -> Rc<Self> {
        Rc::new(Self {
            jobs: RefCell::default(),
            app: app.clone(),
            hold: RefCell::default(),
            windows: RefCell::default(),
            port: RefCell::default(),
            events: RefCell::default(),
            list: RefCell::default(),
            sample: Cell::default(),
            workers: alder_ui::tasks::WorkerBag::new(),
            #[cfg(feature = "fixture")]
            _parked: RefCell::default(),
        })
    }

    /// The `copy-conflict` sample: a model recorded from the job machine, drawn at its own time.
    #[cfg(feature = "fixture")]
    pub fn sample(
        app: &adw::Application,
        jobs: Jobs,
        now: Timestamp,
        parked: (model::Job, model::Link),
    ) -> Rc<Self> {
        let host = Self::new(app);
        host.jobs.replace(jobs);
        host.sample.set(Some(now));
        host._parked.replace(Some(parked));
        host
    }

    pub fn now(&self) -> Timestamp {
        self.sample.get().unwrap_or_else(wall)
    }

    pub fn is_sample(&self) -> bool {
        self.sample.get().is_some()
    }

    pub fn register(&self, window: Weak<Browser>) {
        self.windows.borrow_mut().push(window);
    }

    pub fn view(&self) -> Result<JobsView, String> {
        self.jobs
            .borrow()
            .view(self.now(), local_offset())
            .map_err(|e| e.to_string())
    }

    pub fn jobs(&self) -> std::cell::RefMut<'_, Jobs> {
        self.jobs.borrow_mut()
    }

    /// Lists what is plugged in and follows it: from here on the port's events say what changes.
    pub fn follow_devices(&self, mut port: Box<dyn Devices>) {
        match port.subscribe() {
            Ok(feed) => {
                self.events.replace(Some(feed));
            }
            Err(error) => tracing::warn!(%error, "cannot follow devices"),
        }
        match port.devices() {
            Ok(list) => {
                self.list.replace(list);
            }
            Err(error) => tracing::warn!(%error, "cannot list devices"),
        }
        self.port.replace(Some(port));
    }

    pub fn devices(&self) -> Vec<Device> {
        self.list.borrow().clone()
    }

    /// Mounts a drive. `DeviceBusy` while another mount or eject is still running.
    pub fn mount(&self, id: DeviceId) -> Result<(), FsError> {
        self.with_port(id, |port| port.mount(id))
    }

    /// Ejects a drive; only `Ok` means it can be pulled out.
    pub fn eject(&self, id: DeviceId) -> Result<(), FsError> {
        self.with_port(id, |port| port.eject(id))
    }

    fn with_port(
        &self,
        id: DeviceId,
        act: impl FnOnce(&mut dyn Devices) -> Result<(), FsError>,
    ) -> Result<(), FsError> {
        let Ok(mut port) = self.port.try_borrow_mut() else {
            return Err(FsError::DeviceBusy(id));
        };
        match port.as_mut() {
            Some(port) => act(port.as_mut()),
            None => Err(FsError::NoSuchDevice(id)),
        }
    }

    /// Hands what the port announced to every window.
    pub fn deliver_devices(&self) {
        let events = self
            .events
            .borrow()
            .as_ref()
            .map(Feed::drain)
            .unwrap_or_default();
        if events.is_empty() {
            return;
        }
        for event in &events {
            devices::apply(&mut self.list.borrow_mut(), event.clone());
        }
        for window in self.live_windows() {
            window.device_events(&events);
        }
    }

    fn live_windows(&self) -> Vec<Rc<Browser>> {
        self.windows
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .collect()
    }

    /// Makes the job and runs it on its own thread, which also reads the sources: a copy of a
    /// huge tree never holds this one. The window shows it at once as "Preparing".
    pub fn start(&self, request: &Request) -> Result<(), String> {
        if self.sample.get().is_some() {
            return Err("Sample files cannot be changed.".into());
        }
        if matches!(request.op, JobOp::Copy | JobOp::Move)
            && let Some(reason) = devices::refusal(&self.list.borrow(), &request.destination)
        {
            return Err(reason);
        }
        let (job, link) = self.jobs.borrow_mut().begin_deferred(request, wall());
        if let Err(error) = self.workers.spawn("alder-files-job", move || {
            let mut fs = GioFs::new();
            model::drive(job, &mut fs, &link, &wall);
        }) {
            tracing::warn!(%error, "cannot start file operation worker");
            return Err("Could not start the file operation.".into());
        }
        self.sync_hold();
        Ok(())
    }

    fn sync_hold(&self) {
        let busy = self.jobs.borrow().busy();
        let mut hold = self.hold.borrow_mut();
        if busy && hold.is_none() {
            *hold = Some(self.app.hold());
        } else if !busy {
            hold.take();
        }
    }

    #[cfg(test)]
    pub fn is_holding(&self) -> bool {
        self.hold.borrow().is_some()
    }

    /// Takes back the latest Trash, rename or move.
    pub fn undo<F: Tree + Trash>(&self, fs: &mut F) -> Result<usize, String> {
        self.jobs.borrow_mut().undo(fs).map_err(|e| e.to_string())
    }

    /// Called by a timer: notices jobs that ended and refreshes every window's ring.
    pub fn tick(&self) {
        self.workers.reap();
        self.deliver_devices();
        let settled = if self.sample.get().is_some() {
            Vec::new()
        } else {
            self.jobs.borrow_mut().poll(wall())
        };
        self.sync_hold();
        self.windows.borrow_mut().retain(|w| w.upgrade().is_some());
        for window in self.live_windows() {
            window.jobs_changed(&settled);
        }
    }
}

/// What the popover asks for.
pub enum Act {
    Answer(JobId, Question, ActionId, bool),
    Control(JobId, Message),
    Undo,
    Dismiss(JobId),
}

type Handler = Rc<dyn Fn(Act)>;

/// One job's widgets, kept between refreshes: a press that straddles one still activates.
struct RowUi {
    line: widgets::JobLine,
    pause: gtk::Button,
    /// Whether the pause button now means Resume; read when it is pressed.
    paused: Rc<Cell<bool>>,
    cancel: gtk::Button,
}

/// What the popover holds now, so a refresh can change it in place.
#[derive(Default)]
struct Built {
    rows: Vec<RowUi>,
    age: Option<gtk::Label>,
}

/// One window's ring and its popover.
pub struct Ui {
    /// Made when first needed, so a window with no job never touches GTK for it.
    shell: std::cell::OnceCell<widgets::JobsPopover>,
    built: RefCell<Built>,
    key: RefCell<String>,
    opened: Cell<bool>,
}

/// The popover's width: the question's own (`dlg-width`), so the popover does not grow when one
/// is asked, and not with the numbers, which would carry its buttons out from under the pointer.
fn width() -> i32 {
    alder_tokens::Tokens::load()
        .ok()
        .and_then(|t| t.app("dlg-width"))
        .map_or(0, |v| v.round() as i32)
}

pub fn gap() -> i32 {
    alder_tokens::Tokens::load()
        .ok()
        .and_then(|t| t.space("6"))
        .map_or(0, |v| v.round() as i32)
}

impl Ui {
    pub fn new() -> Self {
        Self {
            shell: std::cell::OnceCell::new(),
            built: RefCell::default(),
            key: RefCell::default(),
            opened: Cell::new(false),
        }
    }

    fn shell(&self) -> &widgets::JobsPopover {
        self.shell.get_or_init(widgets::JobsPopover::new)
    }

    pub fn widget(&self) -> &gtk::MenuButton {
        self.shell().button()
    }

    /// Opens the popover the first time it is asked, for a sample that shows it open.
    pub fn open_once(&self) {
        if self.opened.replace(true) {
            return;
        }
        let pop = self.shell().popover().clone();
        glib::idle_add_local_once(move || pop.popup());
    }

    /// Opens the popover.
    pub fn popup(&self) {
        self.shell().popup();
    }

    pub fn is_open(&self) -> bool {
        self.shell.get().is_some_and(widgets::JobsPopover::is_open)
    }

    /// Shows what the model says. The popover's widgets are built when its shape changes (a
    /// conflict asked or answered, a job added or gone) and only updated in place otherwise,
    /// however often the numbers move, so a press is never lost to a refresh under the pointer.
    pub fn sync(&self, view: &JobsView, act: &Handler) {
        let Some(ring) = &view.ring else {
            if let Some(shell) = self.shell.get() {
                shell.update_ring(None);
            }
            return;
        };
        let shell = self.shell();
        shell.update_ring(Some(ring));
        let shape = shape_of(view);
        if *self.key.borrow() != shape {
            self.key.replace(shape);
            let (content, built) = content(view, act);
            shell.set_body(content.upcast_ref());
            self.built.replace(built);
            return;
        }
        let built = self.built.borrow();
        for (ui, row) in built.rows.iter().zip(&view.rows) {
            ui.line.update(&row.progress);
            ui.paused.set(row.pause.id.as_str() == model::ACTION_RESUME);
            widgets::set_button(&ui.pause, &row.pause);
            widgets::set_button(&ui.cancel, &row.cancel);
        }
        if let (Some(label), Some(recent)) = (&built.age, &view.recent) {
            label.set_label(recent.age.as_str());
        }
    }
}

/// What decides whether the popover's widgets are built again: who is shown and what is asked,
/// not how far along they are.
fn shape_of(view: &JobsView) -> String {
    format!(
        "{:?}",
        (
            view.rows
                .iter()
                .map(|r| (
                    r.id,
                    r.ask.as_ref().map(|a| (
                        a.question.entry,
                        a.heading.as_str().to_owned(),
                        a.detail.as_str().to_owned(),
                        a.identical.as_ref().map(|t| t.as_str().to_owned()),
                    ))
                ))
                .collect::<Vec<_>>(),
            view.lost.iter().map(|l| l.id).collect::<Vec<_>>(),
            view.recent.as_ref().map(|r| (
                r.toast.text.clone(),
                r.toast.undo.is_some(),
                r.age.as_str().is_empty()
            )),
        )
    )
}

fn content(view: &JobsView, act: &Handler) -> (gtk::Widget, Built) {
    let mut built = Built::default();
    let list = gtk::Box::new(gtk::Orientation::Vertical, gap());
    for row in &view.rows {
        let one = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let head = gtk::Box::new(gtk::Orientation::Horizontal, gap());
        let line = widgets::JobLine::new(&row.progress);
        line.widget().set_hexpand(true);
        line.widget().set_size_request(width(), -1);
        head.append(line.widget());
        let id = row.id;
        let paused = Rc::new(Cell::new(row.pause.id.as_str() == model::ACTION_RESUME));
        let (a, p) = (act.clone(), paused.clone());
        let on_pause: Rc<dyn Fn(&ActionId)> = Rc::new(move |_| {
            let message = if p.get() {
                Message::Resume
            } else {
                Message::Pause
            };
            a(Act::Control(id, message));
        });
        let a = act.clone();
        let on_cancel: Rc<dyn Fn(&ActionId)> =
            Rc::new(move |_| a(Act::Control(id, Message::Cancel)));
        let pause = widgets::button(&row.pause, true, &on_pause);
        let cancel = widgets::button(&row.cancel, true, &on_cancel);
        head.append(&pause);
        head.append(&cancel);
        built.rows.push(RowUi {
            line,
            pause,
            paused,
            cancel,
        });
        one.append(&head);
        if let Some(ask) = &row.ask {
            let notes = gtk::Box::new(gtk::Orientation::Vertical, 0);
            notes.set_margin_start(gap());
            notes.set_margin_end(gap());
            notes.set_margin_top(gap());
            notes.set_margin_bottom(gap());
            let one_notes = &notes;
            let heading = gtk::Label::new(Some(ask.heading.as_str()));
            heading.add_css_class("alder-pjob");
            heading.set_xalign(0.0);
            one_notes.append(&heading);
            let detail = gtk::Label::new(Some(ask.detail.as_str()));
            detail.add_css_class("alder-pdetail");
            detail.set_xalign(0.0);
            one_notes.append(&detail);
            if let Some(same) = &ask.identical {
                let note = gtk::Label::new(Some(same.as_str()));
                note.add_css_class("alder-pdetail");
                note.set_xalign(0.0);
                one_notes.append(&note);
            }
            one.append(&notes);
            let (a, question) = (act.clone(), ask.question.clone());
            one.append(&widgets::conflict(&ask.conflict, move |pressed, rest| {
                a(Act::Answer(id, question.clone(), pressed.clone(), rest));
            }));
        }
        list.append(&one);
    }
    for lost in &view.lost {
        let account = gtk::Box::new(gtk::Orientation::Vertical, 0);
        account.set_size_request(width(), -1);
        let heading = gtk::Label::new(Some(lost.heading.as_str()));
        heading.add_css_class("alder-pjob");
        heading.set_xalign(0.0);
        account.append(&heading);
        let detail = gtk::Label::new(Some(lost.detail.as_str()));
        detail.add_css_class("alder-pdetail");
        detail.set_xalign(0.0);
        detail.set_wrap(true);
        account.append(&detail);
        let (a, id) = (act.clone(), lost.id);
        let dismiss: Rc<dyn Fn(&ActionId)> = Rc::new(move |_| a(Act::Dismiss(id)));
        let button = widgets::button(&lost.dismiss, false, &dismiss);
        button.set_halign(gtk::Align::End);
        account.append(&button);
        list.append(&account);
    }
    if let Some(recent) = &view.recent {
        let a = act.clone();
        list.append(&widgets::toast_for(
            &Toast {
                text: recent.toast.text.clone(),
                tone: recent.toast.tone,
                undo: recent.toast.undo.clone(),
            },
            None,
            move |_| a(Act::Undo),
            || {},
        ));
        if !recent.age.as_str().is_empty() {
            let age = gtk::Label::new(Some(recent.age.as_str()));
            age.add_css_class("alder-pdetail");
            age.set_xalign(0.0);
            list.append(&age);
            built.age = Some(age);
        }
    }
    (list.upcast(), built)
}

#[cfg(test)]
mod tests {
    //! Real files under a temporary folder, through the GIO adapter and the model's job driver.
    use super::*;
    use alder_fileops::job::{ACTION_KEEP_BOTH, JobOp};
    use alder_files_model::jobs::{Phase, drive};
    use std::{fs, path::PathBuf, thread, time::Duration};

    fn p(path: &std::path::Path) -> alder_fileops::Path {
        alder_fileops_gio::convert::path_of(path).expect("a UTF-8 path")
    }

    struct World {
        dir: tempfile::TempDir,
        trash: PathBuf,
    }

    impl World {
        fn new() -> Self {
            let dir = tempfile::tempdir().expect("a temp dir");
            fs::create_dir_all(dir.path().join("src")).expect("src");
            fs::create_dir_all(dir.path().join("dest")).expect("dest");
            let trash = dir.path().join("trash");
            Self { dir, trash }
        }
        fn at(&self, rel: &str) -> PathBuf {
            self.dir.path().join(rel)
        }
        fn fs(&self) -> GioFs {
            GioFs::with_home_trash(self.trash.clone())
        }
        fn run(&self, jobs: &mut Jobs, request: &Request) -> thread::JoinHandle<model::Snapshot> {
            let (job, link) = jobs.begin(&self.fs(), request, wall()).expect("a job");
            let trash = self.trash.clone();
            thread::spawn(move || {
                let mut fs = GioFs::with_home_trash(trash);
                drive(job, &mut fs, &link, &wall)
            })
        }
    }

    /// The port as the app holds it: an event reaches the list, a second action is refused
    /// while the first runs, and a copy onto a read-only drive never starts.
    #[test]
    #[ignore = "requires a disposable GTK display"]
    fn the_host_follows_devices_and_refuses_a_read_only_destination()
    -> Result<(), Box<dyn std::error::Error>> {
        use alder_fileops::{DeviceAccess, DeviceKind, DeviceSpec, MemFs, Size};
        adw::init()?;
        let fs = MemFs::build()
            .device(
                DeviceSpec::new("CARD", DeviceKind::Drive, Size::new(1000))
                    .access(DeviceAccess::ReadOnly),
            )
            .finish()?;
        let host = Host::new(&adw::Application::builder().build());
        host.follow_devices(Box::new(fs));
        let id = host.devices().first().ok_or("no device")?.id;
        host.mount(id).map_err(|e| e.to_string())?;
        host.deliver_devices();
        let request = Request {
            op: JobOp::Copy,
            sources: vec![alder_fileops::Path::parse("/a")?],
            destination: alder_fileops::Path::parse("/run/media/me/CARD")?,
        };
        assert!(
            host.start(&request)
                .is_err_and(|why| why.contains("read only"))
        );
        assert!(!host.jobs().busy());
        Ok(())
    }

    #[test]
    #[ignore = "requires a disposable GTK display"]
    fn a_refresh_changes_the_popover_in_place_and_never_replaces_a_button()
    -> Result<(), Box<dyn std::error::Error>> {
        use alder_view::{Action, Label, Text};
        gtk::init()?;
        let request = Request {
            op: JobOp::Copy,
            sources: vec![alder_fileops::Path::parse("/a")?],
            destination: alder_fileops::Path::parse("/b")?,
        };
        let mut jobs = Jobs::default();
        let _kept = jobs.begin_deferred(&request, wall());
        let mut view = jobs.view(wall(), local_offset())?;
        let ui = Ui::new();
        let act: Handler = Rc::new(|_| {});
        ui.sync(&view, &act);
        let (pause, cancel, ring) = {
            let built = ui.built.borrow();
            let row = built.rows.first().ok_or("no row")?;
            (
                row.pause.clone(),
                row.cancel.clone(),
                ui.shell().ring().ok_or("no ring")?,
            )
        };
        let words = |b: &gtk::Button| {
            b.child()
                .and_then(|c| c.last_child())
                .and_then(|l| l.downcast::<gtk::Label>().ok())
                .map(|l| l.label().to_string())
        };
        assert_eq!(words(&pause).as_deref(), Some("Pause"));
        let label = pause.child().and_then(|c| c.last_child());
        // The job is paused and its numbers moved: the same widgets say so.
        let row = view.rows.first_mut().ok_or("no row")?;
        row.pause = Action::new(
            alder_view::ActionId::new(model::ACTION_RESUME)?,
            Text::new("Resume"),
            Label::new("Resume this job")?,
        );
        row.progress.detail = Some(Text::new("From src . Paused"));
        ui.sync(&view, &act);
        let built = ui.built.borrow();
        let row = built.rows.first().ok_or("no row")?;
        assert_eq!(row.pause, pause, "the pause button was replaced");
        assert_eq!(row.cancel, cancel, "the cancel button was replaced");
        assert_eq!(
            ui.shell().ring().as_ref(),
            Some(&ring),
            "the ring was replaced"
        );
        assert_eq!(words(&pause).as_deref(), Some("Resume"));
        // Not even its words are replaced: a widget swapped under a still pointer drops the
        // next press.
        assert_eq!(pause.child().and_then(|c| c.last_child()), label);
        assert!(row.paused.get(), "a press now resumes");
        Ok(())
    }

    fn leftovers(dir: &std::path::Path) -> Vec<String> {
        fs::read_dir(dir)
            .expect("a folder")
            .map(|e| {
                e.expect("an entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .filter(|n| n.contains("alder-copy"))
            .collect()
    }

    #[test]
    fn a_real_copy_asks_about_the_file_that_differs_and_skips_the_identical_one() {
        let w = World::new();
        for (rel, text) in [
            ("src/a.txt", "alpha"),
            ("src/same.txt", "same"),
            ("src/diff.txt", "new"),
            ("dest/same.txt", "same"),
            ("dest/diff.txt", "old"),
        ] {
            fs::write(w.at(rel), text).expect("a file");
        }
        let mut jobs = Jobs::default();
        let request = Request {
            op: JobOp::Copy,
            sources: ["a.txt", "same.txt", "diff.txt"]
                .map(|n| p(&w.at(&format!("src/{n}"))))
                .to_vec(),
            destination: p(&w.at("dest")),
        };
        let run = w.run(&mut jobs, &request);
        let (id, question) = loop {
            if let Some(s) = jobs.snapshots().into_iter().find(|s| !s.waiting.is_empty()) {
                break (s.id, s.waiting[0].clone());
            }
            thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(question.name.as_str(), "diff.txt");
        // The rest did not wait for the answer.
        assert_eq!(fs::read_to_string(w.at("dest/a.txt")).expect("a"), "alpha");
        let keep = ActionId::new(ACTION_KEEP_BOTH).expect("id");
        assert!(jobs.answer(id, &question, &keep, false));
        let end = run.join().expect("the job ran");
        assert_eq!(end.phase, Phase::Finished);
        assert_eq!(fs::read_to_string(w.at("dest/diff.txt")).expect("d"), "old");
        let mut names: Vec<_> = fs::read_dir(w.at("dest"))
            .expect("dest")
            .map(|e| e.expect("e").file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names.len(), 4, "{names:?}");
        let copy = names
            .iter()
            .find(|n| n.starts_with("diff") && *n != "diff.txt")
            .expect("a kept copy");
        assert_eq!(
            fs::read_to_string(w.at(&format!("dest/{copy}"))).expect("c"),
            "new"
        );
        assert!(leftovers(&w.at("dest")).is_empty());
        assert!(w.at("src/diff.txt").exists());
    }

    #[test]
    fn a_real_deferred_copy_reads_its_tree_on_the_job_thread_and_ends_whole() {
        let w = World::new();
        for d in ["a", "a/b"] {
            fs::create_dir_all(w.at(&format!("src/tree/{d}"))).expect("folder");
        }
        for (rel, text) in [
            ("a/one.txt", "1"),
            ("a/b/two.txt", "22"),
            ("top.txt", "333"),
        ] {
            fs::write(w.at(&format!("src/tree/{rel}")), text).expect("a file");
        }
        let mut jobs = Jobs::default();
        let request = Request {
            op: JobOp::Copy,
            sources: vec![p(&w.at("src/tree"))],
            destination: p(&w.at("dest")),
        };
        let (job, link) = jobs.begin_deferred(&request, wall());
        // Made at once, before anything was read.
        assert_eq!(jobs.snapshots()[0].phase, Phase::Preparing);
        assert!(!w.at("dest/tree").exists());
        let trash = w.trash.clone();
        let end = thread::spawn(move || {
            let mut fs = GioFs::with_home_trash(trash);
            drive(job, &mut fs, &link, &wall)
        })
        .join()
        .expect("ran");
        assert_eq!(end.phase, Phase::Finished);
        assert_eq!(end.progress.map(|p| p.total), Some(6));
        assert_eq!(
            fs::read_to_string(w.at("dest/tree/a/b/two.txt")).expect("copied"),
            "22"
        );
        assert!(leftovers(&w.at("dest/tree")).is_empty());
        let settled = jobs.poll(wall());
        assert_eq!(settled.len(), 1);
        assert!(settled[0].failure.is_none() && settled[0].touched);
    }

    #[test]
    fn a_real_trash_is_undone_exactly_and_refused_when_the_place_was_taken() {
        let w = World::new();
        fs::write(w.at("src/a.txt"), "alpha").expect("a");
        let mut jobs = Jobs::default();
        let request = Request {
            op: JobOp::Trash,
            sources: vec![p(&w.at("src/a.txt"))],
            destination: p(&w.at("src")),
        };
        w.run(&mut jobs, &request).join().expect("ran");
        let settled = jobs.poll(wall());
        assert_eq!(settled.len(), 1);
        assert!(settled[0].undoable, "{:?}", settled[0]);
        assert!(!w.at("src/a.txt").exists());
        assert_eq!(jobs.undo(&mut w.fs()).expect("undone"), 1);
        assert_eq!(
            fs::read_to_string(w.at("src/a.txt")).expect("back"),
            "alpha"
        );

        w.run(&mut jobs, &request).join().expect("ran");
        jobs.poll(wall());
        fs::write(w.at("src/a.txt"), "someone else").expect("taken");
        assert!(jobs.undo(&mut w.fs()).is_err());
        assert_eq!(
            fs::read_to_string(w.at("src/a.txt")).expect("kept"),
            "someone else"
        );
    }

    #[test]
    fn a_real_rename_refuses_a_taken_name_and_can_be_undone() {
        let w = World::new();
        fs::write(w.at("src/a.txt"), "a").expect("a");
        fs::write(w.at("src/b.txt"), "b").expect("b");
        let mut jobs = Jobs::default();
        let from = p(&w.at("src/a.txt"));
        let why = jobs.rename(&mut w.fs(), &from, "b.txt").expect_err("taken");
        assert_eq!(why.to_string(), "“b.txt” is already taken in this folder.");
        assert!(jobs.rename(&mut w.fs(), &from, "c.txt").is_ok());
        assert!(w.at("src/c.txt").exists() && !w.at("src/a.txt").exists());
        jobs.undo(&mut w.fs()).expect("undone");
        assert!(w.at("src/a.txt").exists() && !w.at("src/c.txt").exists());
    }

    #[test]
    fn cancelling_a_big_copy_leaves_no_part_of_it_and_keeps_the_source() {
        let w = World::new();
        let big = fs::File::create(w.at("src/big.bin")).expect("big");
        big.set_len(256 << 20).expect("sparse");
        let mut jobs = Jobs::default();
        let request = Request {
            op: JobOp::Copy,
            sources: vec![p(&w.at("src/big.bin"))],
            destination: p(&w.at("dest")),
        };
        let run = w.run(&mut jobs, &request);
        let id = jobs.snapshots()[0].id;
        // As soon as bytes are moving, cancel.
        for _ in 0..2000 {
            if jobs.snapshots()[0].in_flight > 0 {
                break;
            }
            thread::sleep(Duration::from_millis(1));
        }
        jobs.control(id, Message::Cancel);
        let end = run.join().expect("ran");
        let there = w.at("dest/big.bin");
        match end.phase {
            // Cancelled in time: nothing of it, not even a staged part.
            Phase::Cancelled => assert!(!there.exists()),
            // The copy won the race: then it is whole.
            _ => assert_eq!(fs::metadata(&there).expect("whole").len(), 256 << 20),
        }
        assert!(leftovers(&w.at("dest")).is_empty());
        assert_eq!(
            fs::metadata(w.at("src/big.bin")).expect("source").len(),
            256 << 20
        );
    }

    /// Keep-alive (#1218): `Host::sync_hold` acquires `Application::hold` while a job is busy so
    /// the GTK application stays alive after its last window closes, and releases the hold so the
    /// application exits on its own once the job finishes.
    #[test]
    #[ignore = "requires a disposable GTK display"]
    fn keep_alive_holds_application_after_last_window_closes_until_job_finishes()
    -> Result<(), Box<dyn std::error::Error>> {
        adw::init()?;
        let w = World::new();
        fs::write(w.at("src/hold.txt"), "new-payload")?;
        fs::write(w.at("dest/hold.txt"), "old-payload")?;
        let request = Request {
            op: JobOp::Copy,
            sources: vec![p(&w.at("src/hold.txt"))],
            destination: p(&w.at("dest")),
        };

        let app = adw::Application::builder()
            .application_id("dev.alderlinux.Files.KeepAliveTest")
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        let host = Host::new(&app);
        let survived_close = Rc::new(Cell::new(false));
        let answered = Rc::new(Cell::new(false));
        let timed_out = Rc::new(Cell::new(false));

        let host_act = host.clone();
        let req_act = request.clone();
        let survived_act = survived_close.clone();
        let answered_act = answered.clone();
        let timed_out_act = timed_out.clone();
        app.connect_activate(move |app| {
            let window = adw::ApplicationWindow::builder()
                .application(app)
                .title("Keep-alive test")
                .build();
            window.present();
            host_act.start(&req_act).expect("job starts");
            assert!(
                host_act.is_holding(),
                "Host::sync_hold must acquire Application::hold when a job starts"
            );

            // Close the only window while the job is running/waiting on the conflict.
            window.close();

            let host_tick = host_act.clone();
            let app_tick = app.clone();
            let survived_tick = survived_act.clone();
            let answered_tick = answered_act.clone();
            let ticks_without_windows = Rc::new(Cell::new(0_u32));
            glib::timeout_add_local(Duration::from_millis(25), move || {
                host_tick.tick();
                if app_tick.windows().is_empty() && !answered_tick.get() {
                    let count = ticks_without_windows.get().saturating_add(1);
                    ticks_without_windows.set(count);
                    // Wait 8 ticks (~200 ms) with zero windows to prove the app stayed alive.
                    if count >= 8 {
                        let waiting = host_tick
                            .jobs()
                            .snapshots()
                            .into_iter()
                            .find_map(|s| s.waiting.first().cloned().map(|q| (s.id, q)));
                        if let Some((id, q)) = waiting {
                            assert!(
                                host_tick.is_holding(),
                                "hold must remain active while zero windows are open"
                            );
                            survived_tick.set(true);
                            let keep = ActionId::new(ACTION_KEEP_BOTH).expect("id");
                            assert!(host_tick.jobs().answer(id, &q, &keep, false));
                            answered_tick.set(true);
                        }
                    }
                }
                if answered_tick.get() && !host_tick.is_holding() {
                    return glib::ControlFlow::Break;
                }
                glib::ControlFlow::Continue
            });

            // Watchdog so a regression fails fast instead of hanging.
            let app_wd = app.clone();
            let timed_out_wd = timed_out_act.clone();
            glib::timeout_add_local_once(Duration::from_secs(10), move || {
                timed_out_wd.set(true);
                app_wd.quit();
            });
        });

        let exit = app.run_with_args(&["alder-files-keepalive-test"]);
        assert_eq!(exit, glib::ExitCode::SUCCESS);
        assert!(
            !timed_out.get(),
            "application did not exit after hold released"
        );
        assert!(
            survived_close.get(),
            "application must remain alive after closing its last window while job runs"
        );
        assert!(
            !host.is_holding(),
            "Host::sync_hold must release Application::hold once the job finishes"
        );
        assert_eq!(fs::read_to_string(w.at("dest/hold.txt"))?, "old-payload");
        let kept = fs::read_dir(w.at("dest"))?
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .find(|n| n.starts_with("hold") && n != "hold.txt")
            .ok_or("expected kept copy in destination")?;
        assert_eq!(
            fs::read_to_string(w.at(&format!("dest/{kept}")))?,
            "new-payload"
        );
        Ok(())
    }
}
