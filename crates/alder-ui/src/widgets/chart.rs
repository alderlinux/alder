//! Charts, drawn with GTK snapshots. Colours are `color.chart` by slot (copper is never data), the
//! guides are the palette's hairlines; strokes, dashes and opacities are the `app.*` tokens.

use alder_tokens::{Rgba, Tokens};
use alder_view::{Chart, CoreGrid, SeriesSlot, StackedChart};
use gtk4 as gtk;
use gtk4::glib;
use gtk4::graphene;
use gtk4::gsk;
use gtk4::prelude::*;
use gtk4::subclass::prelude::*;

use super::{metric, metric_f, name};

/// What one band of a plot is drawn from.
#[derive(Clone, Debug)]
struct Band {
    slot: SeriesSlot,
    /// Each sample as a fraction of the axis, 0 to 1.
    points: Vec<f32>,
    dashed: bool,
    /// Fill opacity of a stacked layer, 0 to 1.
    opacity: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Kind {
    #[default]
    Spark,
    Area,
    Stack,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Spec {
    kind: Kind,
    bands: Vec<Band>,
    guides: Vec<f32>,
}

fn fraction(p: alder_view::Permille) -> f32 {
    f32::from(p.get()) / 1000.0
}

fn gdk(c: Rgba, opacity: f32) -> gtk::gdk::RGBA {
    let ch = |v: u8| f32::from(v) / 255.0;
    gtk::gdk::RGBA::new(ch(c.r), ch(c.g), ch(c.b), ch(c.a) * opacity)
}

mod imp {
    use std::cell::RefCell;

    use super::*;

    #[derive(Default)]
    pub struct Plot {
        pub(crate) spec: RefCell<Spec>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Plot {
        const NAME: &'static str = "AlderPlot";
        type Type = super::Plot;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Plot {}

    impl WidgetImpl for Plot {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let widget = self.obj();
            let (w, h) = (widget.width() as f32, widget.height() as f32);
            if w <= 0.0 || h <= 0.0 {
                return;
            }
            draw(&self.spec.borrow(), widget.color(), w, h, snapshot);
        }
    }
}

glib::wrapper! {
    /// A chart's drawing surface.
    pub struct Plot(ObjectSubclass<imp::Plot>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Plot {
    fn new(spec: Spec, height: i32) -> Self {
        let plot: Self = glib::Object::new();
        *plot.imp().spec.borrow_mut() = spec;
        plot.set_size_request(-1, height);
        plot.set_hexpand(true);
        plot
    }
}

/// Points of a band in widget coordinates, `top` pixels of headroom above the axis' top.
fn coords(points: &[f32], w: f32, h: f32, top: f32) -> Vec<(f32, f32)> {
    let one = [points.first().copied().unwrap_or(0.0); 2];
    let pts = if points.len() == 1 { &one[..] } else { points };
    let last = pts.len().saturating_sub(1).max(1) as f32;
    pts.iter()
        .enumerate()
        .map(|(i, v)| {
            (
                i as f32 / last * w,
                top + (1.0 - v.clamp(0.0, 1.0)) * (h - top),
            )
        })
        .collect()
}

/// The mockup's smoothing: a cubic through each point with tangents from its neighbours.
fn smooth(b: &gsk::PathBuilder, pts: &[(f32, f32)], continue_from_current: bool) {
    let Some(&(x0, y0)) = pts.first() else {
        return;
    };
    if continue_from_current {
        b.line_to(x0, y0);
    } else {
        b.move_to(x0, y0);
    }
    let at = |i: usize| {
        pts.get(i)
            .or_else(|| pts.last())
            .copied()
            .unwrap_or((x0, y0))
    };
    for i in 0..pts.len().saturating_sub(1) {
        let p0 = at(i.saturating_sub(1));
        let (p1, p2, p3) = (at(i), at(i + 1), at(i + 2));
        b.cubic_to(
            p1.0 + (p2.0 - p0.0) / 6.0,
            p1.1 + (p2.1 - p0.1) / 6.0,
            p2.0 - (p3.0 - p1.0) / 6.0,
            p2.1 - (p3.1 - p1.1) / 6.0,
            p2.0,
            p2.1,
        );
    }
}

fn stroke(width: f32, dash: Option<(f32, f32)>) -> gsk::Stroke {
    let s = gsk::Stroke::new(width);
    s.set_line_cap(gsk::LineCap::Round);
    s.set_line_join(gsk::LineJoin::Round);
    if let Some((on, off)) = dash {
        s.set_dash(&[on, off]);
    }
    s
}

fn draw(spec: &Spec, ink: gtk::gdk::RGBA, w: f32, h: f32, snap: &gtk::Snapshot) {
    let Ok(tokens) = Tokens::load() else {
        return;
    };
    // The widget's text colour says which appearance is in use: ink is light on charcoal.
    let dark = ink.red() + ink.green() + ink.blue() > 1.5;
    let palette = if dark { &tokens.dark } else { &tokens.light };
    let colour = |slot: SeriesSlot, opacity: f32| {
        tokens
            .chart
            .colour(slot.token(), dark)
            .map_or(ink, |c| gdk(c, opacity))
    };
    let top = metric_f("chart-top-pad");
    // Guides.
    if !spec.guides.is_empty() {
        let b = gsk::PathBuilder::new();
        for g in &spec.guides {
            let y = h - g * h;
            b.move_to(0.0, y);
            b.line_to(w, y);
        }
        let (name, dash) = if spec.kind == Kind::Stack {
            ("hairline-strong", Some((2.0, 4.0)))
        } else {
            ("hairline", None)
        };
        snap.append_stroke(
            &b.to_path(),
            &stroke(1.0, dash),
            &gdk(palette.get(name), 1.0),
        );
    }
    let full = graphene::Rect::new(0.0, 0.0, w, h);
    match spec.kind {
        Kind::Spark | Kind::Area => {
            for (n, band) in spec.bands.iter().enumerate() {
                let pts = coords(&band.points, w, h, top);
                if pts.is_empty() {
                    continue;
                }
                let line = gsk::PathBuilder::new();
                smooth(&line, &pts, false);
                if spec.kind == Kind::Area && n == 0 && !band.dashed {
                    let fill = gsk::PathBuilder::new();
                    smooth(&fill, &pts, false);
                    fill.line_to(w, h);
                    fill.line_to(0.0, h);
                    fill.close();
                    snap.push_fill(&fill.to_path(), gsk::FillRule::Winding);
                    snap.append_linear_gradient(
                        &full,
                        &graphene::Point::new(0.0, 0.0),
                        &graphene::Point::new(0.0, h),
                        &[
                            gsk::ColorStop::new(0.0, colour(band.slot, metric_f("chart-fill-top"))),
                            gsk::ColorStop::new(
                                1.0,
                                colour(band.slot, metric_f("chart-fill-bottom")),
                            ),
                        ],
                    );
                    snap.pop();
                }
                let (width, dash, opacity) = if band.dashed {
                    (
                        metric_f("chart-stroke") * 0.85,
                        Some((metric_f("chart-dash"), metric_f("chart-dash-gap"))),
                        metric_f("chart-dashed-opacity"),
                    )
                } else {
                    (metric_f("chart-stroke"), None, 1.0)
                };
                snap.append_stroke(
                    &line.to_path(),
                    &stroke(width, dash),
                    &colour(band.slot, opacity),
                );
            }
        }
        Kind::Stack => {
            let len = spec.bands.first().map_or(0, |b| b.points.len());
            let mut below = vec![0.0_f32; len];
            for band in &spec.bands {
                let above: Vec<f32> = below.iter().zip(&band.points).map(|(a, b)| a + b).collect();
                let up = coords(&above, w, h, 0.0);
                let mut down = coords(&below, w, h, 0.0);
                down.reverse();
                if up.is_empty() {
                    continue;
                }
                let b = gsk::PathBuilder::new();
                smooth(&b, &up, false);
                if below.iter().all(|v| *v == 0.0) {
                    b.line_to(w, h);
                    b.line_to(0.0, h);
                } else {
                    smooth(&b, &down, true);
                }
                b.close();
                snap.append_fill(
                    &b.to_path(),
                    gsk::FillRule::Winding,
                    &colour(band.slot, band.opacity),
                );
                below = above;
            }
            if let Some(slot) = spec.bands.first().map(|b| b.slot) {
                let total: Vec<f32> = (0..len)
                    .map(|i| spec.bands.iter().filter_map(|b| b.points.get(i)).sum())
                    .collect();
                let pts = coords(&total, w, h, 0.0);
                if !pts.is_empty() {
                    let line = gsk::PathBuilder::new();
                    smooth(&line, &pts, false);
                    snap.append_stroke(
                        &line.to_path(),
                        &stroke(metric_f("stack-stroke"), None),
                        &colour(slot, 1.0),
                    );
                }
            }
        }
    }
}

fn bands(chart: &Chart) -> Vec<Band> {
    chart
        .lines
        .iter()
        .map(|l| Band {
            slot: l.series.slot,
            points: l.series.points.iter().map(|p| fraction(*p)).collect(),
            dashed: l.dashed,
            opacity: 1.0,
        })
        .collect()
}

fn plot(chart: &Chart, kind: Kind, height: i32) -> gtk::Widget {
    let p = Plot::new(
        Spec {
            kind,
            bands: bands(chart),
            guides: chart.guides.iter().map(|g| fraction(*g)).collect(),
        },
        height,
    );
    name(&p, &chart.label);
    p.upcast()
}

/// A bare line, no axis and no fill: the trace in a card's corner.
pub fn sparkline(view: &Chart) -> gtk::Widget {
    plot(view, Kind::Spark, metric("spark-height"))
}

/// A line over a soft gradient fill, with optional guides and dashed second lines.
pub fn area(view: &Chart) -> gtk::Widget {
    plot(view, Kind::Area, metric("chart-height"))
}

/// Layers of one hue, each on top of the sum below it, under a line for the total.
pub fn stacked_area(view: &StackedChart) -> gtk::Widget {
    let p = Plot::new(
        Spec {
            kind: Kind::Stack,
            bands: view
                .layers
                .iter()
                .map(|l| Band {
                    slot: l.series.slot,
                    points: l.series.points.iter().map(|p| fraction(*p)).collect(),
                    dashed: false,
                    opacity: fraction(l.opacity),
                })
                .collect(),
            guides: view.guides.iter().map(|g| fraction(*g)).collect(),
        },
        metric("chart-height"),
    );
    name(&p, &view.label);
    p.upcast()
}

/// The processor's cores as small cards: name and mark on the left, the load on the right, the
/// recent load along the foot.
pub fn core_grid(view: &CoreGrid) -> gtk::Widget {
    let grid = gtk::Grid::new();
    grid.set_row_spacing(metric("core-gap") as u32);
    grid.set_column_spacing(metric("core-gap") as u32);
    grid.set_column_homogeneous(true);
    let columns = i32::from(view.columns.max(1));
    for (i, core) in view.cores.iter().enumerate() {
        let card = gtk::Overlay::new();
        card.add_css_class("alder-core");
        let trace = Chart {
            label: core.label.clone(),
            lines: vec![alder_view::Line {
                series: core.history.clone(),
                dashed: false,
            }],
            guides: vec![],
        };
        let p = Plot::new(
            Spec {
                kind: Kind::Area,
                bands: bands(&trace),
                guides: vec![],
            },
            metric("core-spark-height"),
        );
        p.set_valign(gtk::Align::End);
        card.set_child(Some(&p));
        let top = gtk::Box::new(gtk::Orientation::Horizontal, metric("row-pad") - 4);
        top.add_css_class("alder-core-top");
        top.set_valign(gtk::Align::Start);
        top.append(&gtk::Label::new(Some(core.name.as_str())));
        if let Some(m) = &core.mark {
            top.append(&super::chip(m));
        }
        let load = gtk::Label::new(Some(core.load.as_str()));
        load.add_css_class("alder-core-load");
        load.set_hexpand(true);
        load.set_xalign(1.0);
        top.append(&load);
        card.add_overlay(&top);
        name(&card, &core.label);
        let at = i32::try_from(i).unwrap_or(0);
        grid.attach(&card, at % columns, at / columns, 1, 1);
    }
    name(&grid, &view.label);
    grid.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_samples_and_one_sample_make_no_panic() {
        assert!(coords(&[], 100.0, 50.0, 2.0).is_empty());
        let one = coords(&[0.5], 100.0, 50.0, 2.0);
        assert_eq!(one.len(), 2);
        assert_eq!(one.first().map(|p| p.0), Some(0.0));
        assert_eq!(one.get(1).map(|p| p.0), Some(100.0));
        let two = coords(&[0.0, 1.0], 100.0, 50.0, 0.0);
        assert_eq!(two, vec![(0.0, 50.0), (100.0, 0.0)]);
    }

    #[test]
    fn out_of_range_samples_stay_inside_the_plot() {
        for (_, y) in coords(&[-1.0, 2.0], 10.0, 10.0, 0.0) {
            assert!((0.0..=10.0).contains(&y));
        }
    }
}
