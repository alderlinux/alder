//! Presenting the detail view’s readings: usage notes, sparklines and the disk bar.

use groves_model::stats::MemoryLimit;
use relm4::gtk;
use relm4::gtk::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

/// Keep a distinct measurement next to the configured limit, not the same limit twice.
pub(super) fn show_memory_note(measured: Option<MemoryLimit>, configured: Option<u64>) -> bool {
    match measured {
        Some(MemoryLimit::Bytes(bytes)) => configured != Some(bytes),
        Some(MemoryLimit::Unlimited) => configured.is_some(),
        Some(MemoryLimit::Unknown) | None => false,
    }
}

/// A line of recent samples, `0.0..=1.0`, in the widget's text colour.
#[derive(Clone)]
pub struct Spark {
    pub area: gtk::DrawingArea,
    data: Rc<RefCell<Vec<f64>>>,
}

impl Spark {
    pub fn new() -> Self {
        let data: Rc<RefCell<Vec<f64>>> = Rc::default();
        let area = gtk::DrawingArea::builder()
            .visible(false)
            .content_width(72)
            .content_height(28)
            .build();
        area.add_css_class("groves-spark");
        let d = data.clone();
        area.set_draw_func(move |a, cr, w, h| {
            let points = d.borrow();
            let c = a.color();
            cr.set_source_rgba(
                f64::from(c.red()),
                f64::from(c.green()),
                f64::from(c.blue()),
                f64::from(c.alpha()),
            );
            cr.set_line_width(1.6);
            cr.set_line_join(gtk::cairo::LineJoin::Round);
            let (w, h) = (f64::from(w), f64::from(h));
            if points.len() < 2 {
                return;
            }
            let step = w / f64::from(u32::try_from(points.len() - 1).unwrap_or(1).max(1));
            for (i, v) in points.iter().enumerate() {
                let x = step * f64::from(u32::try_from(i).unwrap_or(0));
                let y = (h - 2.0) - v.clamp(0.0, 1.0) * (h - 4.0);
                if i == 0 {
                    cr.move_to(x, y);
                } else {
                    cr.line_to(x, y);
                }
            }
            #[expect(
                clippy::let_underscore_must_use,
                reason = "a failed draw leaves the widget blank"
            )]
            let _ = cr.stroke();
        });
        Self { area, data }
    }

    /// Replace the samples and redraw.
    pub fn set(&self, values: Vec<f64>) {
        self.area.set_visible(values.len() >= 2);
        if *self.data.borrow() != values {
            *self.data.borrow_mut() = values;
            self.area.queue_draw();
        }
    }
}

/// A thin two-part bar: the grove's own share against the whole.
#[derive(Clone)]
pub struct Bar {
    pub area: gtk::DrawingArea,
    fraction: Rc<RefCell<f64>>,
}

impl Bar {
    pub fn new() -> Self {
        let fraction = Rc::new(RefCell::new(0.0));
        let area = gtk::DrawingArea::builder()
            .content_height(6)
            .hexpand(true)
            .build();
        area.add_css_class("groves-spark");
        let f = fraction.clone();
        area.set_draw_func(move |a, cr, w, h| {
            let c = a.color();
            let (w, h) = (f64::from(w), f64::from(h));
            let r = h / 2.0;
            let track = |cr: &gtk::cairo::Context, x: f64, width: f64| {
                cr.new_sub_path();
                cr.arc(
                    x + r,
                    r,
                    r,
                    std::f64::consts::FRAC_PI_2,
                    3.0 * std::f64::consts::FRAC_PI_2,
                );
                cr.arc(
                    x + width - r,
                    r,
                    r,
                    -std::f64::consts::FRAC_PI_2,
                    std::f64::consts::FRAC_PI_2,
                );
                cr.close_path();
            };
            cr.set_source_rgba(
                f64::from(c.red()),
                f64::from(c.green()),
                f64::from(c.blue()),
                0.22,
            );
            track(cr, 0.0, w);
            #[expect(
                clippy::let_underscore_must_use,
                reason = "a failed draw leaves the widget blank"
            )]
            let _ = cr.fill();
            let share: f64 = *f.borrow();
            if share == 0.0 {
                return;
            }
            let part = (w * share.clamp(0.0, 1.0)).max(h);
            cr.set_source_rgba(
                f64::from(c.red()),
                f64::from(c.green()),
                f64::from(c.blue()),
                f64::from(c.alpha()),
            );
            track(cr, 0.0, part.min(w));
            #[expect(
                clippy::let_underscore_must_use,
                reason = "a failed draw leaves the widget blank"
            )]
            let _ = cr.fill();
        });
        Self { area, fraction }
    }

    pub fn set(&self, share: Option<f64>) {
        self.area.set_visible(share.is_some());
        let Some(fraction) = share else { return };
        if (*self.fraction.borrow() - fraction).abs() > f64::EPSILON {
            *self.fraction.borrow_mut() = fraction;
            self.area.queue_draw();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn show_memory_note_keeps_different_readings_but_not_duplicate_limits() {
        let measured = Some(MemoryLimit::Bytes(2048));
        assert!(show_memory_note(measured, None));
        assert!(show_memory_note(measured, Some(1024)));
        assert!(!show_memory_note(measured, Some(2048)));
        assert!(show_memory_note(Some(MemoryLimit::Unlimited), Some(1024)));
        assert!(!show_memory_note(Some(MemoryLimit::Unlimited), None));
        assert!(!show_memory_note(Some(MemoryLimit::Unknown), Some(1024)));
        assert!(!show_memory_note(None, None));
    }
}
