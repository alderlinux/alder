use alder_view::{Dye, Meter, SegmentedMeter, SeriesSlot, Tint, Tone};
use gtk4 as gtk;
use gtk4::prelude::*;

use super::name;

/// The CSS class of a colour role, a dye or a chart slot (see the stylesheet's `tints`).
pub(crate) fn tint_class(tint: Tint) -> String {
    match tint {
        Tint::Tone(t) => format!(
            "tone-{}",
            match t {
                Tone::Neutral => "neutral",
                Tone::Ok => "ok",
                Tone::Warn => "warn",
                Tone::Danger => "danger",
                Tone::Info => "info",
                Tone::Accent => "accent",
            }
        ),
        Tint::Dye(d) => format!("dye-{}", dye(d)),
        Tint::Series(s) => format!("series-{}", series(s)),
    }
}

fn dye(d: Dye) -> &'static str {
    d.token()
}

fn series(s: SeriesSlot) -> &'static str {
    s.token()
}

/// The thin bar under a figure.
pub fn meter(view: &Meter) -> gtk::Widget {
    let bar = gtk::ProgressBar::new();
    bar.add_css_class("alder-meter");
    bar.add_css_class(&tint_class(view.tint));
    bar.set_fraction(f64::from(view.value.get()) / 1000.0);
    bar.set_halign(gtk::Align::End);
    bar.set_valign(gtk::Align::Center);
    name(&bar, &view.label);
    bar.upcast()
}

/// The segmented bar of the memory card: segments end to end on a trough. Shares are laid on a
/// hundred equal columns, so a segment is drawn to the nearest per cent.
pub fn segmented_meter(view: &SegmentedMeter) -> gtk::Widget {
    let grid = gtk::Grid::new();
    grid.add_css_class("alder-segbar");
    grid.set_column_homogeneous(true);
    grid.set_hexpand(true);
    grid.set_valign(gtk::Align::Center);
    let mut at: i32 = 0;
    for seg in &view.segments {
        let span = i32::from(seg.share.get() / 10);
        if span == 0 {
            continue;
        }
        let part = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        part.add_css_class("alder-seg");
        part.add_css_class(&tint_class(seg.tint));
        grid.attach(&part, at, 0, span, 1);
        at = at.saturating_add(span);
    }
    // The grid needs its hundred columns even when the segments do not reach them.
    let rest = 100_i32.saturating_sub(at);
    if rest > 0 {
        let pad = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        grid.attach(&pad, at, 0, rest, 1);
    }
    name(&grid, &view.label);
    grid.upcast()
}
