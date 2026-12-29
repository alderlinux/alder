//! "Restore from a backup": the dialog of the mockups `m2-2b`, `m2-2c` and `13f`, drawn from the
//! model's view. The service is reached on a worker thread, one short call at a time, with its own
//! connection; the dialog never waits on it and a restore goes on if the dialog is closed.

use crate::restore_io::execute;
use crate::window::{card, heading, lines, space};
use alder_backup::{Answer, Location};
use alder_backup_client::Client;
use alder_domain::{Timestamp, UtcOffset};
use alder_fileops::{Path, Volumes};
use alder_fileops_gio::GioFs;
use alder_tokens::Tokens;
use alder_welcome_model::restore::{self, Command, Event, Restore, Step};
use alder_welcome_model::restore_view::{self, Body, Context, GroveLine, Pill};
use libadwaita as adw;
use libadwaita::gio;
use libadwaita::glib;
use libadwaita::gtk;
use libadwaita::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Decides whether the restore dialog's 1 s status polling timer should run (#1459).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PollGate {
    open: bool,
    step: Step,
}

impl PollGate {
    const fn should_poll(self) -> bool {
        self.open && matches!(self.step, Step::Running)
    }
}

/// Where backups are looked for: every volume that is not the system's own root.
fn drives() -> Vec<Location> {
    GioFs::new()
        .volumes()
        .unwrap_or_default()
        .into_iter()
        .filter(|v| !v.mount.is_root())
        .map(|v| Location {
            volume: v.id,
            folder: Path::root(),
        })
        .collect()
}

fn context() -> Context {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(0));
    let minutes = glib::DateTime::now_local()
        .ok()
        .and_then(|t| i32::try_from(t.utc_offset().as_minutes()).ok())
        .and_then(UtcOffset::from_minutes)
        .unwrap_or(UtcOffset::UTC);
    Context {
        now: Timestamp::from_millis(now),
        offset: minutes,
    }
}

/// What a command did when the service could not be reached at all.
fn unreachable(command: &Command) -> Vec<Event> {
    use alder_backup::BackupError::Unavailable;
    match command {
        Command::Scan => vec![Event::Scanned(restore::Scan::default())],
        Command::Preview(id) => vec![Event::Previewed(*id, Err(Unavailable))],
        Command::Start(..) => vec![Event::Started(Err(Unavailable))],
        Command::CheckRunning | Command::CancelJob | Command::OpenGroves | Command::Close => {
            Vec::new()
        }
    }
}

struct Dialog {
    window: adw::Window,
    tokens: Tokens,
    state: RefCell<Restore>,
    body: gtk::Box,
    step_of: gtk::Label,
    title: gtk::Label,
    hint: gtk::Label,
    cancel: gtk::Button,
    primary: gtk::Button,
    open: Cell<bool>,
    timer: RefCell<Option<glib::SourceId>>,
    poll_in_flight: Cell<bool>,
}

impl Drop for Dialog {
    fn drop(&mut self) {
        self.stop_timer();
    }
}

fn pill(kind: Pill, text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class(match kind {
        Pill::Good => "success",
        Pill::Busy => "accent",
        Pill::Quiet => "dim-label",
        Pill::Bad => "error",
    });
    label.set_valign(gtk::Align::Center);
    label
}

fn grove_rows(list: &[GroveLine], tokens: &Tokens) -> Option<gtk::ListBox> {
    if list.is_empty() {
        return None;
    }
    let card = card();
    let pad_v = space(tokens, "2");
    for g in list {
        let line = gtk::Box::new(gtk::Orientation::Horizontal, space(tokens, "3"));
        line.set_margin_top(pad_v);
        line.set_margin_bottom(pad_v);
        let note = g.note.as_ref().map_or("", |n| n.as_str());
        let text = if note.is_empty() {
            let l = gtk::Label::new(Some(g.name.as_str()));
            l.add_css_class("heading");
            l.set_xalign(0.0);
            l.set_hexpand(true);
            l.upcast::<gtk::Widget>()
        } else {
            lines(g.name.as_str(), note).upcast()
        };
        line.append(&text);
        if let Some((kind, words)) = &g.pill {
            line.append(&pill(*kind, words.as_str()));
        }
        let row = gtk::ListBoxRow::new();
        row.set_activatable(false);
        row.set_child(Some(&line));
        card.append(&row);
    }
    Some(card)
}

fn choice_row(title: &str, line: &str, chosen: bool, tokens: &Tokens) -> gtk::ListBoxRow {
    let row_box = gtk::Box::new(gtk::Orientation::Horizontal, space(tokens, "3"));
    let pad_v = space(tokens, "2");
    row_box.set_margin_top(pad_v);
    row_box.set_margin_bottom(pad_v);
    row_box.append(&gtk::Image::from_icon_name(if chosen {
        "check-symbolic"
    } else {
        "circle-symbolic"
    }));
    row_box.append(&lines(title, line));
    let row = gtk::ListBoxRow::new();
    row.set_child(Some(&row_box));
    row
}

impl Dialog {
    fn stop_timer(&self) {
        let timer = self.timer.borrow_mut().take();
        if let Some(id) = timer {
            id.remove();
        }
    }

    fn close_lifecycle(&self) {
        self.open.set(false);
        self.stop_timer();
    }

    fn send(self: &Rc<Self>, event: Event) {
        if !self.open.get() {
            return;
        }
        let (next, commands) = restore::step(self.state.borrow().clone(), event);
        *self.state.borrow_mut() = next;
        for command in commands {
            if command == Command::Close {
                self.close_lifecycle();
                self.window.close();
                continue;
            }
            if command == Command::OpenGroves {
                crate::machine::open_groves(&alder_apps_gio::GioLauncher::without_token());
                continue;
            }
            let me = Rc::downgrade(self);
            alder_ui::tasks::spawn_local(async move {
                let c = command.clone();
                let result = alder_ui::tasks::spawn_blocking(move || match Client::connect() {
                    Ok(client) => execute(&client, &drives(), &c),
                    Err(_) => unreachable(&c),
                })
                .await;
                if let Some(me) = me.upgrade()
                    && me.open.get()
                {
                    for e in result.unwrap_or_default() {
                        me.send(e);
                    }
                }
            });
        }
        self.draw();
    }

    fn draw(self: &Rc<Self>) {
        let state = self.state.borrow().clone();
        let v = restore_view::view(&state, context());
        self.title.set_text(v.title.as_str());
        self.step_of.set_text(v.step_of.as_str());
        self.hint.set_text(v.hint.as_str());
        match &v.cancel {
            Some(t) => {
                self.cancel.set_label(t.as_str());
                self.cancel.set_visible(true);
            }
            None => self.cancel.set_visible(false),
        }
        match &v.primary {
            Some(p) => {
                self.primary.set_label(p.text.as_str());
                self.primary.set_sensitive(p.enabled);
                self.primary.set_visible(true);
            }
            None => self.primary.set_visible(false),
        }
        while let Some(child) = self.body.first_child() {
            self.body.remove(&child);
        }
        match &v.body {
            Body::Choose {
                heading: h,
                empty,
                rows,
                problem,
            } => {
                self.body.append(&heading(h.as_str()));
                if let Some(e) = empty {
                    let l = gtk::Label::new(Some(e.as_str()));
                    l.add_css_class("dim-label");
                    l.set_wrap(true);
                    l.set_xalign(0.0);
                    self.body.append(&l);
                }
                if !rows.is_empty() {
                    let list = card();
                    for r in rows {
                        list.append(&choice_row(
                            r.title.as_str(),
                            r.line.as_str(),
                            r.selected,
                            &self.tokens,
                        ));
                    }
                    let ids: Vec<_> = rows.iter().map(|r| r.id).collect();
                    let me = Rc::clone(self);
                    list.connect_row_activated(move |_, row| {
                        if let Some(id) = usize::try_from(row.index()).ok().and_then(|i| ids.get(i))
                        {
                            me.send(Event::Selected(*id));
                        }
                    });
                    self.body.append(&list);
                }
                if let Some(p) = problem {
                    self.body.append(&warning(p.as_str()));
                }
            }
            Body::Review {
                heading: h,
                counts,
                question,
                groves,
                problem,
            } => {
                self.body.append(&heading(h.as_str()));
                for c in counts {
                    let line =
                        gtk::Box::new(gtk::Orientation::Horizontal, space(&self.tokens, "3"));
                    let n = gtk::Label::new(Some(c.number.as_str()));
                    n.add_css_class("heading");
                    if c.attention {
                        n.add_css_class("warning");
                    }
                    n.set_width_chars(7);
                    n.set_xalign(1.0);
                    let w = gtk::Label::new(Some(c.words.as_str()));
                    w.set_xalign(0.0);
                    line.append(&n);
                    line.append(&w);
                    self.body.append(&line);
                }
                if let Some((q, options)) = question {
                    self.body.append(&heading(q.as_str()));
                    let list = card();
                    for o in options {
                        list.append(&choice_row(
                            o.title.as_str(),
                            o.line.as_str(),
                            o.chosen,
                            &self.tokens,
                        ));
                    }
                    let answers: Vec<Answer> = options.iter().map(|o| o.answer).collect();
                    let me = Rc::clone(self);
                    list.connect_row_activated(move |_, row| {
                        if let Some(a) = usize::try_from(row.index())
                            .ok()
                            .and_then(|i| answers.get(i))
                        {
                            me.send(Event::Answered(*a));
                        }
                    });
                    self.body.append(&list);
                }
                if let Some(list) = grove_rows(groves, &self.tokens) {
                    self.body.append(&heading("Groves that will be rebuilt"));
                    self.body.append(&list);
                }
                if let Some(p) = problem {
                    self.body.append(&warning(p.as_str()));
                }
            }
            Body::Running {
                heading: h,
                bar,
                detail,
                groves,
            } => {
                self.body.append(&heading(h.as_str()));
                let progress = gtk::ProgressBar::new();
                match bar {
                    Some(r) => progress.set_fraction(f64::from(r.get()) / 1000.0),
                    None => progress.pulse(),
                }
                self.body.append(&progress);
                let d = gtk::Label::new(Some(detail.as_str()));
                d.set_xalign(0.0);
                d.add_css_class("dim-label");
                self.body.append(&d);
                if let Some(list) = grove_rows(groves, &self.tokens) {
                    self.body.append(&heading("Groves"));
                    self.body.append(&list);
                }
            }
            Body::Done {
                ok,
                heading: h,
                line,
                groves,
                open_groves,
            } => {
                let h = heading(h.as_str());
                h.add_css_class(if *ok { "success" } else { "error" });
                self.body.append(&h);
                let l = gtk::Label::new(Some(line.as_str()));
                l.set_wrap(true);
                l.set_xalign(0.0);
                self.body.append(&l);
                if let Some(list) = grove_rows(groves, &self.tokens) {
                    self.body.append(&list);
                }
                if *open_groves {
                    let button = gtk::Button::with_label("Open Groves");
                    button.set_halign(gtk::Align::Start);
                    let me = Rc::clone(self);
                    button.connect_clicked(move |_| me.send(Event::OpenGrovesPressed));
                    self.body.append(&button);
                }
            }
        }
        if (PollGate {
            open: self.open.get(),
            step: state.step,
        })
        .should_poll()
        {
            self.tick();
        } else {
            self.stop_timer();
        }
    }

    /// While the dialog is open and the restore runs, ask the service how it stands once a second.
    fn tick(self: &Rc<Self>) {
        if !self.open.get() || self.timer.borrow().is_some() {
            return;
        }
        let weak = Rc::downgrade(self);
        let id = glib::timeout_add_seconds_local(1, move || {
            let Some(me) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let gate = PollGate {
                open: me.open.get() && me.window.is_visible(),
                step: me.state.borrow().step,
            };
            if !gate.should_poll() {
                me.timer.borrow_mut().take();
                return glib::ControlFlow::Break;
            }
            if me.poll_in_flight.replace(true) {
                return glib::ControlFlow::Continue;
            }
            let again = Rc::downgrade(&me);
            alder_ui::tasks::spawn_local(async move {
                let result = alder_ui::tasks::spawn_blocking(|| {
                    Client::connect().ok().and_then(|c| {
                        use alder_backup::Backup;
                        c.status().ok()
                    })
                })
                .await;
                if let Some(me) = again.upgrade() {
                    me.poll_in_flight.set(false);
                    if me.open.get()
                        && let Ok(Some(status)) = result
                    {
                        me.send(Event::StatusChanged(status));
                    }
                }
            });
            glib::ControlFlow::Continue
        });
        *self.timer.borrow_mut() = Some(id);
    }
}

fn warning(text: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.add_css_class("warning");
    l.set_wrap(true);
    l.set_xalign(0.0);
    l
}

/// Open the dialog over Welcome's window.
pub fn open(parent: &adw::ApplicationWindow) {
    open_at(parent, None);
}

/// [`open`], showing `start` instead of looking at the drives (screenshots).
pub fn open_at(parent: &adw::ApplicationWindow, start: Option<Restore>) {
    let Ok(tokens) = Tokens::load() else {
        tracing::error!("cannot load design tokens for Restore dialog");
        return;
    };
    let window = adw::Window::builder()
        .transient_for(parent)
        .modal(true)
        .default_width(480)
        .default_height(420)
        .build();
    let pad_h = space(&tokens, "5");
    let head = gtk::Box::new(gtk::Orientation::Horizontal, space(&tokens, "2"));
    head.set_margin_top(space(&tokens, "4"));
    head.set_margin_bottom(space(&tokens, "3"));
    head.set_margin_start(pad_h);
    head.set_margin_end(pad_h);
    let title = gtk::Label::new(None);
    title.add_css_class("heading");
    title.set_hexpand(true);
    let step_of = gtk::Label::new(None);
    step_of.add_css_class("dim-label");
    head.append(&title);
    head.append(&step_of);
    let body = gtk::Box::new(gtk::Orientation::Vertical, space(&tokens, "3"));
    body.set_margin_start(pad_h);
    body.set_margin_end(pad_h);
    body.set_vexpand(true);
    let foot = gtk::Box::new(gtk::Orientation::Horizontal, space(&tokens, "2"));
    foot.set_margin_start(pad_h);
    foot.set_margin_end(pad_h);
    foot.set_margin_top(space(&tokens, "3"));
    foot.set_margin_bottom(space(&tokens, "4"));
    let hint = gtk::Label::new(None);
    hint.add_css_class("dim-label");
    hint.set_hexpand(true);
    hint.set_xalign(0.0);
    let cancel = gtk::Button::with_label("Cancel");
    let primary = gtk::Button::with_label("Next");
    primary.add_css_class("suggested-action");
    foot.append(&hint);
    foot.append(&cancel);
    foot.append(&primary);
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.append(&head);
    root.append(&body);
    root.append(&foot);
    window.set_content(Some(&root));

    let dialog = Rc::new(Dialog {
        window: window.clone(),
        tokens,
        state: RefCell::new(Restore::default()),
        body,
        step_of,
        title,
        hint,
        cancel: cancel.clone(),
        primary: primary.clone(),
        open: Cell::new(true),
        timer: RefCell::new(None),
        poll_in_flight: Cell::new(false),
    });
    let me = Rc::clone(&dialog);
    cancel.connect_clicked(move |_| me.send(Event::CancelPressed));
    let me = Rc::clone(&dialog);
    primary.connect_clicked(move |_| {
        let event = match me.state.borrow().step {
            Step::Choose => Event::NextPressed,
            Step::Review => Event::RestorePressed,
            Step::Done => Event::DonePressed,
            Step::Running => return,
        };
        me.send(event);
    });
    let monitor = gio::VolumeMonitor::get();
    let weak = Rc::downgrade(&dialog);
    let added_id = monitor.connect_mount_added(move |_, _| {
        if let Some(me) = weak.upgrade() {
            me.send(Event::DrivesChanged);
        }
    });
    let weak = Rc::downgrade(&dialog);
    let removed_id = monitor.connect_mount_removed(move |_, _| {
        if let Some(me) = weak.upgrade() {
            me.send(Event::DrivesChanged);
        }
    });
    let close_dialog = Rc::downgrade(&dialog);
    window.connect_close_request(move |_| {
        if let Some(me) = close_dialog.upgrade() {
            me.close_lifecycle();
        }
        glib::Propagation::Proceed
    });
    let destroy_dialog = Rc::downgrade(&dialog);
    let handlers = RefCell::new(Some((monitor, added_id, removed_id)));
    window.connect_destroy(move |_| {
        if let Some(me) = destroy_dialog.upgrade() {
            me.close_lifecycle();
        }
        let taken = handlers.borrow_mut().take();
        if let Some((monitor, added_id, removed_id)) = taken {
            monitor.disconnect(added_id);
            monitor.disconnect(removed_id);
        }
    });
    match start {
        Some(state) => {
            *dialog.state.borrow_mut() = state;
            dialog.draw();
        }
        None => dialog.send(Event::Opened),
    }
    window.present();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn poll_gate_runs_only_when_open_and_running() {
        for step in [Step::Choose, Step::Review, Step::Running, Step::Done] {
            let open = PollGate { open: true, step };
            let closed = PollGate { open: false, step };
            assert_eq!(open.should_poll(), step == Step::Running);
            assert!(!closed.should_poll());
        }
    }

    #[test]
    fn gated_timer_stops_immediately_on_close_or_completion() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

        let context = glib::MainContext::new();
        let open = Arc::new(AtomicBool::new(true));
        let ticks = Arc::new(AtomicU32::new(0));
        let o = open.clone();
        let t = ticks.clone();
        let source = glib::timeout_source_new(
            Duration::from_millis(5),
            None,
            glib::Priority::DEFAULT,
            move || {
                let gate = PollGate {
                    open: o.load(Ordering::Relaxed),
                    step: Step::Running,
                };
                if !gate.should_poll() {
                    return glib::ControlFlow::Break;
                }
                let count = t.fetch_add(1, Ordering::Relaxed) + 1;
                if count >= 2 {
                    // Simulate closing the dialog while a restore is still running.
                    o.store(false, Ordering::Relaxed);
                }
                glib::ControlFlow::Continue
            },
        );
        let id = source.attach(Some(&context));
        let deadline = std::time::Instant::now() + Duration::from_millis(500);
        while std::time::Instant::now() < deadline && context.find_source_by_id(&id).is_some() {
            context.iteration(false);
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(ticks.load(Ordering::Relaxed), 2);
        // Pump further: once closed, the timer removed itself via ControlFlow::Break.
        let settle = std::time::Instant::now() + Duration::from_millis(30);
        while std::time::Instant::now() < settle {
            context.iteration(false);
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(ticks.load(Ordering::Relaxed), 2);
        assert!(context.find_source_by_id(&id).is_none());
    }
}
