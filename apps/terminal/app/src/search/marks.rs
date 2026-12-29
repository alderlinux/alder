//! Paint only translucent backgrounds and positions. VTE continues to draw
//! everything in the cells; the overlay is transparent to pointer events.
use super::Search;
use alder_tokens::{Rgba, Tokens};
use libadwaita::gtk::{cairo::Context, glib, prelude::*};
use std::{cell::Cell, rc::Rc};

/// Coalesces event-driven layout/scroll/output changes into a single one-shot frame callback
/// so an open, idle search bar never runs a continuous frame clock (#1459).
#[derive(Default)]
struct SyncGate {
    scheduled: Cell<bool>,
}

impl SyncGate {
    /// Returns `true` when the caller should arm a one-shot frame callback.
    fn request(&self) -> bool {
        !self.scheduled.replace(true)
    }

    /// Marks the pending one-shot frame callback as completed.
    fn finish(&self) {
        self.scheduled.set(false);
    }
}

type FrameKey = (
    (u64, f32, f32, f64),
    i32,
    i32,
    f64,
    bool,
    i32,
    i32,
    i32,
    i32,
);

fn sync_frame(
    search: &Search,
    area: &libadwaita::gtk::DrawingArea,
    inset: i32,
    previous: &Cell<Option<FrameKey>>,
) {
    let Some(bounds) = search.grid.compute_bounds(area) else {
        return;
    };
    let right = (bounds.x() + bounds.width()).round() as i32;
    let bottom = (bounds.y() + bounds.height()).round() as i32;
    let layout = (
        search.source.revision(),
        bounds.width(),
        bounds.height(),
        search.adjustment.upper(),
    );
    let position = search.adjustment.value();
    // Keep a result on the last screenful clear of the floating bar.
    let matches = search.matches.borrow();
    let lift = matches.selected_row().is_some_and(|row| {
        let line = row.saturating_sub(matches.rows.start) as f64 - position;
        let room =
            (search.adjustment.page_size() - line - 1.0) * search.source.cell_size().1 as f64;
        room < f64::from(search.bar.height().saturating_add(inset))
    });
    drop(matches);
    let frame = (
        layout,
        right,
        bottom,
        position,
        lift,
        area.width(),
        area.height(),
        search.bar.width(),
        search.bar.height(),
    );
    let old = previous.replace(Some(frame));
    if old != Some(frame) {
        search.bar.set_margin_end(
            area.width()
                .saturating_sub(right)
                .saturating_add(inset)
                .clamp(0, area.width().saturating_sub(search.bar.width()).max(0)),
        );
        let distance = if lift {
            area.height()
                .saturating_sub(bounds.y().round() as i32)
                .saturating_sub(search.bar.height())
                .saturating_sub(inset)
        } else {
            area.height().saturating_sub(bottom).saturating_add(inset)
        };
        search.bar.set_margin_bottom(
            distance.clamp(0, area.height().saturating_sub(search.bar.height()).max(0)),
        );
        area.queue_draw();
    }
}

pub fn install(search: &Rc<Search>, tokens: &Tokens) -> Option<()> {
    let inset = tokens.app("pal-field-pad")? as i32;
    let previous = Rc::new(Cell::new(None::<FrameKey>));
    let gate = Rc::new(SyncGate::default());
    let weak = Rc::downgrade(search);
    let queue: Rc<dyn Fn()> = Rc::new(move || {
        let Some(search) = weak.upgrade() else { return };
        if !gate.request() {
            return;
        }
        let gate = gate.clone();
        let weak_search = Rc::downgrade(&search);
        let previous = previous.clone();
        search.marks.add_tick_callback(move |area, _| {
            gate.finish();
            if let Some(search) = weak_search.upgrade() {
                let before_layout = previous.get().map(|(layout, ..)| layout);
                sync_frame(&search, area, inset, &previous);
                let after_layout = previous.get().map(|(layout, ..)| layout);
                if before_layout.is_some() && before_layout != after_layout {
                    search.refresh(false);
                }
            }
            glib::ControlFlow::Break
        });
    });
    search.sync_marks.replace(Some(queue.clone()));

    let q = queue.clone();
    search.marks.connect_resize(move |_, _, _| q());
    let q = queue.clone();
    search.marks.connect_map(move |_| q());
    let q = queue.clone();
    let val_id = search.adjustment.connect_value_changed(move |_| q());
    let q = queue.clone();
    let chg_id = search.adjustment.connect_changed(move |_| q());
    search
        .adjustment_signals
        .borrow_mut()
        .extend([val_id, chg_id]);
    if search.grid.type_().is_a(vte4::Terminal::static_type()) {
        let q = queue;
        let id = search
            .grid
            .connect_local("contents-changed", false, move |_| {
                q();
                None
            });
        search.grid_signal.replace(Some(id));
    }
    let weak = Rc::downgrade(search);
    let tokens = tokens.clone();
    let side = f64::from(tokens.space("6")?);
    let top = f64::from(tokens.space("3")?);
    let tick = f64::from(tokens.app("stack-stroke")?);
    let length = f64::from(tokens.app("sidebar-pad")?);
    let opacity = tokens.app("chart-fill-top")?;
    search.marks.set_draw_func(move |area, context, _, _| {
        let Some(search) = weak.upgrade() else { return };
        let matches = search.matches.borrow();
        if matches.hits.is_empty() {
            return;
        }
        let Some(bounds) = search.grid.compute_bounds(area) else {
            return;
        };
        let dark = area.settings().is_gtk_application_prefer_dark_theme();
        let palette = if dark { &tokens.dark } else { &tokens.light };
        let yellow = tokens.terminal.palette(dark).get("yellow");
        let accent = palette.get("accent");
        let (width, height) = search.source.cell_size();
        let (width, height) = (width as f64, height as f64);
        let position = search.adjustment.value();
        let page = search.adjustment.page_size();
        let total = search.adjustment.upper().max(1.0);
        let track = (f64::from(bounds.height()) - top - top).max(0.0);
        let edge = f64::from(bounds.width()) - length - tick;
        context.translate(f64::from(bounds.x()), f64::from(bounds.y()));
        context.rectangle(
            0.0,
            0.0,
            f64::from(bounds.width()),
            f64::from(bounds.height()),
        );
        context.clip();
        if page < total {
            colour(context, palette.get("fill-3"));
            context.rectangle(
                edge,
                top + track * position / total,
                length,
                track * page / total,
            );
            paint(context);
        }
        context.set_line_width(tick);
        let mut last_tick = None;
        let mut ordinal = 0u32;
        for (index, hit) in matches.hits.iter().enumerate() {
            let current = index == matches.current;
            if let Some(first) = hit.first() {
                let row = first.row.saturating_sub(matches.rows.start) as f64;
                // Spread multiple hits within the same physical row's slot.
                ordinal = if last_tick == Some(first.row) {
                    ordinal.saturating_add(1)
                } else {
                    0
                };
                last_tick = Some(first.row);
                let offset = f64::from(ordinal) * tick * 2.0;
                if ordinal == 0 || offset + tick <= track / total {
                    colour(context, yellow);
                    context.rectangle(
                        edge,
                        (top + track * row / total + offset).round(),
                        length,
                        tick,
                    );
                    paint(context);
                }
            }
            for span in hit {
                let line = span.row.saturating_sub(matches.rows.start) as f64 - position;
                if line < -1.0 || line >= page {
                    continue;
                }
                let cells = if span.single_byte_cells {
                    let (Ok(start), Ok(end)) = (
                        i64::try_from(span.bytes.start),
                        i64::try_from(span.bytes.end),
                    ) else {
                        continue;
                    };
                    start..end
                } else if let Some(columns) = search.source.columns(span.row, span.bytes.clone()) {
                    columns
                } else {
                    continue;
                };
                let x = side + cells.start as f64 * width;
                let y = top + line * height;
                let width = width * cells.end.saturating_sub(cells.start) as f64;
                colour(
                    context,
                    if current { accent } else { yellow }.faded(opacity),
                );
                context.rectangle(x, y, width, height);
                paint(context);
                if current {
                    colour(context, accent);
                    context.rectangle(x, y, width, height);
                    if context.stroke().is_err() {
                        return;
                    }
                }
            }
        }
    });
    Some(())
}

fn paint(context: &Context) {
    if context.fill().is_err() {
        context.new_path();
    }
}

fn colour(context: &Context, c: Rgba) {
    let [r, g, b, a] = [c.r, c.g, c.b, c.a].map(|v| f64::from(v) / f64::from(u8::MAX));
    context.set_source_rgba(r, g, b, a);
}

#[cfg(test)]
mod tests {
    use super::SyncGate;

    #[test]
    fn sync_gate_coalesces_bursts_into_a_single_one_shot_frame() {
        let gate = SyncGate::default();
        assert!(gate.request());
        assert!(!gate.request());
        assert!(!gate.request());
        gate.finish();
        assert!(gate.request());
        assert!(!gate.request());
        gate.finish();
    }
}
