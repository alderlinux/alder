//! 17g is a presentation of the existing source view. A non-targetable veil leaves
//! the caret's GTK paragraph (including all its soft wraps) completely uncovered.
use crate::chrome;
use alder_tokens::Tokens;
use alder_ui::widgets;
use alder_view::Keycap;
use libadwaita::{self as adw, glib, gtk, prelude::*};
use sourceview5::{View, prelude::ViewExt};
use std::{cell::Cell, rc::Rc};

pub struct Focus {
    sidebar_was_open: Cell<bool>,
    pub top: gtk::WindowHandle,
    pub pill: gtk::Box,
    pub veil: gtk::DrawingArea,
    pub column: adw::Clamp,
    pub words: gtk::Label,
    pub status: gtk::Label,
    content: gtk::Box,
    previous: glib::WeakRef<gtk::Widget>,
    count_timer: Cell<Option<glib::SourceId>>,
    scroll: Cell<Option<Scroll>>,
    reflow: Cell<Option<gtk::TickCallbackId>>,
}

impl Focus {
    pub fn new(window: &adw::ApplicationWindow, content: &gtk::Box) -> Result<Rc<Self>, String> {
        let top = gtk::WindowHandle::builder().visible(false).build();
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let corner = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        corner.add_css_class("focus-exit");
        let hint = "Leave focus mode (Esc)";
        corner.set_tooltip_text(Some(hint));
        let leave = chrome::button("focus", "view-restore", hint);
        leave.add_css_class("on");
        leave.set_action_name(Some("win.focus-mode"));
        corner.append(&leave);
        row.append(&corner);
        let tools = chrome::tools(window, false).map_err(|e| e.to_string())?;
        tools.set_hexpand(true);
        row.append(&tools);
        top.set_child(Some(&row));

        let pill = gtk::Box::builder()
            .halign(gtk::Align::Center)
            .visible(false)
            .build();
        pill.add_css_class("focus-pill");
        let words = gtk::Label::new(None);
        let status = gtk::Label::new(None);
        pill.append(&words);
        pill.append(&gtk::Label::new(Some("·")));
        pill.append(&status);
        pill.append(&gtk::Label::new(Some("·")));
        pill.append(&widgets::keycap(
            &Keycap::new("Esc").map_err(|e| e.to_string())?,
        ));
        pill.append(&gtk::Label::new(Some("leaves focus")));
        let veil = gtk::DrawingArea::builder()
            .can_target(false)
            .visible(false)
            .build();
        let column = adw::Clamp::builder()
            .unit(adw::LengthUnit::Px)
            .maximum_size(i32::MAX)
            .tightening_threshold(i32::MAX)
            .build();
        let settings = content.settings();
        let content_weak = content.downgrade();
        let veil_weak = veil.downgrade();
        let changed = settings.connect_gtk_application_prefer_dark_theme_notify(move |settings| {
            if let Some(content) = content_weak.upgrade() {
                theme(&content, settings);
            }
            if let Some(veil) = veil_weak.upgrade() {
                veil.queue_draw();
            }
        });
        theme(content, &settings);
        content.add_weak_ref_notify_local(move || settings.disconnect(changed));
        Ok(Rc::new(Self {
            sidebar_was_open: Cell::default(),
            top,
            pill,
            veil,
            column,
            words,
            status,
            content: content.clone(),
            previous: glib::WeakRef::new(),
            count_timer: Cell::default(),
            scroll: Cell::default(),
            reflow: Cell::default(),
        }))
    }

    pub fn active(&self) -> bool {
        self.top.get_visible()
    }

    pub fn remember(&self, view: &View, side: &gtk::Box) {
        self.sidebar_was_open.set(side.get_visible());
        let old = view.root().and_then(|root| root.focus());
        self.previous.set(old.as_ref());
    }

    pub fn toggle(self: &Rc<Self>, view: &View, side: &gtk::Box, tokens: &Tokens) {
        let active = !self.active();
        let cursor = view.buffer().cursor_position();
        let caret = view.cursor_locations(None).0;
        let onscreen = view.visible_rect().contains_point(caret.x(), caret.y());
        if active {
            self.scroll.set(Scroll::capture(view, cursor));
            self.content.add_css_class("editor-focus");
            let target = view.downgrade();
            let tokens = tokens.clone();
            self.veil.set_draw_func(move |_, context, width, height| {
                if let Some(view) = target.upgrade()
                    && let Err(error) = fade(&view, &tokens, context, width, height)
                {
                    tracing::warn!(%error, "cannot fade paragraphs");
                }
            });
            count(view, &self.words);
        } else {
            if let Some(timer) = self.count_timer.take() {
                timer.remove();
            }
            self.content.remove_css_class("editor-focus");
            self.veil.unset_draw_func();
        }
        let width = if active {
            tokens.shell("launcher-width") as i32
        } else {
            i32::MAX
        };
        self.column.set_maximum_size(width);
        self.column.set_tightening_threshold(width);
        side.set_visible(!active && self.sidebar_was_open.get());
        self.top.set_visible(active);
        self.pill.set_visible(active);
        self.veil.set_visible(active);
        layout(view, tokens, active);
        if active
            || !self
                .previous
                .upgrade()
                .filter(WidgetExt::is_visible)
                .is_some_and(|widget| match widget.downcast_ref::<gtk::Text>() {
                    Some(entry) => entry.grab_focus_without_selecting(),
                    None => widget.grab_focus(),
                })
        {
            view.grab_focus();
        }
        // GTK reflows wrapped text and clamps both adjustments during allocation.
        // Restore only after that frame. A second toggle supersedes pending work.
        if let Some(tick) = self.reflow.take() {
            tick.remove();
        }
        let weak = Rc::downgrade(self);
        // On exit give GTK a second pass for the gutter and for its estimates
        // of the heights of paragraphs above the viewport to settle.
        let allocations = Cell::new(if active { 1 } else { 2 });
        let tick = view.add_tick_callback(move |view, _| {
            if allocations.get() > 0 {
                allocations.set(allocations.get() - 1);
                return glib::ControlFlow::Continue;
            }
            if let Some(focus) = weak.upgrade() {
                focus.reflow.take();
                if cursor == view.buffer().cursor_position() {
                    if !active
                        && let Some(scroll) = focus.scroll.take().filter(|s| s.cursor == cursor)
                    {
                        scroll.restore(view);
                    } else if onscreen {
                        view.scroll_mark_onscreen(&view.buffer().get_insert());
                    }
                }
            }
            glib::ControlFlow::Break
        });
        self.reflow.set(Some(tick));
    }

    pub fn edited(self: &Rc<Self>, view: &View, tokens: &Tokens) {
        self.scroll.take();
        if let Some(timer) = self.count_timer.take() {
            timer.remove();
        }
        let view = view.downgrade();
        let weak = Rc::downgrade(self);
        let id =
            glib::timeout_add_local_once(tokens.duration("fast").unwrap_or_default(), move || {
                if let Some(focus) = weak.upgrade() {
                    focus.count_timer.take();
                    if let Some(view) = view.upgrade() {
                        count(&view, &focus.words);
                    }
                }
            });
        self.count_timer.replace(Some(id));
    }
}

struct Scroll {
    cursor: i32,
    x: f64,
    first: i32,
    offset: i32,
}

impl Scroll {
    fn capture(view: &View, cursor: i32) -> Option<Self> {
        let y = view.visible_rect().y();
        let (first, top) = view.line_at_y(y);
        Some(Self {
            cursor,
            x: view.hadjustment()?.value(),
            first: first.line(),
            offset: y - top,
        })
    }

    fn restore(self, view: &View) {
        if let Some(x) = view.hadjustment() {
            x.set_value(self.x);
        }
        // Offscreen paragraphs may still have their old estimated height.
        // Anchor the visible line, not an absolute distance from the start.
        if let Some(y) = view.vadjustment()
            && let Some(first) = view.buffer().iter_at_line(self.first)
        {
            let (top, _) = view.line_yrange(&first);
            let delta = top + self.offset - view.visible_rect().y();
            y.set_value(y.value() + f64::from(delta));
        }
    }
}

fn theme(content: &gtk::Box, settings: &gtk::Settings) {
    if settings.is_gtk_application_prefer_dark_theme() {
        content.add_css_class("dark");
    } else {
        content.remove_css_class("dark");
    }
}

fn count(view: &View, label: &gtk::Label) {
    let buffer = view.buffer();
    let text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), true);
    let words = text.split_whitespace().count();
    label.set_label(&format!(
        "{words} word{}",
        if words == 1 { "" } else { "s" }
    ));
}

pub fn layout(view: &View, tokens: &Tokens, active: bool) {
    view.set_show_line_numbers(!active);
    view.set_highlight_current_line(!active);
    view.set_monospace(!active);
    view.set_wrap_mode(if active {
        gtk::WrapMode::WordChar
    } else {
        gtk::WrapMode::None
    });
    // Leave one HUD tool height free on each side of the writing column.
    let inset = if active {
        tokens.app("banner-icon")
    } else {
        tokens.space("8")
    }
    .unwrap_or_default() as i32;
    view.set_left_margin(inset);
    view.set_right_margin(if active { inset } else { 0 });
    view.set_top_margin(tokens.app("banner-pad-end").unwrap_or_default() as i32);
    let gap = tokens
        .app(if active { "header-gap" } else { "crumb-gap" })
        .unwrap_or_default() as i32;
    view.set_pixels_above_lines(gap / 2);
    view.set_pixels_below_lines(gap / 2);
    view.set_pixels_inside_wrap(if active { gap } else { 0 });
}

fn fade(
    view: &View,
    tokens: &Tokens,
    context: &gtk::cairo::Context,
    width: i32,
    height: i32,
) -> Result<(), gtk::cairo::Error> {
    let buffer = view.buffer();
    let at = buffer.iter_at_mark(&buffer.get_insert());
    let (y, paragraph_height) = view.line_yrange(&at);
    let (_, top) = view.buffer_to_window_coords(gtk::TextWindowType::Widget, 0, y);
    let bottom = (top + paragraph_height).clamp(0, height);
    let dark = view.settings().is_gtk_application_prefer_dark_theme();
    // DP-17g: leave 38% of the underlying native syntax visible.
    let paper = tokens
        .syntax
        .palette(dark)
        .get("background")
        .faded(1.0 - 0.38);
    let channel = |value| f64::from(value) / f64::from(u8::MAX);
    context.set_source_rgba(
        channel(paper.r),
        channel(paper.g),
        channel(paper.b),
        channel(paper.a),
    );
    context.rectangle(0.0, 0.0, f64::from(width), f64::from(top.clamp(0, height)));
    context.rectangle(
        0.0,
        f64::from(bottom),
        f64::from(width),
        f64::from(height - bottom),
    );
    context.fill()
}

#[cfg(test)]
mod tests {
    use super::*;
    use gtk::cairo::{Context, Format, ImageSurface};

    #[test]
    #[ignore = "requires a disposable GTK display"]
    fn veil_follows_the_insertion_mark_across_wrapped_and_empty_paragraphs() {
        gtk::test_synced(|| {
            sourceview5::init();
            let tokens = Tokens::load().unwrap();
            let view = View::new();
            layout(&view, &tokens, true);
            let buffer = view.buffer();
            buffer.set_text(&format!("one\n{}end\n\nlast", "brûlée ".repeat(20)));
            let width = tokens.app("pop-width").unwrap() as i32;
            let height = tokens.app("pal-width").unwrap() as i32;
            view.allocate(width, height, -1, None);
            let row = |at: &gtk::TextIter| {
                let rect = view.iter_location(at);
                view.buffer_to_window_coords(gtk::TextWindowType::Widget, 0, rect.y())
                    .1 as usize
            };
            let first = buffer.iter_at_line(1).unwrap();
            let mut last = first;
            last.forward_to_line_end();
            let blank = buffer.iter_at_line(2).unwrap();
            let rows = [
                row(&buffer.start_iter()),
                row(&first),
                row(&last),
                row(&blank),
                row(&buffer.end_iter()),
            ];
            assert!(rows[1] < rows[2], "the paragraph must wrap");
            // The veil covers 62% of the ink (158 of 255 alpha steps).
            for (cursor, expected) in [
                (last, [158, 0, 0, 158, 158]),
                (blank, [158, 158, 158, 0, 158]),
            ] {
                buffer.place_cursor(&cursor);
                let mut mask = ImageSurface::create(Format::A8, width, height).unwrap();
                fade(&view, &tokens, &Context::new(&mask).unwrap(), width, height).unwrap();
                let stride = mask.stride() as usize;
                let data = mask.data().unwrap();
                assert_eq!(rows.map(|y| data[y * stride]), expected);
            }
        });
    }
}
