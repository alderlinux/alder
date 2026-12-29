//! Memory (14f): stacked Apps, Groves and System usage over the last minute,
//! five memory figures, biggest users by charged bytes, and groves against
//! their reported limits.
use alder_monitor_model::{
    OverviewView,
    memory::{GroveMemory, GroveMemoryUse, MemoryChart, MemoryFigures, MemoryPage, MemoryPressure},
};
use alder_tokens::Tokens;
use alder_ui::widgets::{self, MonogramSize};
use alder_view::{Label, Layer, Permille, SeriesSlot, StackedChart, ViewError};
use libadwaita::{glib::markup_escape_text, gtk, prelude::*};

use crate::overview::{column, heading, label, line, marker};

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
        let page = view.memory_page.as_ref().map_err(Clone::clone)?;
        let summary = headline(page);
        let header = heading(view, "memory-stick", "Memory", &summary)?;
        let plot = page
            .chart
            .as_ref()
            .map(|c| chart(c, self.fill))
            .transpose()?;
        let figures = stats(&page.figures);
        let columns = lists(page);
        while let Some(child) = self.body.first_child() {
            self.body.remove(&child);
        }
        self.body.append(&header);
        if let Some(plot) = plot {
            self.body.append(&plot);
        }
        self.body.append(&figures);
        self.body.append(&columns);
        Ok(())
    }
}

fn headline(page: &MemoryPage) -> String {
    let h = &page.headline;
    let mut parts = Vec::new();
    if let Some(in_use) = h.in_use {
        parts.push(format!("{in_use} is in use."));
    }
    if let Some((grove, held)) = &h.building_grove {
        parts.push(format!(
            "The build in <b>{}</b> holds {held} of it; {} is free for anything else.",
            markup_escape_text(grove.as_str()),
            h.available
        ));
    } else {
        parts.push(format!("{} is free.", h.available));
    }
    parts.join(" ")
}

fn chart(view: &MemoryChart, fill: f32) -> Result<gtk::Box, ViewError> {
    let card = column("processor-chart");
    card.add_css_class("panel");
    let legend = line("processor-legend");
    let app_op = (fill * 3.0).min(1.0);
    let grove_op = (fill * 2.0).min(1.0);
    let sys_op = fill;
    let plot = if let Some(split) = &view.split {
        for (band, opacity) in [
            (&split.apps, app_op),
            (&split.groves, grove_op),
            (&split.system, sys_op),
        ] {
            let key = line("key");
            let dot = marker(SeriesSlot::Memory);
            dot.set_opacity(f64::from(opacity));
            key.append(&dot);
            key.append(&label(band.name.as_str(), "secondary"));
            key.append(&label(&band.current.to_string(), "strong"));
            legend.append(&key);
        }
        // Bottom-to-top: System (lightest), Groves (middle), Apps (strongest).
        let layers = [
            (&split.system.series, sys_op),
            (&split.groves.series, grove_op),
            (&split.apps.series, app_op),
        ]
        .into_iter()
        .map(|(series, opacity)| {
            Ok(Layer {
                series: series.clone(),
                opacity: Permille::new((opacity * 1000.0).round() as u16)?,
            })
        })
        .collect::<Result<Vec<_>, ViewError>>()?;
        widgets::stacked_area(&StackedChart::new(
            Label::new("Memory use by Apps, Groves and System, last minute")?,
            layers,
            vec![
                Permille::new(250)?,
                Permille::new(500)?,
                Permille::new(750)?,
            ],
        )?)
    } else {
        let key = line("key");
        key.append(&marker(SeriesSlot::Memory));
        key.append(&label("In use", "secondary"));
        legend.append(&key);
        widgets::area(&view.total)
    };
    let caption = label("Last minute", "faint");
    caption.set_xalign(1.0);
    caption.set_hexpand(true);
    legend.append(&caption);
    card.append(&legend);
    let axis = gtk::Overlay::new();
    axis.add_css_class("plot");
    axis.set_child(Some(&plot));
    for (text, align) in [
        (view.top.to_string(), gtk::Align::Start),
        (view.middle.to_string(), gtk::Align::Center),
    ] {
        let tick = label(&text, "faint");
        tick.set_valign(align);
        tick.set_halign(gtk::Align::Start);
        axis.add_overlay(&tick);
    }
    card.append(&axis);
    let when = line("when");
    when.append(&label(view.since.as_str(), "faint"));
    let event = label(view.annotation.as_ref().map_or("", |v| v.as_str()), "faint");
    event.set_hexpand(true);
    event.set_xalign(0.5);
    when.append(&event);
    when.append(&label("now", "faint"));
    card.append(&when);
    Ok(card)
}

fn stats(figures: &MemoryFigures) -> gtk::Box {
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
    if let Some(in_use) = figures.in_use {
        let total = if in_use.unit == figures.total.unit {
            format!("of {}", figures.total.amount)
        } else {
            format!("of {}", figures.total)
        };
        add("IN USE", in_use.to_string(), Some(total));
    }
    add("AVAILABLE", figures.available.to_string(), None);
    add(
        "CACHE",
        figures.cache.to_string(),
        Some("can be freed".to_owned()),
    );
    if let Some(swap) = figures.compressed_swap {
        let sub = match swap.swap_total {
            Some(total) if total.unit == swap.compressed.unit => format!("of {}", total.amount),
            Some(total) => format!("of {total}"),
            None => format!("{} stored", swap.stored),
        };
        add("COMPRESSED SWAP", swap.compressed.to_string(), Some(sub));
    }
    if let Some(pressure) = figures.pressure {
        let value = match pressure {
            MemoryPressure::None => "None".to_owned(),
            MemoryPressure::Some(p) => p.to_string(),
        };
        add("PRESSURE", value, None);
    }
    row
}

fn lists(page: &MemoryPage) -> gtk::Grid {
    let grid = gtk::Grid::builder().column_homogeneous(true).build();
    let left = column("consumers");
    let head = line("group-title");
    let title = label("USING THE MOST", "eyebrow");
    title.set_hexpand(true);
    head.append(&title);
    let col = label("MEMORY", "eyebrow");
    col.set_xalign(1.0);
    col.add_css_class("figure-title");
    head.append(&col);
    left.append(&head);
    let users_panel = column("panel");
    if page.users.is_empty() {
        users_panel.append(&label("No memory usage readings", "secondary"));
    }
    for user in &page.users {
        let usage = widgets::usage_row(&user.row, false);
        if let Some(name) = &user.desktop_icon {
            let row = line("desktop-app");
            row.append(&gtk::Image::from_icon_name(name.as_str()));
            usage.set_hexpand(true);
            row.append(&usage);
            users_panel.append(&row);
        } else {
            users_panel.append(&usage);
        }
    }
    left.append(&users_panel);
    grid.attach(&left, 0, 0, 3, 1);

    let right = column("details");
    let ghead = line("group-title");
    ghead.append(&label("GROVES AGAINST THEIR LIMITS", "eyebrow"));
    right.append(&ghead);
    let groves_panel = column("panel");
    for grove in &page.groves {
        groves_panel.append(&grove_row(grove));
    }
    if let Some(empty) = &page.groves_empty {
        groves_panel.append(&widgets::empty_state(empty, |_| {}));
    }
    right.append(&groves_panel);
    grid.attach(&right, 3, 0, 2, 1);
    grid
}

fn grove_row(grove: &GroveMemory) -> gtk::Box {
    let body = column("grove");
    let top = line("grove-name");
    top.append(&widgets::monogram(
        grove.monogram,
        grove.dye,
        MonogramSize::Small,
    ));
    let name = label(grove.key.as_str(), "strong");
    name.set_hexpand(true);
    top.append(&name);
    if let Some(usage) = &grove.usage {
        match usage {
            GroveMemoryUse::Limited { used, limit, .. } => {
                top.append(&label(&used.to_string(), "secondary"));
                top.append(&label(&format!("of {limit}"), "faint"));
            }
            GroveMemoryUse::Unlimited { used, .. } => {
                top.append(&label(&used.to_string(), "secondary"));
                top.append(&label("no limit", "faint"));
            }
        }
    }
    body.append(&top);
    if let Some(usage) = &grove.usage {
        let (meter, explanation) = match usage {
            GroveMemoryUse::Limited {
                meter, explanation, ..
            }
            | GroveMemoryUse::Unlimited {
                meter, explanation, ..
            } => (meter, explanation),
        };
        if let Some(m) = meter {
            let bar = widgets::meter(m);
            bar.set_halign(gtk::Align::Fill);
            bar.add_css_class("memory-limit-bar");
            body.append(&bar);
        }
        let note = label(explanation.as_str(), "faint");
        note.set_wrap(true);
        note.add_css_class("memory-limit-note");
        body.append(&note);
    }
    body
}
