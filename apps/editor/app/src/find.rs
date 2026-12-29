//! One native search of the front buffer. Only the two entries and option buttons
//! survive a tab change. No search terms or native errors leave the window.
use crate::chrome;
use alder_theme_bridges::{css, mix};
use alder_tokens::Tokens;
use libadwaita::{
    glib,
    gtk::{
        self, Align,
        Orientation::{Horizontal, Vertical},
        gdk,
    },
    prelude::*,
};
use sourceview5::{Buffer, SearchContext, SearchSettings, View};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

pub struct Find {
    pub panel: gtk::Box,
    pub toggle: gtk::ToggleButton,
    pub outline: gtk::DrawingArea,
    query: gtk::Entry,
    replacement: gtk::Entry,
    case: gtk::ToggleButton,
    regex: gtk::ToggleButton,
    word: gtk::ToggleButton,
    count: gtk::Label,
    previous: gtk::Button,
    next: gtk::Button,
    replace: gtk::Button,
    all: gtk::Button,
    front: glib::WeakRef<View>,
    active: RefCell<Option<Rc<Search>>>,
    tokens: Tokens,
}

/// Offsets are valid only until the next buffer change. Never keep GTK iterators
/// across an edit. Pending idle notifications hold only a weak search reference.
struct Search {
    context: SearchContext,
    // GtkSourceSearchContext keeps only a weak reference to its buffer.
    buffer: Buffer,
    tag: gtk::TextTag,
    current: Cell<Option<(i32, i32)>>,
    select: Cell<bool>,
    queued: Cell<bool>,
}

impl Search {
    fn range(&self) -> Option<(gtk::TextIter, gtk::TextIter)> {
        let (start, end) = self.current.get()?;
        let buffer = &self.buffer;
        Some((buffer.iter_at_offset(start), buffer.iter_at_offset(end)))
    }

    fn clear(&self) {
        if self.current.take().is_some() {
            let buffer = &self.buffer;
            buffer.remove_tag(&self.tag, &buffer.start_iter(), &buffer.end_iter());
        }
    }

    fn style(&self, tokens: &Tokens, dark: bool) {
        let palette = if dark { &tokens.dark } else { &tokens.light };
        let background = tokens.syntax.palette(dark).get("background");
        // Ordinary matches use the shared scheme's search-match. Only the current
        // one gets 17f's .hit.now mix and the separate outline.
        self.tag
            .set_background(Some(&css(mix(background, palette.get("accent"), 300))));
        self.tag.set_foreground(Some(&css(palette.get("ink"))));
    }
}

impl Drop for Search {
    fn drop(&mut self) {
        self.context.set_highlight(false);
        self.buffer.tag_table().remove(&self.tag);
    }
}

fn field(name: &str, icon: &str) -> (gtk::Box, gtk::Entry) {
    let row = gtk::Box::new(Horizontal, 0);
    row.add_css_class("find-field");
    row.set_hexpand(true);
    row.append(&chrome::image(icon));
    let entry = gtk::Entry::builder()
        .hexpand(true)
        .has_frame(false)
        .width_chars(1)
        .placeholder_text(name)
        .build();
    entry.update_property(&[gtk::accessible::Property::Label(name)]);
    row.append(&entry);
    (row, entry)
}

fn option(label: &str, name: &str) -> gtk::ToggleButton {
    let button = gtk::ToggleButton::builder()
        .label(label)
        .tooltip_text(name)
        .valign(Align::Center)
        .has_frame(false)
        .build();
    button.update_property(&[gtk::accessible::Property::Label(name)]);
    button
}

impl Find {
    pub fn new(tokens: &Tokens) -> Rc<Self> {
        let toggle = gtk::ToggleButton::builder()
            .has_frame(false)
            .valign(Align::Center)
            .child(&chrome::image("search"))
            .tooltip_text("Find (Ctrl+F)")
            .sensitive(false)
            .build();
        toggle.add_css_class("alder-tool");
        toggle.update_property(&[gtk::accessible::Property::Label("Find and replace")]);
        let panel = gtk::Box::builder()
            .orientation(Vertical)
            .halign(Align::End)
            .valign(Align::Start)
            .visible(false)
            .build();
        panel.add_css_class("editor-find");
        let first = gtk::Box::new(Horizontal, 0);
        let (input, query) = field("Find", "search");
        let count = gtk::Label::new(None);
        count.add_css_class("find-count");
        count.set_accessible_role(gtk::AccessibleRole::Status);
        input.append(&count);
        let case = option("Aa", "Match case");
        let regex = option(".*", "Regular expression");
        let word = option("ab", "Whole word");
        for button in [&case, &regex, &word] {
            input.append(button);
        }
        first.append(&input);
        let previous = chrome::button("chevron-up", "Previous match (Shift+Enter)");
        let next = chrome::button("chevron-down", "Next match (Enter)");
        let close = chrome::button("x", "Close find (Escape)");
        for button in [&previous, &next, &close] {
            first.append(button);
        }
        let second = gtk::Box::new(Horizontal, 0);
        let (input, replacement) = field("Replace with", "pen-line");
        second.append(&input);
        let replace = gtk::Button::with_label("Replace");
        let all = gtk::Button::with_label("All");
        all.set_tooltip_text(Some("Replace all matches"));
        all.update_property(&[gtk::accessible::Property::Label("Replace all matches")]);
        second.append(&replace);
        second.append(&all);
        panel.append(&first);
        panel.append(&second);
        let find = Rc::new(Self {
            panel,
            toggle,
            outline: gtk::DrawingArea::builder()
                .can_target(false)
                .focusable(false)
                .build(),
            query,
            replacement,
            case,
            regex,
            word,
            count,
            previous,
            next,
            replace,
            all,
            front: glib::WeakRef::new(),
            active: RefCell::default(),
            tokens: tokens.clone(),
        });
        find.connect(&close);
        find.status("", 0, false);
        find
    }

    fn connect(self: &Rc<Self>, close: &gtk::Button) {
        let weak = Rc::downgrade(self);
        self.toggle.connect_toggled(move |toggle| {
            let Some(find) = weak.upgrade() else { return };
            find.panel.set_visible(toggle.is_active());
            if toggle.is_active() {
                toggle.add_css_class("on");
                find.restart();
                find.query.grab_focus();
            } else {
                toggle.remove_css_class("on");
                find.reset();
                if let Some(view) = find.front.upgrade() {
                    view.grab_focus();
                }
            }
        });
        let weak = Rc::downgrade(self);
        self.query.connect_changed(move |_| {
            if let Some(find) = weak.upgrade() {
                find.restart();
            }
        });
        for toggle in [&self.case, &self.regex, &self.word] {
            let weak = Rc::downgrade(self);
            toggle.connect_toggled(move |_| {
                if let Some(find) = weak.upgrade() {
                    find.restart();
                }
            });
        }
        let weak = Rc::downgrade(self);
        self.query.connect_activate(move |_| {
            if let Some(find) = weak.upgrade() {
                find.navigate(false);
            }
        });
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, mods| {
            if matches!(key, gdk::Key::Return | gdk::Key::KP_Enter)
                && mods.contains(gdk::ModifierType::SHIFT_MASK)
                && let Some(find) = weak.upgrade()
            {
                find.navigate(true);
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        self.query.add_controller(keys);
        let weak = Rc::downgrade(self);
        self.replacement.connect_changed(move |_| {
            // A replacement error belongs to the previous input, not the query.
            // Restore the native count without restarting or moving the match.
            let Some(find) = weak.upgrade() else { return };
            let search = find.active.borrow().clone();
            if let Some(search) = search
                && !search.queued.get()
                && search.context.occurrences_count() > 0
            {
                find.update_count(&search);
            }
        });
        let weak = Rc::downgrade(self);
        self.replacement.connect_activate(move |_| {
            if let Some(find) = weak.upgrade() {
                find.replace(false);
            }
        });
        let weak = Rc::downgrade(self);
        close.connect_clicked(move |_| {
            if let Some(find) = weak.upgrade() {
                find.toggle.set_active(false);
            }
        });
        for (button, back) in [(&self.previous, true), (&self.next, false)] {
            let weak = Rc::downgrade(self);
            button.connect_clicked(move |_| {
                if let Some(find) = weak.upgrade() {
                    find.navigate(back);
                }
            });
        }
        for (button, all) in [(&self.replace, false), (&self.all, true)] {
            let weak = Rc::downgrade(self);
            button.connect_clicked(move |_| {
                if let Some(find) = weak.upgrade() {
                    find.replace(all);
                }
            });
        }
        let weak = Rc::downgrade(self);
        self.outline.set_draw_func(move |_, context, _, _| {
            if let Some(find) = weak.upgrade() {
                find.draw(context);
            }
        });
        let weak = Rc::downgrade(self);
        let settings = self.panel.settings();
        let changed = settings.connect_gtk_application_prefer_dark_theme_notify(move |settings| {
            let Some(find) = weak.upgrade() else { return };
            let search = find.active.borrow().clone();
            if let Some(search) = search {
                search.style(
                    &find.tokens,
                    settings.is_gtk_application_prefer_dark_theme(),
                );
                find.outline.queue_draw();
            }
        });
        self.panel
            .add_weak_ref_notify_local(move || settings.disconnect(changed));
    }

    // Keep the query and match position, but never let a pending scan move the
    // caret in focus mode. Normal edit/caret notifications invalidate stale hits.
    pub fn suspend(&self, suspended: bool) {
        self.panel
            .set_visible(!suspended && self.toggle.is_active());
        self.outline.set_visible(!suspended);
        let search = self.active.borrow().clone();
        if let Some(search) = search {
            search.select.set(false);
            search.context.set_highlight(!suspended);
            if let Some((start, end)) = search.range() {
                if suspended {
                    search.buffer.remove_tag(&search.tag, &start, &end);
                } else {
                    search.buffer.apply_tag(&search.tag, &start, &end);
                }
            }
        }
    }

    pub fn open(&self, replace: bool) {
        if self.front.upgrade().is_none() {
            return;
        }
        self.toggle.set_active(true);
        let entry = if replace {
            &self.replacement
        } else {
            &self.query
        };
        entry.grab_focus();
        entry.select_region(0, -1);
    }

    #[cfg(feature = "fixture")]
    pub fn seed(&self, fixture: alder_editor_model::fixtures::Find) {
        self.case.set_active(fixture.case_sensitive);
        self.query.set_text(fixture.query);
        self.replacement.set_text(fixture.replacement);
        self.open(false);
        self.query.set_position(-1);
    }

    pub fn front(&self, view: Option<&View>) {
        if view.is_none() || self.front.upgrade().as_ref() != view {
            self.toggle.set_active(false);
            self.front.set(view);
        }
        self.toggle.set_sensitive(view.is_some());
    }

    pub fn watch(self: &Rc<Self>, view: &View, scroll: &gtk::ScrolledWindow) {
        crate::guides::watch_scroll(scroll, &self.outline);
        let weak = Rc::downgrade(self);
        view.buffer().connect_changed(move |buffer| {
            let Some(find) = weak.upgrade() else { return };
            let search = find.active.borrow().clone();
            if let Some(search) = search
                && search.buffer.upcast_ref::<gtk::TextBuffer>() == buffer
            {
                search.select.set(false);
                search.clear();
                find.queue(&search);
            }
        });
        let weak = Rc::downgrade(self);
        view.buffer().connect_cursor_position_notify(move |buffer| {
            let Some(find) = weak.upgrade() else { return };
            let search = find.active.borrow().clone();
            if let Some(search) = search
                && search.buffer.upcast_ref::<gtk::TextBuffer>() == buffer
                && search
                    .current
                    .get()
                    .is_some_and(|(start, _)| start != buffer.cursor_position())
            {
                search.clear();
                find.queue(&search);
            }
        });
    }

    fn reset(&self) {
        self.active.take();
        self.status("", 0, false);
        self.outline.queue_draw();
    }

    fn restart(self: &Rc<Self>) {
        self.reset();
        let text = self.query.text();
        if !self.toggle.is_active() || text.is_empty() {
            return;
        }
        let Some(buffer) = self
            .front
            .upgrade()
            .and_then(|v| v.buffer().downcast::<Buffer>().ok())
        else {
            return;
        };
        let settings = SearchSettings::builder()
            .wrap_around(true)
            .case_sensitive(self.case.is_active())
            .regex_enabled(self.regex.is_active())
            .at_word_boundaries(self.word.is_active())
            .search_text(text)
            .build();
        let context = SearchContext::new(&buffer, Some(&settings));
        let tag = gtk::TextTag::new(None);
        buffer.tag_table().add(&tag);
        let search = Rc::new(Search {
            context,
            buffer,
            tag,
            current: Cell::new(None),
            select: Cell::new(true),
            queued: Cell::new(false),
        });
        search.style(
            &self.tokens,
            self.panel.settings().is_gtk_application_prefer_dark_theme(),
        );
        let weak = Rc::downgrade(self);
        let active = Rc::downgrade(&search);
        let notify = move |_: &SearchContext| {
            if let (Some(find), Some(search)) = (weak.upgrade(), active.upgrade()) {
                find.queue(&search);
            }
        };
        search
            .context
            .connect_occurrences_count_notify(notify.clone());
        search.context.connect_regex_error_notify(notify);
        self.active.replace(Some(search.clone()));
        self.queue(&search);
    }

    fn status(&self, text: &str, count: i32, current: bool) {
        self.count.set_label(text);
        self.previous.set_sensitive(count > 0);
        self.next.set_sensitive(count > 0);
        let editable = self.front.upgrade().is_some_and(|v| v.is_editable());
        self.replace.set_sensitive(editable && current);
        self.all.set_sensitive(editable && count > 0);
        self.all.set_label(&if count > 0 {
            format!("All {count}")
        } else {
            "All".into()
        });
    }

    /// Read only the latest native count, outside buffer edits. A query or tab change
    /// drops the search and cancels queued work without retaining its buffer.
    fn queue(self: &Rc<Self>, search: &Rc<Search>) {
        if search.queued.replace(true) {
            return;
        }
        self.status("…", 0, false);
        self.outline.queue_draw();
        let weak = Rc::downgrade(self);
        let active = Rc::downgrade(search);
        glib::idle_add_local_once(move || {
            let (Some(find), Some(search)) = (weak.upgrade(), active.upgrade()) else {
                return;
            };
            search.queued.set(false);
            if search.context.regex_error().is_some() {
                find.status("Invalid regex", 0, false);
                return;
            }
            let count = search.context.occurrences_count();
            if count < 0 {
                return;
            }
            if count == 0 {
                find.status("No matches", 0, false);
                return;
            }
            if search.select.replace(false) {
                find.navigate(false);
            } else {
                find.update_count(&search);
            }
        });
    }

    fn update_count(&self, search: &Search) {
        let count = search.context.occurrences_count();
        let position = search
            .range()
            .map_or(0, |(a, b)| search.context.occurrence_position(&a, &b));
        let label = if position > 0 {
            format!("{position} of {count}")
        } else if count == 1 {
            "1 match".into()
        } else {
            format!("{count} matches")
        };
        self.status(&label, count, position > 0);
    }

    fn navigate(&self, back: bool) {
        let Some(search) = self.active.borrow().clone() else {
            return;
        };
        if search.queued.get() || search.context.occurrences_count() <= 0 {
            return;
        }
        let Some(view) = self.front.upgrade() else {
            return;
        };
        let buffer = &search.buffer;
        let from = search.range().map_or_else(
            || buffer.iter_at_mark(&buffer.get_insert()),
            |(a, b)| if back { a } else { b },
        );
        let found = if back {
            search.context.backward(&from)
        } else {
            search.context.forward(&from)
        };
        let Some((mut start, end, _)) = found else {
            return;
        };
        search.clear();
        search.current.set(Some((start.offset(), end.offset())));
        search.tag.set_priority(buffer.tag_table().size() - 1);
        buffer.apply_tag(&search.tag, &start, &end);
        buffer.place_cursor(&start);
        view.scroll_to_iter(&mut start, 0.0, false, 0.0, 0.0);
        self.update_count(&search);
        self.outline.queue_draw();
    }

    fn replace(self: &Rc<Self>, all: bool) {
        let Some(search) = self.active.borrow().clone() else {
            return;
        };
        if search.queued.get()
            || search.context.regex_error().is_some()
            || search.context.occurrences_count() <= 0
            || !self.front.upgrade().is_some_and(|v| v.is_editable())
        {
            return;
        }
        let buffer = &search.buffer;
        let replacement = self.replacement.text();
        let result = if all {
            search.context.replace_all(&replacement).map(|_| ())
        } else {
            let Some((mut a, mut b)) = search.range() else {
                return;
            };
            if search.context.occurrence_position(&a, &b) <= 0 {
                return;
            }
            let end = buffer.create_mark(None, &b, false);
            let result = search.context.replace(&mut a, &mut b, &replacement);
            if result.is_ok() {
                buffer.place_cursor(&buffer.iter_at_mark(&end));
            }
            buffer.delete_mark(&end);
            result
        };
        if result.is_err() {
            self.count.set_label("Invalid replacement");
        } else {
            search.select.set(!all);
            self.queue(&search);
        }
    }

    fn draw(&self, context: &gtk::cairo::Context) {
        let Some((start, end)) = self.active.borrow().as_ref().and_then(|s| s.range()) else {
            return;
        };
        let Some(view) = self.front.upgrade() else {
            return;
        };
        let palette = if self.panel.settings().is_gtk_application_prefer_dark_theme() {
            &self.tokens.dark
        } else {
            &self.tokens.light
        };
        let colour = palette.get("accent");
        let unit = |v| f64::from(v) / f64::from(u8::MAX);
        context.set_source_rgba(
            unit(colour.r),
            unit(colour.g),
            unit(colour.b),
            unit(colour.a),
        );
        let stroke = f64::from(self.tokens.app("row-gap").unwrap_or_default());
        context.set_line_width(stroke);
        let visible = view.visible_rect();
        let (mut line, _) = view.line_at_y(visible.y());
        loop {
            let (y, _) = view.line_yrange(&line);
            if line.line() > end.line() || y >= visible.y() + visible.height() {
                break;
            }
            if line.line() >= start.line() {
                let left = view.iter_location(if line.line() == start.line() {
                    &start
                } else {
                    &line
                });
                let mut finish = line;
                if line.line() == end.line() {
                    finish = end;
                } else if !finish.ends_line() {
                    finish.forward_to_line_end();
                }
                let right = view.iter_location(&finish);
                let x = left.x().min(right.x());
                let width = left.x().abs_diff(right.x());
                let (x, y) = view.buffer_to_window_coords(gtk::TextWindowType::Widget, x, left.y());
                if width > 0 {
                    context.rectangle(
                        f64::from(x) - stroke / 2.,
                        f64::from(y) - stroke / 2.,
                        f64::from(width) + stroke,
                        f64::from(left.height()) + stroke,
                    );
                }
            }
            if !line.forward_line() {
                break;
            }
        }
        if let Err(error) = context.stroke() {
            tracing::warn!(%error, "cannot draw search outline");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alder_editor_model::fixtures;

    fn setup(text: &str) -> (Rc<Find>, View, Buffer) {
        sourceview5::init();
        let buffer = Buffer::new(None);
        buffer.set_text(text);
        buffer.place_cursor(&buffer.start_iter());
        buffer.set_enable_undo(true);
        let view = View::with_buffer(&buffer);
        let find = Find::new(&Tokens::load().unwrap());
        let scroll = gtk::ScrolledWindow::builder().child(&view).build();
        find.watch(&view, &scroll);
        find.front(Some(&view));
        find.open(false);
        (find, view, buffer)
    }

    fn settled(find: &Find) {
        let deadline = std::time::Instant::now() + find.tokens.duration("toast-life").unwrap();
        while find.count.text() == "…" {
            assert!(std::time::Instant::now() < deadline, "count did not settle");
            glib::MainContext::default().iteration(false);
        }
    }

    fn text(buffer: &Buffer) -> glib::GString {
        buffer.text(&buffer.start_iter(), &buffer.end_iter(), true)
    }

    #[test]
    #[ignore = "requires a disposable GTK display"]
    fn native_counts_options_errors_and_cursor_wrap() {
        gtk::test_synced(|| {
            let (find, _view, buffer) = setup("cat Cat cat cats\ncat");
            assert!(!find.all.is_sensitive());
            find.query.set_text("cat");
            settled(&find);
            assert_eq!(find.count.text(), "1 of 5");
            find.previous.emit_clicked();
            assert_eq!(find.count.text(), "5 of 5");
            find.query.emit_activate();
            assert_eq!(find.count.text(), "1 of 5");
            find.case.set_active(true);
            settled(&find);
            assert_eq!(find.count.text(), "1 of 4");
            find.word.set_active(true);
            settled(&find);
            assert_eq!(find.count.text(), "1 of 3");
            find.regex.set_active(true);
            find.query.set_text("c.t");
            settled(&find);
            assert_eq!(find.count.text(), "1 of 3");
            find.query.set_text("(");
            settled(&find);
            assert_eq!(find.count.text(), "Invalid regex");
            assert!(
                !find.next.is_sensitive()
                    && !find.replace.is_sensitive()
                    && !find.all.is_sensitive()
            );
            find.replacement.emit_activate();
            find.query.set_text("absent");
            settled(&find);
            assert_eq!(find.count.text(), "No matches");
            find.query.set_text("");
            assert!(find.active.borrow().is_none());
            assert_eq!(find.count.text(), "");
            assert!(!buffer.can_undo());
        });
    }

    #[test]
    #[ignore = "requires a disposable GTK display"]
    fn individual_replacements_and_replace_all_are_separate_undo_steps() {
        gtk::test_synced(|| {
            let (find, _view, buffer) = setup("cat cat cat cat");
            find.query.set_text("cat");
            find.replacement.set_text("dog");
            settled(&find);
            find.replace.emit_clicked();
            settled(&find);
            assert_eq!(text(&buffer), "dog cat cat cat");
            find.replacement.emit_activate();
            settled(&find);
            assert_eq!(text(&buffer), "dog dog cat cat");
            find.all.emit_clicked();
            settled(&find);
            assert_eq!(text(&buffer), "dog dog dog dog");
            buffer.undo();
            assert_eq!(text(&buffer), "dog dog cat cat");
            buffer.undo();
            assert_eq!(text(&buffer), "dog cat cat cat");
            buffer.undo();
            assert_eq!(text(&buffer), "cat cat cat cat");
            assert!(!buffer.can_undo());
            find.regex.set_active(true);
            find.query.set_text("(c)(at)");
            find.replacement.set_text(r"\2\1");
            settled(&find);
            find.all.emit_clicked();
            settled(&find);
            assert_eq!(text(&buffer), "atc atc atc atc");
            buffer.undo();
            assert_eq!(text(&buffer), "cat cat cat cat");
            find.regex.set_active(false);
            find.query.set_text("cat");
            find.replacement.set_text("");
            settled(&find);
            find.all.emit_clicked();
            assert_eq!(text(&buffer), "   ");
            buffer.undo();
            assert_eq!(text(&buffer), "cat cat cat cat");
        });
    }

    #[test]
    #[ignore = "requires a disposable GTK display"]
    fn replacement_respects_options_and_rejects_invalid_or_stale_targets() {
        gtk::test_synced(|| {
            let (find, view, buffer) = setup("cat Cat cats cat\ncat");
            find.case.set_active(true);
            find.word.set_active(true);
            find.regex.set_active(true);
            find.query.set_text("c.t");
            find.replacement.set_text(r"\q");
            settled(&find);
            assert_eq!(find.count.text(), "1 of 3");
            find.replace(false);
            assert_eq!(find.count.text(), "Invalid replacement");
            find.replace(true);
            assert_eq!(find.count.text(), "Invalid replacement");
            assert!(!buffer.can_undo());
            find.replacement.set_text("dog");
            assert_eq!(find.count.text(), "1 of 3");
            assert!(!buffer.can_undo());
            view.set_editable(false);
            find.replace(true);
            assert!(!buffer.can_undo());
            view.set_editable(true);
            find.replace(true);
            settled(&find);
            assert_eq!(text(&buffer), "dog Cat cats dog\ndog");
            assert_eq!(find.count.text(), "No matches");
            buffer.undo();
            assert_eq!(text(&buffer), "cat Cat cats cat\ncat");
            find.query.set_text("Cat");
            find.query.set_text("ca");
            find.front(None);
            while glib::MainContext::default().iteration(false) {}
            assert!(find.active.borrow().is_none());
            assert_eq!(find.count.text(), "");
            assert!(!buffer.can_undo());
        });
    }

    #[test]
    #[ignore = "requires a disposable GTK display"]
    fn revision_and_tab_changes_invalidate_the_current_match() {
        gtk::test_synced(|| {
            use alder_editor_model::{WindowView, view};
            use sourceview5::prelude::{BufferExt, ViewExt};
            sourceview5::init();
            crate::window::register_schemes();
            let input = fixtures::fixture("find-open").unwrap();
            let fixture = input.find.unwrap();
            let WindowView::Documents { strip, .. } = view(&input.state).unwrap() else {
                panic!("no strip")
            };
            let find = Find::new(&Tokens::load().unwrap());
            let view = crate::window::source(
                &find.tokens,
                input.state.current().unwrap(),
                input.text,
                &strip,
                Rc::new(|_| {}),
            );
            let buffer = view.buffer().downcast::<Buffer>().unwrap();
            let scroll = gtk::ScrolledWindow::builder().child(&view).build();
            find.watch(&view, &scroll);
            find.front(Some(&view));
            find.open(false);
            find.case.set_active(fixture.case_sensitive);
            find.query.set_text(fixture.query);
            find.replacement.set_text(fixture.replacement);
            settled(&find);
            assert_eq!(find.count.text(), "3 of 4");
            assert_eq!(find.all.label().unwrap(), "All 4");
            let start = buffer.iter_at_mark(&buffer.get_insert());
            let tag = find.active.borrow().as_ref().unwrap().tag.clone();
            assert!(start.has_tag(&tag));
            let settings = view.settings();
            let previous = settings.is_gtk_application_prefer_dark_theme();
            for dark in [false, true, false] {
                settings.set_gtk_application_prefer_dark_theme(dark);
                settled(&find);
                let scheme = buffer.style_scheme().unwrap();
                let colour = |name| {
                    gdk::RGBA::parse(scheme.style(name).unwrap().background().unwrap()).unwrap()
                };
                let fg_colour = |name| {
                    gdk::RGBA::parse(scheme.style(name).unwrap().foreground().unwrap()).unwrap()
                };
                let ordinary = colour("search-match");
                let selection = colour("selection");
                let current_line = colour("current-line");
                let expected_ordinary = {
                    let bg = find.tokens.syntax.palette(dark).get("background");
                    let number = find.tokens.syntax.palette(dark).get("number");
                    gdk::RGBA::parse(css(mix(bg, number, 220))).unwrap()
                };
                assert_eq!(ordinary, expected_ordinary);
                assert_ne!(ordinary, selection);
                assert_ne!(ordinary, current_line);
                assert!(
                    buffer
                        .iter_at_line_offset(7, 4)
                        .unwrap()
                        .tags()
                        .iter()
                        .any(|tag| tag.background_rgba() == Some(ordinary))
                );
                // Syntax highlighting and active-line setting stay intact with search matches shown.
                buffer.ensure_highlight(&buffer.start_iter(), &buffer.end_iter());
                assert!(
                    buffer
                        .start_iter()
                        .tags()
                        .iter()
                        .any(|tag| tag.foreground_rgba() == Some(fg_colour("def:keyword")))
                );
                assert!(view.is_highlight_current_line());
                let current = tag.background_rgba().unwrap();
                assert_ne!(current, ordinary);
                assert_ne!(current, selection);
                assert_ne!(current, current_line);
                assert!(start.has_tag(&tag));
                let palette = if dark {
                    &find.tokens.dark
                } else {
                    &find.tokens.light
                };
                assert_eq!(
                    tag.foreground_rgba(),
                    Some(gdk::RGBA::parse(css(palette.get("ink"))).unwrap())
                );
                assert_eq!(find.count.text(), "3 of 4");
            }
            // Selecting text overlapping an ordinary search match preserves distinct selection vs
            // search-match styling in both light and warm charcoal schemes.
            for dark in [false, true] {
                settings.set_gtk_application_prefer_dark_theme(dark);
                settled(&find);
                let scheme = buffer.style_scheme().unwrap();
                let ordinary =
                    gdk::RGBA::parse(scheme.style("search-match").unwrap().background().unwrap())
                        .unwrap();
                let selection =
                    gdk::RGBA::parse(scheme.style("selection").unwrap().background().unwrap())
                        .unwrap();
                assert_ne!(ordinary, selection);
                let sel_start = buffer.iter_at_line_offset(7, 4).unwrap();
                let sel_end = buffer.iter_at_line_offset(7, 11).unwrap();
                buffer.select_range(&sel_start, &sel_end);
                assert!(buffer.selection_bounds().is_some());
                assert!(
                    buffer
                        .iter_at_line_offset(7, 4)
                        .unwrap()
                        .tags()
                        .iter()
                        .any(|tag| tag.background_rgba() == Some(ordinary))
                );
            }
            settings.set_gtk_application_prefer_dark_theme(previous);
            buffer.place_cursor(&start);
            find.toggle.set_active(false);
            assert_eq!(buffer.iter_at_mark(&buffer.get_insert()), start);
            assert!(!start.has_tag(&tag));
            assert!(!buffer.can_undo());
            find.open(true);
            settled(&find);
            buffer.insert_at_cursor("_");
            find.replace(false);
            settled(&find);
            assert!(!find.replace.is_sensitive());
            assert_eq!(find.count.text(), "4 matches");
            assert!(text(&buffer).contains("self._focused"));
            buffer.undo();
            find.query.set_text("snapshot");
            let other = View::new();
            other.buffer().set_text("snapshot");
            find.front(Some(&other));
            assert!(!find.toggle.is_active());
            find.open(false);
            settled(&find);
            assert_eq!(find.count.text(), "1 of 1");
            find.replace(true);
            assert_eq!(text(&buffer), fixtures::FIND_TEXT);
            find.front(Some(&view));
            assert!(find.active.borrow().is_none());
            find.front(None);
            assert!(!find.toggle.is_sensitive());
        });
    }
}
