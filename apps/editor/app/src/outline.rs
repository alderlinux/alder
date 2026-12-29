//! Outline and preview share one debounced snapshot of the front buffer.
use crate::preview::{Page, Preview};
use alder_editor_model::{Caret, DocumentId, Language, Outline, Strip};
use alder_tokens::Tokens;
use alder_ui::widgets;
use libadwaita::{glib, gtk, prelude::*};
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
    pub preview: Preview,
    pub guides: gtk::DrawingArea,
    count: gtk::Label,
    pub words: gtk::Label,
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
    strip: Strip,
    caret: Cell<Caret>,
    rows: RefCell<Option<Rows>>,
}

struct Rows {
    preview: Option<Rc<Page>>,
    outline: Outline,
    buttons: BTreeMap<Caret, gtk::Button>,
    selected: Option<Caret>,
}

pub(super) fn jump(view: &View, at: Caret) -> Option<()> {
    let offset = |value: NonZeroU32| i32::try_from(value.get().saturating_sub(1)).ok();
    let buffer = view.buffer();
    let iter = buffer.iter_at_line_offset(offset(at.line)?, offset(at.column)?)?;
    buffer.place_cursor(&iter);
    view.scroll_mark_onscreen(&buffer.get_insert());
    view.grab_focus();
    Some(())
}

impl OutlinePane {
    pub fn new(tokens: &Tokens) -> Result<Rc<Self>, String> {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let caption = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        caption.add_css_class("outline-caption");
        let title = gtk::Label::new(Some("OUTLINE"));
        let count = gtk::Label::builder()
            .hexpand(true)
            .xalign(1.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build();
        caption.append(&title);
        caption.append(&count);
        let viewport = gtk::Viewport::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
        let scroll = gtk::ScrolledWindow::builder()
            .child(&viewport)
            .vexpand(true)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .build();
        let footer = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .visible(false)
            .build();
        footer.add_css_class("outline-footer");
        root.append(&caption);
        root.append(&scroll);
        root.append(&footer);
        let pane = Rc::new(Self {
            preview: Preview::new(tokens),
            guides: gtk::DrawingArea::builder()
                .can_target(false)
                .focusable(false)
                .build(),
            root,
            count,
            words: gtk::Label::new(Some("…")),
            viewport,
            footer,
            indent: tokens.space("4").ok_or("missing outline indent")? as i32,
            delay: tokens.duration("fast").ok_or("missing outline delay")?,
            timer: RefCell::default(),
            running: Cell::default(),
            active: RefCell::default(),
        });
        let weak = Rc::downgrade(&pane);
        pane.preview.toggle.connect_toggled(move |_| {
            if let Some(pane) = weak.upgrade() {
                pane.refresh();
            }
        });
        let weak = Rc::downgrade(&pane);
        let tokens = tokens.clone();
        pane.guides.set_draw_func(move |_, context, _, _| {
            let Some(pane) = weak.upgrade() else { return };
            let active = pane.active.borrow();
            let Some(revision) = active.as_ref() else {
                return;
            };
            let Some(view) = revision.view.upgrade() else {
                return;
            };
            let rows = revision.rows.borrow();
            let range = rows
                .as_ref()
                .and_then(|r| r.outline.current_symbol(revision.caret.get()))
                .map(|s| &s.range);
            if let Err(error) =
                crate::guides::draw(&view, revision.strip.language, range, &tokens, context)
            {
                tracing::warn!(%error, "cannot draw indentation");
            }
        });
        let settings = pane.root.settings();
        let scheme = |root: &gtk::Box, settings: &gtk::Settings| {
            if settings.is_gtk_application_prefer_dark_theme() {
                root.add_css_class("dark");
            } else {
                root.remove_css_class("dark");
            }
        };
        scheme(&pane.root, &settings);
        let weak = Rc::downgrade(&pane);
        let changed = settings.connect_gtk_application_prefer_dark_theme_notify(move |settings| {
            if let Some(pane) = weak.upgrade() {
                scheme(&pane.root, settings);
                pane.guides.queue_draw();
                if pane.preview.toggle.is_sensitive() && pane.preview.toggle.is_active() {
                    pane.refresh();
                }
            }
        });
        pane.root
            .add_weak_ref_notify_local(move || settings.disconnect(changed));
        Ok(pane)
    }

    /// Never return rows left visible while an obsolete revision is being replaced.
    pub fn with_current<T>(&self, read: impl FnOnce(Option<&Outline>, bool) -> T) -> T {
        let active = self.active.borrow();
        let Some(revision) = active.as_ref() else {
            return read(None, false);
        };
        let rows = revision.rows.borrow();
        read(rows.as_ref().map(|r| &r.outline), rows.is_none())
    }

    pub fn clear(&self) {
        self.cancel_timer();
        self.active.take();
        self.guides.queue_draw();
        self.preview.available(false);
        self.viewport.set_child(gtk::Widget::NONE);
        self.count.set_label("");
        self.words.set_label("…");
        self.footer.set_visible(false);
    }

    pub fn show(self: &Rc<Self>, id: DocumentId, view: &View, strip: &Strip) {
        if self
            .active
            .borrow()
            .as_ref()
            .is_none_or(|r| r.id != id || r.strip.language != strip.language)
        {
            self.clear();
        } else {
            // Avoid flashing an empty sidebar while typing. Old rows can no longer navigate.
            self.cancel_timer();
            self.viewport.set_sensitive(false);
        }
        self.preview.available(strip.language == Language::Markdown);
        let revision = Rc::new(Revision {
            id,
            view: view.downgrade(),
            strip: strip.clone(),
            caret: Cell::new(strip.caret),
            rows: RefCell::default(),
        });
        self.active.replace(Some(revision));
        self.guides.queue_draw();
        self.schedule();
    }

    pub fn changed(self: &Rc<Self>, id: DocumentId) {
        if self.active.borrow().as_ref().is_some_and(|r| r.id == id) {
            self.refresh();
        }
    }

    fn refresh(self: &Rc<Self>) {
        let active = self.active.borrow().clone();
        if let Some(revision) = active
            && let Some(view) = revision.view.upgrade()
        {
            let mut strip = revision.strip.clone();
            strip.caret = revision.caret.get();
            self.show(revision.id, &view, &strip);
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
            let active = pane.active.borrow().clone();
            if let Some(active) = active
                && let Some(view) = active.view.upgrade()
            {
                let buffer = view.buffer();
                let text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), true);
                pane.running.set(true);
                let revision = Rc::downgrade(&active);
                let weak = weak.clone();
                let preview =
                    active.strip.language == Language::Markdown && pane.preview.toggle.is_active();
                let strip = active.strip.clone();
                alder_ui::tasks::spawn_local(async move {
                    let result = alder_ui::tasks::spawn_blocking(move || {
                        let outline = Outline::for_strip(&text, &strip);
                        let blocks = preview.then(|| alder_editor_model::preview::parse(&text));
                        (outline, blocks)
                    })
                    .await;
                    let Some(pane) = weak.upgrade() else { return };
                    pane.running.set(false);
                    let Some(revision) = revision.upgrade() else {
                        return;
                    };
                    match result {
                        Ok((Ok(outline), blocks)) => {
                            let preview = blocks.map(|blocks| pane.preview.install(blocks));
                            pane.install(&revision, outline, preview);
                        }
                        Ok((Err(_), _)) | Err(_) => {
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

    fn install(&self, revision: &Rc<Revision>, outline: Outline, preview: Option<Page>) {
        let weak = Rc::downgrade(revision);
        let kit = widgets::sidebar(
            &outline.sidebar,
            move |row| {
                let Some(view) = weak.upgrade().and_then(|r| r.view.upgrade()) else {
                    return;
                };
                let (line, column) = row.as_str().split_once(':').unwrap_or((row.as_str(), "1"));
                if let (Ok(line), Ok(column)) = (line.parse(), column.parse()) {
                    jump(&view, Caret { line, column });
                }
            },
            |_| {},
        );
        // A kit section without caption, brand or trailing actions is one button per row.
        let mut buttons = BTreeMap::new();
        let mut next = kit.first_child();
        let headings = outline.headings.iter().map(|h| {
            (
                Caret {
                    line: h.line,
                    column: NonZeroU32::MIN,
                },
                "#".repeat(usize::from(h.level.get())),
                i32::from(h.level.get()) - 1,
                None,
            )
        });
        let symbols = outline.symbols.iter().map(|s| {
            let class = match s.kind {
                "struct" | "enum" | "trait" | "[]" | "[[]]" => "symbol-type",
                "test" => "symbol-test",
                _ => "symbol-keyword",
            };
            (
                s.range.start,
                s.kind.to_owned(),
                i32::from(s.nested),
                Some(class),
            )
        });
        for (at, text, depth, class) in headings.chain(symbols) {
            let Some(button) = next.and_downcast::<gtk::Button>() else {
                break;
            };
            next = button.next_sibling();
            if let Some(content) = button.child().and_downcast::<gtk::Box>() {
                let marker = gtk::Label::new(Some(&text));
                marker.add_css_class("outline-marker");
                content.prepend(&marker);
                content.set_margin_start(depth * self.indent);
                if let Some(class) = class {
                    marker.add_css_class("symbol");
                    marker.set_valign(gtk::Align::Center);
                    marker.add_css_class(class);
                } else if depth == 0 {
                    content.add_css_class("outline-title");
                }
            }
            buttons.insert(at, button);
        }
        self.viewport.set_child(Some(&kit));
        self.viewport.set_sensitive(true);
        let words = outline.words;
        self.words.set_label(&format!(
            "{words} word{}",
            if words == 1 { "" } else { "s" }
        ));
        self.count.set_label(outline.caption.as_str());
        self.footer.set_label(outline.footer.as_str());
        self.footer.set_visible(!outline.footer.as_str().is_empty());
        revision.rows.replace(Some(Rows {
            preview: preview.map(Rc::new),
            outline,
            buttons,
            selected: None,
        }));
        self.follow(revision.caret.get());
    }

    pub fn follow(&self, caret: Caret) {
        let Some(revision) = self.active.borrow().clone() else {
            return;
        };
        revision.caret.set(caret);
        let (preview, changed) = {
            let mut rendered = revision.rows.borrow_mut();
            let Some(rows) = rendered.as_mut() else {
                return;
            };
            let preview = rows.preview.clone();
            let selected = rows.outline.current(caret);
            let changed = if rows.selected == selected {
                None
            } else {
                let old = rows.selected.and_then(|n| rows.buttons.get(&n).cloned());
                rows.selected = selected;
                let next = selected.and_then(|n| rows.buttons.get(&n).cloned());
                Some((old, next))
            };
            (preview, changed)
        };
        if let Some(page) = &preview {
            page.follow(caret.line);
        }
        let Some((old, button)) = changed else {
            return;
        };
        if let Some(old) = old {
            old.remove_css_class("on");
            old.update_state(&[gtk::accessible::State::Selected(Some(false))]);
        }
        self.guides.queue_draw();
        if let Some(button) = button {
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
            let WindowView::Documents { tabs, strip, .. } = view(&state).unwrap() else {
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
            pane.show(note, &first, &strip);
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
                    .get(&Caret {
                        line: NonZeroU32::new(line).unwrap(),
                        ..Caret::default()
                    })
                    .unwrap()
                    .clone()
            };
            assert!(button(17).has_css_class("on"));
            assert!(pane.preview.root.is_visible());
            assert!(pane.preview.toggle.is_sensitive());
            let lisbon = pane.preview.root.child().unwrap();
            let old = button(6);
            old.emit_clicked();
            assert_eq!(buffer.iter_at_mark(&buffer.get_insert()).line(), 5);
            assert!(!buffer.can_undo());
            pane.follow(Caret {
                line: NonZeroU32::new(6).unwrap(),
                ..Caret::default()
            });
            assert!(old.has_css_class("on"));
            assert!(!button(17).has_css_class("on"));
            pane.changed(groceries);
            assert!(settled());
            assert_eq!(pane.preview.root.child(), Some(lisbon));

            buffer.insert_at_cursor("line\n");
            pane.changed(note);
            old.emit_clicked();
            assert_eq!(buffer.iter_at_mark(&buffer.get_insert()).line(), 6);
            wait(&|| pane.running.get());
            // Discard a scan already in flight, even when the same id comes back.
            let stale = Rc::downgrade(pane.active.borrow().as_ref().unwrap());
            pane.show(
                groceries,
                &second,
                &Strip {
                    caret: Caret::default(),
                    ..strip.clone()
                },
            );
            assert!(pane.preview.root.child().is_none());
            buffer.undo();
            pane.show(note, &first, &strip);
            assert!(stale.upgrade().is_none());
            wait(&settled);
            assert!(button(6).is_sensitive());
            assert_eq!(pane.words.text(), "169 words");
            assert_eq!(
                pane.footer.text(),
                "169 words · 1 min read\nSaved as you type"
            );
            pane.show(
                groceries,
                &second,
                &Strip {
                    caret: Caret::default(),
                    ..strip.clone()
                },
            );
            assert!(pane.viewport.child().is_none());
            wait(&settled);
            assert_eq!(pane.count.text(), "1 heading");
            assert!(!button(2).has_css_class("on"));
            button(2).emit_clicked();
            assert_eq!(second.buffer().cursor_position(), 8);
            assert_eq!(buffer.iter_at_mark(&buffer.get_insert()).line(), 5);
            pane.changed(groceries);
            wait(&|| pane.running.get());
            pane.preview.toggle.set_active(false);
            assert!(!pane.preview.root.is_visible());
            pane.show(note, &first, &strip);
            wait(&settled);
            assert!(pane.preview.root.child().is_none());
            assert!(!pane.preview.toggle.is_active());
            assert_eq!(pane.count.text(), "5 headings");
            pane.preview.toggle.set_active(true);
            pane.preview.toggle.set_active(false);
            pane.preview.toggle.set_active(true);
            wait(&settled);
            assert!(pane.preview.root.child().is_some());
            assert!(!buffer.can_undo());
            pane.changed(note);
            wait(&|| pane.running.get());
            let (rust, id) = fixtures::rust_code().unwrap();
            let WindowView::Documents { strip: code, .. } = view(&rust).unwrap() else {
                panic!("no code")
            };
            let source = View::new();
            source.buffer().set_text(fixtures::RUST_CODE_TEXT);
            pane.show(id, &source, &code);
            wait(&settled);
            assert!(!pane.preview.root.is_visible());
            assert!(!pane.preview.toggle.is_sensitive());
            assert!(pane.preview.toggle.is_active());
            assert_eq!(pane.count.text(), "model.rs");
            let active = pane.active.borrow().clone().unwrap();
            let start = Caret {
                line: NonZeroU32::new(15).unwrap(),
                column: NonZeroU32::new(5).unwrap(),
            };
            let apply = active.rows.borrow().as_ref().unwrap().buttons[&start].clone();
            assert!(apply.has_css_class("on"));
            drop(active);
            apply.emit_clicked();
            assert_eq!(
                source
                    .buffer()
                    .iter_at_mark(&source.buffer().get_insert())
                    .line(),
                14
            );
            pane.changed(id);
            wait(&|| pane.running.get());
            pane.show(note, &first, &strip);
            wait(&settled);
            assert!(pane.preview.root.is_visible() && pane.preview.root.child().is_some());
            assert_eq!(pane.count.text(), "5 headings");
            pane.changed(note);
            pane.clear();
            assert!(!pane.preview.root.is_visible());
            assert!(!pane.preview.toggle.is_sensitive());
            assert!(settled());
            assert!(pane.viewport.child().is_none());
        });
    }
}
