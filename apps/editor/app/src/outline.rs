//! A single debounced scan for the front Markdown buffer. Only text crosses to the worker.
use alder_editor_model::{DocumentId, Heading, Outline, current_heading};
use alder_tokens::Tokens;
use alder_ui::widgets;
use libadwaita::{gio, glib, gtk, prelude::*};
use sourceview5::View;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    num::NonZeroU32,
    rc::Rc,
    time::Duration,
};

pub struct OutlinePane {
    pub root: gtk::Box,
    count: gtk::Label,
    viewport: gtk::Viewport,
    footer: gtk::Label,
    indent: i32,
    delay: Duration,
    timer: RefCell<Option<glib::SourceId>>,
    running: Cell<bool>,
    active: RefCell<Option<Rc<Revision>>>,
}

// Only the front revision has a lasting strong reference. A tab change or edit
// invalidates both the outstanding read and any old button callbacks, even on A → B → A.
struct Revision {
    id: DocumentId,
    view: glib::WeakRef<View>,
    line: Cell<NonZeroU32>,
    rows: RefCell<Option<Rows>>,
}

struct Rows {
    headings: Vec<Heading>,
    buttons: BTreeMap<NonZeroU32, gtk::Button>,
    selected: Option<NonZeroU32>,
}

impl OutlinePane {
    pub fn new(tokens: &Tokens) -> Result<Rc<Self>, String> {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let caption = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        caption.add_css_class("outline-caption");
        let title = gtk::Label::new(Some("OUTLINE"));
        let count = gtk::Label::builder().hexpand(true).xalign(1.0).build();
        caption.append(&title);
        caption.append(&count);
        let viewport = gtk::Viewport::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
        let scroll = gtk::ScrolledWindow::builder()
            .child(&viewport)
            .vexpand(true)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .build();
        let footer = gtk::Label::builder().xalign(0.0).visible(false).build();
        footer.add_css_class("outline-footer");
        root.append(&caption);
        root.append(&scroll);
        root.append(&footer);
        Ok(Rc::new(Self {
            root,
            count,
            viewport,
            footer,
            indent: tokens.space("4").ok_or("missing outline indent")? as i32,
            delay: tokens.duration("fast").ok_or("missing outline delay")?,
            timer: RefCell::default(),
            running: Cell::default(),
            active: RefCell::default(),
        }))
    }

    pub fn clear(&self) {
        self.cancel_timer();
        self.active.take();
        self.viewport.set_child(gtk::Widget::NONE);
        self.count.set_label("");
        self.footer.set_visible(false);
    }

    pub fn show(self: &Rc<Self>, id: DocumentId, view: &View, line: NonZeroU32) {
        if self.active.borrow().as_ref().is_none_or(|r| r.id != id) {
            self.clear();
        } else {
            // Avoid flashing an empty sidebar while typing. Old rows can no longer navigate.
            self.cancel_timer();
            self.viewport.set_sensitive(false);
        }
        let revision = Rc::new(Revision {
            id,
            view: view.downgrade(),
            line: Cell::new(line),
            rows: RefCell::default(),
        });
        self.active.replace(Some(revision));
        self.schedule();
    }

    pub fn changed(self: &Rc<Self>, id: DocumentId) {
        let active = self.active.borrow().clone();
        if let Some(revision) = active.filter(|r| r.id == id)
            && let Some(view) = revision.view.upgrade()
        {
            self.show(id, &view, revision.line.get());
        }
    }

    fn cancel_timer(&self) {
        if let Some(timer) = self.timer.take() {
            timer.remove();
        }
    }

    fn schedule(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        let timer = glib::timeout_add_local(self.delay, move || {
            let Some(pane) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            // Never queue text copies behind an unfinished scan.
            if pane.running.get() {
                return glib::ControlFlow::Continue;
            }
            pane.timer.take();
            if let Some(active) = pane.active.borrow().as_ref()
                && let Some(view) = active.view.upgrade()
            {
                let buffer = view.buffer();
                let text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), true);
                pane.running.set(true);
                let revision = Rc::downgrade(active);
                let weak = weak.clone();
                glib::spawn_future_local(async move {
                    let result = gio::spawn_blocking(move || Outline::from_markdown(&text)).await;
                    let Some(pane) = weak.upgrade() else { return };
                    pane.running.set(false);
                    let Some(revision) = revision.upgrade() else {
                        return;
                    };
                    match result {
                        Ok(Ok(outline)) => pane.install(&revision, outline),
                        _ => {
                            pane.clear();
                            pane.count.set_label("Outline unavailable");
                        }
                    }
                });
            }
            glib::ControlFlow::Break
        });
        self.timer.replace(Some(timer));
    }

    fn install(&self, revision: &Rc<Revision>, outline: Outline) {
        let weak = Rc::downgrade(revision);
        let kit = widgets::sidebar(
            &outline.sidebar,
            move |row| {
                let Some(view) = weak.upgrade().and_then(|r| r.view.upgrade()) else {
                    return;
                };
                let Ok(line) = row.as_str().parse::<NonZeroU32>() else {
                    return;
                };
                let Ok(index) = i32::try_from(line.get() - 1) else {
                    return;
                };
                let buffer = view.buffer();
                if let Some(at) = buffer.iter_at_line(index) {
                    buffer.place_cursor(&at);
                    view.scroll_mark_onscreen(&buffer.get_insert());
                    view.grab_focus();
                }
            },
            |_| {},
        );
        // A kit section without caption, brand or trailing actions is one button per row.
        let mut buttons = BTreeMap::new();
        let mut next = kit.first_child();
        for heading in &outline.headings {
            let Some(button) = next.and_downcast::<gtk::Button>() else {
                break;
            };
            next = button.next_sibling();
            if let Some(content) = button.child().and_downcast::<gtk::Box>() {
                let hashes = "#".repeat(usize::from(heading.level.get()));
                let marker = gtk::Label::new(Some(&hashes));
                marker.add_css_class("outline-marker");
                content.prepend(&marker);
                let depth = i32::from(heading.level.get()) - 1;
                content.set_margin_start(depth * self.indent);
                if depth == 0 {
                    content.add_css_class("outline-title");
                }
            }
            buttons.insert(heading.line, button);
        }
        self.viewport.set_child(Some(&kit));
        self.viewport.set_sensitive(true);
        self.count.set_label(outline.caption.as_str());
        self.footer.set_label(outline.footer.as_str());
        self.footer.set_visible(true);
        revision.rows.replace(Some(Rows {
            headings: outline.headings,
            buttons,
            selected: None,
        }));
        self.follow(revision.line.get());
    }

    pub fn follow(&self, line: NonZeroU32) {
        let active = self.active.borrow();
        let Some(revision) = active.as_ref() else {
            return;
        };
        revision.line.set(line);
        let mut rendered = revision.rows.borrow_mut();
        let Some(rows) = rendered.as_mut() else {
            return;
        };
        let selected = current_heading(&rows.headings, line).map(|h| h.line);
        if rows.selected == selected {
            return;
        }
        if let Some(old) = rows.selected.and_then(|n| rows.buttons.get(&n)) {
            old.remove_css_class("on");
            old.update_state(&[gtk::accessible::State::Selected(Some(false))]);
        }
        rows.selected = selected;
        if let Some(button) = selected.and_then(|n| rows.buttons.get(&n)) {
            button.add_css_class("on");
            button.update_state(&[gtk::accessible::State::Selected(Some(true))]);
            let viewport = self.viewport.downgrade();
            button.add_tick_callback(move |row, _| {
                if let Some(viewport) = viewport.upgrade()
                    && row.has_css_class("on")
                {
                    if row.height() == 0 {
                        return glib::ControlFlow::Continue;
                    }
                    viewport.scroll_to(row, None);
                }
                glib::ControlFlow::Break
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alder_editor_model::{WindowView, fixtures, view};

    #[test]
    #[ignore = "requires a disposable GTK display"]
    fn live_rows_follow_only_the_latest_revision_of_the_front_buffer() {
        gtk::test_synced(|| {
            sourceview5::init();
            let tokens = Tokens::load().unwrap();
            let pane = OutlinePane::new(&tokens).unwrap();
            let (state, note) = fixtures::lisbon().unwrap();
            let WindowView::Documents { tabs, strip } = view(&state).unwrap() else {
                panic!("no tabs")
            };
            let groceries = tabs
                .iter()
                .find(|t| t.name.as_str() == "Groceries.md")
                .unwrap()
                .id;
            let first = View::new();
            let buffer = first.buffer();
            buffer.set_text(fixtures::LISBON_TEXT);
            let second = View::new();
            second.buffer().set_text("preface\n# Other");
            let context = glib::MainContext::default();
            let wait = |done: &dyn Fn() -> bool| {
                let deadline = std::time::Instant::now() + tokens.duration("toast-life").unwrap();
                while !done() {
                    assert!(
                        std::time::Instant::now() < deadline,
                        "outline did not settle"
                    );
                    context.iteration(false);
                    std::thread::yield_now();
                }
            };
            let settled = || !pane.running.get() && pane.timer.borrow().is_none();
            pane.show(note, &first, strip.caret.line);
            wait(&settled);
            assert_eq!(pane.count.text(), "5 headings");
            let button = |line| {
                pane.active
                    .borrow()
                    .as_ref()
                    .unwrap()
                    .rows
                    .borrow()
                    .as_ref()
                    .unwrap()
                    .buttons
                    .get(&NonZeroU32::new(line).unwrap())
                    .unwrap()
                    .clone()
            };
            assert!(button(17).has_css_class("on"));
            let old = button(6);
            old.emit_clicked();
            assert_eq!(buffer.iter_at_mark(&buffer.get_insert()).line(), 5);
            assert!(!buffer.can_undo());
            pane.follow(NonZeroU32::new(6).unwrap());
            assert!(old.has_css_class("on"));
            assert!(!button(17).has_css_class("on"));
            pane.changed(groceries);
            assert!(settled());

            buffer.insert_at_cursor("line\n");
            pane.changed(note);
            old.emit_clicked();
            assert_eq!(buffer.iter_at_mark(&buffer.get_insert()).line(), 6);
            wait(&|| pane.running.get());
            // Discard a scan already in flight, even when the same id comes back.
            let stale = Rc::downgrade(pane.active.borrow().as_ref().unwrap());
            pane.show(groceries, &second, NonZeroU32::MIN);
            buffer.undo();
            pane.show(note, &first, strip.caret.line);
            assert!(stale.upgrade().is_none());
            wait(&settled);
            assert!(button(6).is_sensitive());
            assert_eq!(pane.footer.text(), "169 words · 1 min read");
            pane.show(groceries, &second, NonZeroU32::MIN);
            assert!(pane.viewport.child().is_none());
            wait(&settled);
            assert_eq!(pane.count.text(), "1 heading");
            assert!(!button(2).has_css_class("on"));
            button(2).emit_clicked();
            assert_eq!(second.buffer().cursor_position(), 8);
            assert_eq!(buffer.iter_at_mark(&buffer.get_insert()).line(), 5);
            pane.changed(groceries);
            pane.clear();
            assert!(settled());
            assert!(pane.viewport.child().is_none());
        });
    }
}
