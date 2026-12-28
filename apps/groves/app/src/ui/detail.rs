//! Presenting telemetry readings: usage notes, sparklines (for both overview cards and the
//! detail view) and proportion bars.

use groves_model::stats::MemoryLimit;
use gtk4 as gtk;
use gtk4::prelude::*;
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

/// A line of recent samples, `0.0..=1.0`, drawn in the widget's foreground colour (`@alder-ok` on
/// the detail view or `@alder-grove-<dye>` on overview cards).
#[derive(Clone)]
pub struct Spark {
    pub area: gtk::DrawingArea,
    data: Rc<RefCell<Vec<f64>>>,
}

impl Spark {
    /// Detail-page sparkline: a crisp line beside the large metric value.
    pub fn new() -> Self {
        Self::build(72, 28, false, false)
    }

    /// Compact card sparkline: smooth line with soft gradient area fill and a trailing dot.
    pub fn card() -> Self {
        Self::build(0, 20, true, true)
    }

    fn build(width: i32, height: i32, expand: bool, area_fill: bool) -> Self {
        let data: Rc<RefCell<Vec<f64>>> = Rc::default();
        let mut builder = gtk::DrawingArea::builder()
            .visible(false)
            .content_height(height)
            .hexpand(expand);
        if width > 0 {
            builder = builder.content_width(width);
        }
        let area = builder.build();
        area.add_css_class("groves-spark");
        let d = data.clone();
        area.set_draw_func(move |a, cr, w, h| {
            let points = d.borrow();
            if points.len() < 2 {
                return;
            }
            let c = a.color();
            let (r, g, b, alpha) = (
                f64::from(c.red()),
                f64::from(c.green()),
                f64::from(c.blue()),
                f64::from(c.alpha()),
            );
            let (w, h) = (f64::from(w), f64::from(h));
            let pad_end = if area_fill { 3.0 } else { 0.0 };
            let usable_w = (w - pad_end).max(1.0);
            let step = usable_w / f64::from(u32::try_from(points.len() - 1).unwrap_or(1).max(1));
            let coords: Vec<(f64, f64)> = points
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    let x = step * f64::from(u32::try_from(i).unwrap_or(0));
                    let y = (h - 2.5) - v.clamp(0.0, 1.0) * (h - 5.0);
                    (x, y)
                })
                .collect();
            if area_fill {
                let grad = gtk::cairo::LinearGradient::new(0.0, 0.0, 0.0, h);
                grad.add_color_stop_rgba(0.0, r, g, b, alpha * 0.28);
                grad.add_color_stop_rgba(1.0, r, g, b, alpha * 0.01);
                if let Some(&(x0, y0)) = coords.first() {
                    cr.move_to(x0, y0);
                    for &(x, y) in coords.iter().skip(1) {
                        cr.line_to(x, y);
                    }
                    if let Some(&(xn, _)) = coords.last() {
                        cr.line_to(xn, h);
                        cr.line_to(x0, h);
                    }
                    cr.close_path();
                    #[expect(
                        clippy::let_underscore_must_use,
                        reason = "a failed draw leaves the widget blank"
                    )]
                    let _ = cr.set_source(&grad);
                    #[expect(
                        clippy::let_underscore_must_use,
                        reason = "a failed draw leaves the widget blank"
                    )]
                    let _ = cr.fill();
                }
            }
            cr.set_source_rgba(r, g, b, alpha);
            cr.set_line_width(if area_fill { 1.5 } else { 1.6 });
            cr.set_line_cap(gtk::cairo::LineCap::Round);
            cr.set_line_join(gtk::cairo::LineJoin::Round);
            for (i, &(x, y)) in coords.iter().enumerate() {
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
            if area_fill && let Some(&(xn, yn)) = coords.last() {
                cr.arc(xn, yn, 2.2, 0.0, std::f64::consts::TAU);
                #[expect(
                    clippy::let_underscore_must_use,
                    reason = "a failed draw leaves the widget blank"
                )]
                let _ = cr.fill();
            }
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

/// A thin capsule progress bar drawn in the widget's foreground colour.
#[derive(Clone)]
pub struct Bar {
    pub area: gtk::DrawingArea,
    fraction: Rc<RefCell<f64>>,
}

impl Bar {
    /// Detail-page disk split bar (`6px`).
    pub fn new() -> Self {
        Self::with_height(6)
    }

    /// Compact inline memory bar on overview cards (`4px`).
    pub fn compact() -> Self {
        Self::with_height(4)
    }

    fn with_height(height: i32) -> Self {
        let fraction = Rc::new(RefCell::new(0.0));
        let area = gtk::DrawingArea::builder()
            .visible(false)
            .content_height(height)
            .hexpand(true)
            .build();
        area.add_css_class("groves-spark");
        let f = fraction.clone();
        area.set_draw_func(move |a, cr, w, h| {
            let c = a.color();
            let (w, h) = (f64::from(w), f64::from(h));
            if w <= h {
                return;
            }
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
                0.20,
            );
            track(cr, 0.0, w);
            #[expect(
                clippy::let_underscore_must_use,
                reason = "a failed draw leaves the widget blank"
            )]
            let _ = cr.fill();
            let share: f64 = *f.borrow();
            if share <= 0.0 {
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
