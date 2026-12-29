//! Decorations over the grid's existing padding. No command text is kept or
//! replayed; even an explicit copy asks the backend to recheck the original span.
use crate::backend::{
    Backend,
    vte::{Grid, Ledger, Span},
};
use alder_domain::quantity::Form;
use alder_terminal_model::blocks::Status;
use alder_tokens::Tokens;
use libadwaita::gtk::{self, Align, Orientation::Horizontal, glib, prelude::*};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

pub fn layer(grid: &gtk::Widget, session: &Grid, tokens: &Tokens) -> Result<gtk::Overlay, String> {
    let layer = gtk::Overlay::new();
    layer.set_child(Some(grid));
    layer.set_vexpand(true);
    layer.set_overflow(gtk::Overflow::Hidden);
    let adjustment = grid
        .dynamic_cast_ref::<gtk::Scrollable>()
        .and_then(gtk::Scrollable::vadjustment)
        .ok_or("missing terminal scroll adjustment")?;
    let top = tokens.space("3").ok_or("missing grid inset")?.round() as i32;
    let gap = tokens.space("1").ok_or("missing gutter inset")?.round() as i32;
    let pointer = Rc::new(Cell::new(None));
    let hover_position = pointer.clone();
    let source = session.scrollback();
    let ledger = session.ledger.clone();
    let last = RefCell::new(Vec::new());
    let widgets = RefCell::new(Vec::<gtk::Widget>::new());
    let render = Rc::new(move |layer: &gtk::Overlay| {
        let height = source.cell_size().1 as f64;
        let position = adjustment.value();
        let hover = hover_position
            .get()
            .map(|y: f64| ((y - f64::from(top)) / height + position).floor() as i64);
        let mut visible = vec![];

        if ledger.marks_enabled()
            && let Some((first, spans)) = ledger.spans()
        {
            for span in spans {
                let start = span.rows.start.saturating_sub(first);
                let end = span.rows.end.saturating_sub(first);
                let hovered = hover.is_some_and(|row| (start..end).contains(&row));
                let y = |row: i64| {
                    top.saturating_add(((row as f64 - position) * height).round() as i32)
                };
                let tick = (f64::from(layer.height().saturating_sub(top)) * start as f64
                    / adjustment.upper().max(1.0))
                .round() as i32;
                visible.push((span, y(start), y(end), hovered, tick));
            }
        }
        if *last.borrow() == visible {
            return;
        }
        let mut widgets = widgets.borrow_mut();
        for child in widgets.drain(..) {
            layer.remove_overlay(&child);
        }
        let mut add = |widget: gtk::Widget, align: Align, offset: i32| {
            widget.set_halign(align);
            widget.set_valign(Align::Start);
            widget.set_margin_top(offset.max(0));
            widget.set_can_target(widget.is::<gtk::Button>());
            layer.add_overlay(&widget);
            widgets.push(widget);
        };
        for (span, y, end, hovered, tick) in &visible {
            let failed = span.block.status != Some(Status(0));
            let class = if failed { "failed" } else { "passed" };
            let mark = gtk::Box::new(Horizontal, 0);
            mark.set_css_classes(&["command-tick", class]);
            add(mark.upcast(), Align::End, *tick);
            let start = (*y).max(top);
            let size = (*end)
                .min(layer.height())
                .saturating_sub(start)
                .saturating_sub(gap.saturating_mul(2));
            if size <= 0 {
                continue;
            }
            if *hovered {
                let tint = gtk::Box::new(Horizontal, 0);
                tint.add_css_class("command-hover");
                tint.set_height_request(size.saturating_add(gap.saturating_mul(2)));
                add(tint.upcast(), Align::Fill, start);
            }
            let line = gtk::Box::new(Horizontal, 0);
            line.set_css_classes(&["command-line", class]);
            line.set_height_request(size);
            if *hovered {
                line.add_css_class("pointed");
            }
            add(line.upcast(), Align::Start, start.saturating_add(gap));
            if *y >= top {
                if *hovered && span.copy {
                    add(copy_button(&ledger, span).upcast(), Align::End, *y);
                } else if let Some(text) = label(span) {
                    let detail = gtk::Label::new(Some(&text));
                    detail.set_css_classes(&["command-meta", class]);
                    add(detail.upcast(), Align::End, start.saturating_add(gap));
                }
            }
        }
        last.replace(visible);
    });
    // One frame after output, scrolling or pointer movement. Never run a
    // frame clock on an idle shell or keep a detached pane alive.
    let weak = layer.downgrade();
    let pending = Rc::new(Cell::new(false));
    let queue = Rc::new(move || {
        let Some(layer) = weak.upgrade() else { return };
        if pending.replace(true) {
            return;
        }
        let pending = pending.clone();
        let render = render.clone();
        layer.add_tick_callback(move |layer, _| {
            pending.set(false);
            render(layer);
            glib::ControlFlow::Break
        });
    });
    let weak = Rc::downgrade(&queue);
    session.ledger.on_change(move || {
        if let Some(queue) = weak.upgrade() {
            queue();
        }
    });
    let motion = gtk::EventControllerMotion::new();
    motion.set_propagation_phase(gtk::PropagationPhase::Capture);
    let entered = pointer.clone();
    let refresh = queue.clone();
    let marks_enter = session.ledger.clone();
    motion.connect_enter(move |_, _, y| {
        entered.set(Some(y));
        if marks_enter.marks_enabled() {
            refresh();
        }
    });
    let moved = pointer.clone();
    let refresh = queue.clone();
    let marks_move = session.ledger.clone();
    motion.connect_motion(move |_, _, y| {
        moved.set(Some(y));
        if marks_move.marks_enabled() {
            refresh();
        }
    });
    let refresh = queue.clone();
    let marks_leave = session.ledger.clone();
    motion.connect_leave(move |_| {
        pointer.set(None);
        if marks_leave.marks_enabled() {
            refresh();
        }
    });
    layer.add_controller(motion);
    layer.connect_map(move |_| queue());
    Ok(layer)
}

fn copy_button(ledger: &Rc<Ledger>, span: &Span) -> gtk::Button {
    let row = gtk::Box::new(Horizontal, 0);
    row.append(&crate::menu::image("copy"));
    row.append(&gtk::Label::new(Some("Copy output")));
    let button = gtk::Button::builder()
        .child(&row)
        .focus_on_click(false)
        .build();
    button.add_css_class("command-copy");
    button.update_property(&[gtk::accessible::Property::Label("Copy output")]);
    let ledger = Rc::downgrade(ledger);
    let span = span.clone();
    button.connect_clicked(move |button| {
        if let Some(ledger) = ledger.upgrade()
            && let Some(text) = ledger.output(&span)
        {
            button.clipboard().set_text(&text);
        }
    });
    button
}

fn label(span: &Span) -> Option<String> {
    let elapsed = span
        .block
        .time_label()
        .map(|d| crate::window::time(d, Form::Compact));
    match span.block.status {
        Some(Status(0)) => elapsed,
        Some(Status(code)) => Some(if let Some(text) = elapsed {
            format!("exit {code} · {text}")
        } else {
            format!("exit {code}")
        }),
        None => None,
    }
}

pub fn style(tokens: &Tokens) -> Result<String, String> {
    let metric = |key| tokens.app(key).ok_or_else(|| format!("no app.{key} token"));
    Ok(format!("
.command-line {{ margin-left:{left}px; min-width:{stroke}px; border-radius:{radius}px; }}
.command-tick {{ margin-right:{gap}px; min-height:{stroke}px; min-width:{width}px; border-radius:{radius}px; }}
.command-line.passed, .command-tick.passed {{ background:@alder-ok; opacity:{dim}; }}
.command-line.failed, .command-tick.failed {{ background:@alder-danger; }}
.command-line.pointed {{ opacity:1; }}
.command-hover {{ background:@alder-fill-1; border-radius:{radius}px; }}
.command-meta, .command-copy {{ margin-right:{side}px; font-size:{small}px; color:@alder-ink-3; font-variant-numeric:tabular-nums; }}
.command-meta.failed {{ color:@alder-danger-text; }}
.command-copy {{ min-height:{tool}px; padding:0 {pad}px; border-radius:{radius}px; background:@alder-paper-raised; color:@alder-ink-2; box-shadow:inset 0 0 0 {hair}px @alder-hairline-strong; }}
.command-copy:hover {{ background:@alder-paper-side; }}
.command-copy box {{ border-spacing:{gap}px; }}
.command-copy image {{ -gtk-icon-size:{icon}px; }}",
        left=tokens.space("3").ok_or("missing grid inset")?,side=tokens.space("6").ok_or("missing grid side")?,
        radius=tokens.radius("chip"),stroke=metric("stack-stroke")?,dim=metric("chart-dashed-opacity")?,pad=metric("sidebar-pad")?,width=metric("sidebar-pad")?,
        gap=metric("tag-gap")?,small=tokens.type_size("small"),tool=metric("window-control")?,icon=metric("icon-sm")?,hair=metric("row-gap")?))
}
