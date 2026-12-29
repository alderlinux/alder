//! A single, transient search over the focused pane. It never changes VTE's
//! selection (which could publish terminal text to the primary clipboard).
mod marks;

use crate::{
    backend::{
        Backend, Direction,
        search::{self, Error, Matches, Query, Scrollback},
    },
    header::button,
};
use alder_tokens::Tokens;
use libadwaita::gtk::{
    self,
    Orientation::{Horizontal, Vertical},
    glib,
    prelude::*,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Open,
    Next,
    Previous,
    Close,
}

pub struct Search {
    overlay: gtk::Overlay,
    grid: gtk::Widget,
    adjustment: gtk::Adjustment,
    source: Rc<dyn Scrollback>,
    marks: gtk::DrawingArea,
    bar: gtk::Box,
    entry: gtk::Entry,
    count: gtk::Label,
    case: gtk::ToggleButton,
    regex: gtk::ToggleButton,
    matches: RefCell<Matches>,
    index: Cell<usize>,
    delay: Duration,
    pending: RefCell<Option<glib::JoinHandle<()>>>,
    sync_marks: RefCell<Option<Rc<dyn Fn()>>>,
    grid_signal: RefCell<Option<glib::SignalHandlerId>>,
    adjustment_signals: RefCell<Vec<glib::SignalHandlerId>>,
}

impl Drop for Search {
    fn drop(&mut self) {
        self.cancel();
        let grid_signal = self.grid_signal.borrow_mut().take();
        if let Some(id) = grid_signal {
            self.grid.disconnect(id);
        }
        let adjustment_signals: Vec<_> = self.adjustment_signals.borrow_mut().drain(..).collect();
        for id in adjustment_signals {
            self.adjustment.disconnect(id);
        }
        self.sync_marks.borrow_mut().take();
        self.overlay.remove_overlay(&self.bar);
        self.overlay.remove_overlay(&self.marks);
    }
}

impl Search {
    pub fn open(
        backend: &dyn Backend,
        overlay: &gtk::Overlay,
        tokens: &Tokens,
        close: impl Fn() + 'static,
    ) -> Option<Rc<Self>> {
        let grid = backend.widget().filter(WidgetExt::is_sensitive)?;
        let adjustment = grid.dynamic_cast_ref::<gtk::Scrollable>()?.vadjustment()?;
        let marks = gtk::DrawingArea::builder().can_target(false).build();
        let bar = gtk::Box::new(Horizontal, 0);
        bar.add_css_class("terminal-search");
        bar.set_halign(gtk::Align::End);
        bar.set_valign(gtk::Align::End);
        bar.append(&crate::menu::image("search"));
        let entry = gtk::Entry::builder()
            .placeholder_text("Search")
            .enable_undo(false)
            .input_hints(gtk::InputHints::PRIVATE | gtk::InputHints::NO_SPELLCHECK)
            .build();
        entry.update_property(&[gtk::accessible::Property::Label("Search in this pane")]);
        bar.append(&entry);
        let count = gtk::Label::new(None);
        count.set_accessible_role(gtk::AccessibleRole::Status);
        bar.append(&count);
        let previous = button("chevron-up", "Previous match (Shift+Enter)", "alder-tool");
        let next = button("chevron-down", "Next match (Enter)", "alder-tool");
        bar.append(&previous);
        bar.append(&next);
        bar.append(&gtk::Separator::new(Vertical));
        let toggle = |text: &str, label: &str| {
            let option = gtk::ToggleButton::builder()
                .label(text)
                .focus_on_click(false)
                .has_frame(false)
                .tooltip_text(label)
                .build();
            option.update_property(&[gtk::accessible::Property::Label(label)]);
            bar.append(&option);
            option
        };
        let case = toggle("Aa", "Match case");
        case.set_active(true);
        let regex = toggle(".*", "Regular expression");
        bar.append(&gtk::Separator::new(Vertical));
        let dismiss = button("x", "Close search (Esc)", "alder-tool");
        dismiss.connect_clicked(move |_| close());
        bar.append(&dismiss);
        let search = Rc::new(Self {
            overlay: overlay.clone(),
            grid,
            adjustment,
            source: backend.scrollback(),
            marks,
            bar,
            entry,
            count,
            case,
            regex,
            matches: RefCell::default(),
            index: Cell::new(0),
            delay: tokens.duration("fast")?,
            pending: RefCell::default(),
            sync_marks: RefCell::default(),
            grid_signal: RefCell::default(),
            adjustment_signals: RefCell::default(),
        });
        for (control, direction) in [(previous, Direction::Previous), (next, Direction::Next)] {
            let weak = Rc::downgrade(&search);
            control.connect_clicked(move |_| {
                if let Some(search) = weak.upgrade() {
                    search.navigate(direction);
                }
            });
        }
        for option in [&search.case, &search.regex] {
            let weak = Rc::downgrade(&search);
            option.connect_toggled(move |_| {
                if let Some(search) = weak.upgrade() {
                    search.refresh(true);
                }
            });
        }
        let weak = Rc::downgrade(&search);
        search.entry.connect_changed(move |_| {
            if let Some(search) = weak.upgrade() {
                search.refresh(true);
            }
        });
        marks::install(&search, tokens)?;
        overlay.add_overlay(&search.marks);
        overlay.add_overlay(&search.bar);
        search.schedule_marks_sync();
        search.focus();
        Some(search)
    }

    fn schedule_marks_sync(&self) {
        let sync = self.sync_marks.borrow().clone();
        if let Some(sync) = sync {
            sync();
        }
    }

    #[cfg(feature = "fixture")]
    pub fn replay(&self, (query, index): (&str, usize)) {
        self.entry.set_text(query);
        self.entry.set_position(-1);
        self.index.set(index);
    }

    pub fn focus(&self) {
        self.entry.grab_focus_without_selecting();
    }

    fn cancel(&self) {
        if let Some(job) = self.pending.take() {
            job.abort();
        }
    }

    fn refresh(self: &Rc<Self>, edited: bool) {
        self.cancel();
        self.matches.replace(Matches::default());
        self.marks.queue_draw();
        if edited {
            self.index.set(0);
        }
        if self.entry.text_length() == 0 {
            self.count.set_text("");
            self.schedule_marks_sync();
            return;
        }
        self.count.set_text("…");
        self.schedule_marks_sync();
        let weak = Rc::downgrade(self);
        let delay = self.delay;
        let source = self.source.clone();
        let query = Query {
            text: self.entry.text().into(),
            case: self.case.is_active(),
            regex: self.regex.is_active(),
        };
        let job = glib::spawn_future_local(async move {
            glib::timeout_future(delay).await;
            let revision = source.revision();
            let result = search::find(source.as_ref(), query).await;
            if let Some(search) = weak.upgrade()
                && revision == source.revision()
            {
                match result {
                    Ok(mut matches) => {
                        matches.current =
                            search.index.get().min(matches.hits.len().saturating_sub(1));
                        search.matches.replace(matches);
                        search.show(edited);
                    }
                    Err(Error::Invalid) => search.count.set_text("Invalid regex"),
                    Err(Error::Limit) => search.count.set_text("Search too large"),
                    Err(Error::Unavailable) => search.count.set_text("Unavailable"),
                }
            }
        });
        self.pending.replace(Some(job));
    }

    pub fn navigate(&self, direction: Direction) {
        if !self.matches.borrow().hits.is_empty() {
            self.matches.borrow_mut().navigate(direction);
            self.show(true);
        }
        self.focus();
    }

    fn show(&self, reveal: bool) {
        let matches = self.matches.borrow();
        self.index.set(matches.current);
        if let Some(row) = matches.selected_row() {
            self.count.set_text(&format!(
                "{} of {}",
                matches.current.saturating_add(1),
                matches.hits.len()
            ));
            if reveal {
                let centre = self.adjustment.page_size() / 2.0;
                self.adjustment
                    .set_value(row.saturating_sub(matches.rows.start) as f64 - centre.floor());
            }
        } else {
            self.count.set_text("0 of 0");
        }
        self.schedule_marks_sync();
        self.marks.queue_draw();
    }
}

pub fn style(tokens: &Tokens) -> Result<String, String> {
    let metric = |key| tokens.app(key).ok_or_else(|| format!("no app.{key} token"));
    Ok(format!("
.terminal-search {{ background:@alder-paper-raised; color:@alder-ink; border-radius:{radius}px; padding:{pad}px; padding-left:{start}px; border-spacing:{gap}px; box-shadow:0 0 0 {hair}px @alder-hairline-strong, 0 {pad}px {start}px @alder-fill-3; }}
.terminal-search > label {{ color:@alder-ink-3; font-size:{small}px; font-variant-numeric:tabular-nums; }}
.terminal-search entry text, .terminal-search button.toggle {{ --terminal-mono:'{family}', monospace; font-family:var(--terminal-mono); font-size:{small}px; }}
.terminal-search entry {{ min-height:{field}px; border-radius:{chip}px; background:@alder-fill-1; }}
.terminal-search entry:focus-within {{ box-shadow:inset 0 0 0 {stroke}px @alder-accent; }}
.terminal-search button {{ min-height:{tool}px; min-width:{tool}px; padding:0; border-radius:{chip}px; }}
.terminal-search button:checked {{ color:@alder-accent-text; background:@alder-accent-soft; }}
.terminal-search separator {{ background:@alder-hairline-strong; margin:{pad}px 0; }}",
        radius=tokens.radius("control"), chip=tokens.radius("chip"), small=tokens.type_size("small"), family=tokens.font("mono").ok_or("no mono family")?,
        gap=metric("pill-gap")?, hair=metric("row-gap")?, stroke=metric("stack-stroke")?, tool=metric("window-control")?, field=metric("empty-icon")?, pad=metric("tag-gap")?, start=metric("row-pad")?))
}
