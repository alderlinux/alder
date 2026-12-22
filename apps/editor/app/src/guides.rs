//! GtkSourceView's space drawer draws whitespace glyphs rather than indent rules.
//! Draw just the visible rules, using the view's own glyph and paragraph coordinates.
use alder_editor_model::{Caret, Language};
use alder_tokens::{Rgba, Tokens};
use libadwaita::{
    gtk::{self, TextWindowType, cairo},
    prelude::*,
};
use sourceview5::{View, prelude::ViewExt};
use std::ops::Range;

/// Editor RFC: the editing.tab_width default, in columns.
pub const WIDTH: u32 = 4;

pub fn watch_scroll(scroll: &gtk::ScrolledWindow, guides: &gtk::DrawingArea) {
    for adjustment in [scroll.vadjustment(), scroll.hadjustment()] {
        let weak = guides.downgrade();
        adjustment.connect_value_changed(move |_| {
            if let Some(area) = weak.upgrade() {
                area.queue_draw();
            }
        });
    }
}

/// The stronger rule is under the selected declaration, not every sibling at that depth.
fn active_rule(view: &View, range: &Range<Caret>) -> Option<(Range<i32>, u32)> {
    let start = i32::try_from(range.start.line.get()).ok()? - 1;
    let end = i32::try_from(range.end.line.get()).ok()? - 1;
    let at = view
        .buffer()
        .iter_at_line_offset(start, i32::try_from(range.start.column.get()).ok()? - 1)?;
    Some((start..end, view.visual_column(&at) / WIDTH))
}

pub fn draw(
    view: &View,
    language: Language,
    active: Option<&Range<Caret>>,
    tokens: &Tokens,
    context: &cairo::Context,
) -> Result<(), cairo::Error> {
    if !matches!(language, Language::Rust | Language::Toml) {
        return Ok(());
    }
    let palette = if view.settings().is_gtk_application_prefer_dark_theme() {
        &tokens.dark
    } else {
        &tokens.light
    };
    let hairline = f64::from(tokens.app("row-gap").unwrap_or_default());
    let active = active.and_then(|range| active_rule(view, range));
    let visible = view.visible_rect();
    let (mut line, _) = view.line_at_y(visible.y());
    loop {
        let (top, height) = view.line_yrange(&line);
        if top >= visible.y() + visible.height() {
            break;
        }
        let mut at = line;
        let mut depth = 0;
        while matches!(at.char(), ' ' | '\t') {
            let x = view.iter_location(&at).x();
            if x >= visible.x() + visible.width() {
                break;
            }
            let mut spaces = 0;
            while spaces < WIDTH && matches!(at.char(), ' ' | '\t') {
                spaces = if at.char() == '\t' { WIDTH } else { spaces + 1 };
                at.forward_char();
            }
            if spaces == WIDTH && x >= visible.x() {
                let (x, y) = view.buffer_to_window_coords(TextWindowType::Widget, x, top);
                let current = active
                    .as_ref()
                    .is_some_and(|(lines, level)| lines.contains(&line.line()) && depth == *level);
                let Rgba { r, g, b, a } = palette.get(if current {
                    "hairline-strong"
                } else {
                    "hairline"
                });
                let unit = |v| f64::from(v) / f64::from(u8::MAX);
                context.set_source_rgba(unit(r), unit(g), unit(b), unit(a));
                context.rectangle(f64::from(x), f64::from(y), hairline, f64::from(height));
                context.fill()?;
            }
            depth += 1;
        }
        if !line.forward_line() {
            break;
        }
    }
    Ok(())
}
