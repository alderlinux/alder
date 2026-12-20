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
    JobId, Trash, Tree,
    job::{Question, Request},
};
use alder_fileops_gio::GioFs;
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
    /// A recorded sample: the clock stands still and nothing can be started.
    sample: Cell<Option<Timestamp>>,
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
            sample: Cell::default(),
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

    /// Makes the job and runs it on its own thread, which also reads the sources: a copy of a
    /// huge tree never holds this one. The window shows it at once as "Preparing".
    pub fn start(&self, request: &Request) -> Result<(), String> {
        if self.sample.get().is_some() {
            return Err("Sample files cannot be changed.".into());
        }
        let (job, link) = self.jobs.borrow_mut().begin_deferred(request, wall());
        std::thread::spawn(move || {
            let mut fs = GioFs::new();
            model::drive(job, &mut fs, &link, &wall);
        });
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

    /// Takes back the latest Trash, rename or move.
    pub fn undo<F: Tree + Trash>(&self, fs: &mut F) -> Result<usize, String> {
        self.jobs.borrow_mut().undo(fs).map_err(|e| e.to_string())
    }

    /// Called by a timer: notices jobs that ended and refreshes every window's ring.
    pub fn tick(&self) {
        let settled = if self.sample.get().is_some() {
            Vec::new()
        } else {
            self.jobs.borrow_mut().poll(wall())
        };
        self.sync_hold();
        self.windows.borrow_mut().retain(|w| w.upgrade().is_some());
        let windows: Vec<_> = self
            .windows
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .collect();
        for window in windows {
            window.jobs_changed(&settled);
        }
    }
}

/// What the popover asks for.
pub enum Act {
    Answer(JobId, Question, ActionId, bool),
    Control(JobId, Message),
    Undo,
}

type Handler = Rc<dyn Fn(Act)>;

/// One window's ring and its popover.
pub struct Ui {
    /// Made when first needed, so a window with no job never touches GTK for it.
    parts: std::cell::OnceCell<(gtk::MenuButton, gtk::Popover)>,
    key: RefCell<String>,
    built: Cell<i64>,
    opened: Cell<bool>,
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
            parts: std::cell::OnceCell::new(),
            key: RefCell::default(),
            built: Cell::new(i64::MIN),
            opened: Cell::new(false),
        }
    }

    fn parts(&self) -> &(gtk::MenuButton, gtk::Popover) {
        self.parts.get_or_init(|| {
            let pop = gtk::Popover::new();
            pop.set_has_arrow(true);
            let button = gtk::MenuButton::new();
            button.set_has_frame(false);
            button.add_css_class("alder-tool");
            button.set_valign(gtk::Align::Center);
            button.set_popover(Some(&pop));
            button.set_visible(false);
            (button, pop)
        })
    }

    pub fn widget(&self) -> &gtk::MenuButton {
        &self.parts().0
    }

    /// Opens the popover the first time it is asked, for a sample that shows it open.
    pub fn open_once(&self) {
        if self.opened.replace(true) {
            return;
        }
        let pop = self.parts().1.clone();
        glib::idle_add_local_once(move || pop.popup());
    }

    pub fn is_open(&self) -> bool {
        self.parts.get().is_some_and(|(_, pop)| pop.is_visible())
    }

    /// Shows what the model says. The popover is rebuilt when its shape changes (a conflict
    /// asked or answered, a job added or gone) and about once a second for the numbers, so a
    /// press is never lost to a rebuild under the pointer.
    pub fn sync(&self, view: &JobsView, now_ms: i64, act: &Handler) {
        let Some(ring) = &view.ring else {
            if let Some((button, pop)) = self.parts.get() {
                button.set_visible(false);
                pop.popdown();
            }
            return;
        };
        let (button, pop) = self.parts();
        button.set_visible(true);
        let shape = format!(
            "{:?}",
            (
                view.rows
                    .iter()
                    .map(|r| (
                        r.id,
                        r.pause.id.clone(),
                        r.ask.as_ref().map(|a| a.question.entry)
                    ))
                    .collect::<Vec<_>>(),
                view.recent.as_ref().map(|r| r.toast.text.clone()),
            )
        );
        let stale = now_ms.saturating_sub(self.built.get()) >= 1000;
        if *self.key.borrow() == shape && !stale {
            return;
        }
        self.key.replace(shape);
        self.built.set(now_ms);
        button.set_child(Some(&widgets::progress_ring(ring)));
        pop.set_child(Some(&content(view, act)));
    }
}

fn content(view: &JobsView, act: &Handler) -> gtk::Widget {
    let list = gtk::Box::new(gtk::Orientation::Vertical, gap());
    for row in &view.rows {
        let one = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let head = gtk::Box::new(gtk::Orientation::Horizontal, gap());
        let progress = widgets::job_popover(std::slice::from_ref(&row.progress));
        progress.set_hexpand(true);
        head.append(&progress);
        let id = row.id;
        let a = act.clone();
        let on_control: Rc<dyn Fn(&ActionId)> = Rc::new(move |pressed| {
            let message = match pressed.as_str() {
                model::ACTION_PAUSE => Message::Pause,
                model::ACTION_RESUME => Message::Resume,
                _ => Message::Cancel,
            };
            a(Act::Control(id, message));
        });
        head.append(&widgets::button(&row.pause, true, &on_control));
        head.append(&widgets::button(&row.cancel, true, &on_control));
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
        }
    }
    list.upcast()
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
}
