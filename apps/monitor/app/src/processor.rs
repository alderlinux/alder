//! Processor (14d). The kit draws both the stacked layers and the core grid.
use crate::overview::{column, heading, label, line, marker, quota, temperature};
use alder_monitor_model::{
    Headline, OverviewView,
    processor::{Affinity, ProcessorPage},
};
use alder_proc::GroupKey;
use alder_tokens::Tokens;
use alder_ui::widgets;
use alder_view::{Label, Layer, Permille, SeriesSlot, StackedChart, ViewError};
use libadwaita::{glib::markup_escape_text, gtk, prelude::*};

pub struct Page {
    pub root: gtk::ScrolledWindow,
    body: gtk::Box,
    fill: f32,
}

impl Page {
    pub fn new(view: &OverviewView) -> Result<Self, ViewError> {
        let body = column("overview");
        let root = gtk::ScrolledWindow::builder().child(&body).build();
        let fill = Tokens::load()
            .ok()
            .and_then(|t| t.app("chart-fill-top"))
            .ok_or(ViewError::OutOfRange)?;
        let this = Self { root, body, fill };
        this.update(view)?;
        Ok(this)
    }

    pub fn update(&self, view: &OverviewView) -> Result<(), ViewError> {
        let page = view.cpu_page.as_ref().map_err(Clone::clone)?;
        let cpu = &view.processor;
        let mut summary = match &view.footer.processor {
            Some(name) => format!("{}-core {}.", cpu.cores, markup_escape_text(name.as_str())),
            None => format!("{} logical cores.", cpu.cores),
        };
        if let Headline::Building { grove, .. } = &view.headline
            && let Some(band) = page
                .bands
                .iter()
                .find(|b| matches!(&b.key, GroupKey::Grove(k) if k == grove))
        {
            summary.push_str(&format!(
                " The build in <b>{}</b> is using {} of the processor.",
                markup_escape_text(grove.as_str()),
                band.load
            ));
        }
        let header = heading(view, "cpu", "Processor", &summary)?;
        let chart = chart(view, page, self.fill)?;
        while let Some(child) = self.body.first_child() {
            self.body.remove(&child);
        }
        self.body.append(&header);
        if let Some(chart) = chart {
            self.body.append(&chart);
        }
        self.body.append(&stats(view, page));
        if !page.grid.cores.is_empty() {
            let title = line("core-title");
            let cores = label("CORES", "eyebrow");
            cores.set_hexpand(true);
            title.append(&cores);
            if let Some(affinity) = &page.affinity {
                let caption = match affinity {
                    Affinity::Restricted { chip, numbers } => {
                        title.append(&widgets::chip(chip));
                        format!("runs on cores {}", numbers.as_str())
                    }
                    Affinity::Quota { grove, limit } => format!(
                        "{} may use the time of {} cores, on any of them",
                        grove.as_str(),
                        quota(*limit)
                    ),
                };
                let note = label(&caption, "secondary");
                note.set_wrap(true);
                title.append(&note);
            }
            self.body.append(&title);
            self.body.append(&widgets::core_grid(&page.grid));
        }
        Ok(())
    }
}

fn chart(
    view: &OverviewView,
    page: &ProcessorPage,
    fill: f32,
) -> Result<Option<gtk::Box>, ViewError> {
    let Some(total) = &view.processor.chart else {
        return Ok(None);
    };
    let card = column("processor-chart");
    card.add_css_class("panel");
    let legend = line("processor-legend");
    let mut layers = Vec::new();
    for band in &page.bands {
        let opacity = match band.key {
            GroupKey::Grove(_) => fill * 2.0,
            GroupKey::App(_) => fill,
            GroupKey::System => fill / 2.0,
        };
        layers.push(Layer {
            series: band.series.clone(),
            opacity: Permille::new((opacity * 1000.0).round() as u16)?,
        });
        let key = line("key");
        let dot = marker(SeriesSlot::Processor);
        dot.set_opacity(f64::from(opacity));
        key.append(&dot);
        if let Some(chip) = &band.chip {
            key.append(&widgets::chip(chip));
        } else {
            key.append(&label(band.series.name.as_str(), "secondary"));
        }
        key.append(&label(&band.load.to_string(), "strong"));
        legend.append(&key);
    }
    let samples = layers
        .first()
        .map(|l| l.series.points.len())
        .or_else(|| total.lines.first().map(|l| l.series.points.len()))
        .unwrap_or_default();
    let plot = if layers.is_empty() {
        legend.append(&label("Total processor use", "secondary"));
        widgets::area(total)
    } else {
        widgets::stacked_area(&StackedChart::new(
            Label::new("Processor use by group, last minute")?,
            layers,
            vec![
                Permille::new(250)?,
                Permille::new(500)?,
                Permille::new(750)?,
            ],
        )?)
    };
    let caption = label("Last minute", "faint");
    caption.set_xalign(1.0);
    caption.set_hexpand(true);
    legend.append(&caption);
    card.append(&legend);
    let axis = gtk::Overlay::new();
    axis.add_css_class("plot");
    axis.set_child(Some(&plot));
    for (percent, align) in [("100%", gtk::Align::Start), ("50%", gtk::Align::Center)] {
        let tick = label(percent, "faint");
        tick.set_valign(align);
        axis.add_overlay(&tick);
    }
    card.append(&axis);
    let when = line("when");
    when.append(&label(&format!("{samples} s ago"), "faint"));
    let event = label(page.annotation.as_ref().map_or("", |v| v.as_str()), "faint");
    event.set_hexpand(true);
    event.set_xalign(0.5);
    when.append(&event);
    when.append(&label("now", "faint"));
    card.append(&when);
    Ok(Some(card))
}

fn stats(view: &OverviewView, page: &ProcessorPage) -> gtk::Box {
    let row = line("stats");
    row.add_css_class("panel");
    row.set_homogeneous(true);
    let add = |name: &str, value: String, sub: Option<String>| {
        let stat = column("stat");
        stat.append(&label(name, "eyebrow"));
        let figure = line("stat-value");
        figure.append(&label(&value, "strong"));
        if let Some(sub) = sub {
            let detail = label(&sub, "secondary");
            detail.set_valign(gtk::Align::End);
            figure.append(&detail);
        }
        stat.append(&figure);
        row.append(&stat);
    };
    let cpu = &view.processor;
    if let Some(busy) = cpu.busy {
        add("IN USE", busy.to_string(), None);
    }
    if let Some(speed) = cpu.speed {
        add(
            "SPEED",
            format!("{:.1} GHz", f64::from(speed.get()) / 1000.0),
            page.max_speed
                .map(|v| format!("of {:.1}", f64::from(v.get()) / 1000.0)),
        );
    }
    if let Some(t) = cpu.temperature {
        add("TEMPERATURE", temperature(t.get()), None);
    }
    add(
        "PROCESSES",
        page.processes.to_string(),
        page.threads.map(|n| format!("{n} threads")),
    );
    if let Some(up) = page.uptime {
        add("UP", up.to_string(), None);
    }
    row
}
