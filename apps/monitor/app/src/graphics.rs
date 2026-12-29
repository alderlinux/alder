//! Graphics (14g): GPU use area chart with optional dashed video-memory trace
//! (only when a denominator is present), summary figures, DRM client rows
//! (shell, KWin, apps and groves), and the shared-memory note on positive
//! evidence only.
use alder_monitor_model::{
    OverviewView,
    graphics::{GraphicsChart, GraphicsFigures, GraphicsPage},
};
use alder_ui::widgets;
use alder_view::{SeriesSlot, ViewError};
use libadwaita::{glib::markup_escape_text, gtk, prelude::*};

use crate::overview::{column, heading, icon, label, line, marker, temperature};

pub struct Page {
    pub root: gtk::ScrolledWindow,
    body: gtk::Box,
}

impl Page {
    pub fn new(view: &OverviewView) -> Result<Self, ViewError> {
        let body = column("overview");
        let root = gtk::ScrolledWindow::builder().child(&body).build();
        let this = Self { root, body };
        this.update(view)?;
        Ok(this)
    }

    pub fn update(&self, view: &OverviewView) -> Result<(), ViewError> {
        let page = view.graphics_page.as_ref().map_err(Clone::clone)?;
        while let Some(child) = self.body.first_child() {
            self.body.remove(&child);
        }
        let Some(page) = page else {
            return Ok(());
        };
        let header = heading(
            view,
            "monitor",
            "Graphics",
            &markup_escape_text(page.headline.as_str()),
        )?;
        self.body.append(&header);
        if let Some(plot) = &page.chart {
            self.body.append(&chart(plot));
        }
        self.body.append(&stats(&page.figures));
        if !page.users.is_empty() {
            self.body.append(&users(page));
        }
        if let Some(note) = &page.shared_memory_note {
            self.body.append(&shared_note(note.text.as_str())?);
        }
        Ok(())
    }
}

fn chart(view: &GraphicsChart) -> gtk::Box {
    let card = column("transfer-chart");
    card.add_css_class("panel");
    let legend = line("transfer-legend");
    let gpu_key = line("key");
    gpu_key.append(&marker(SeriesSlot::Graphics));
    gpu_key.append(&label("Graphics", "secondary"));
    gpu_key.append(&label(&view.busy.to_string(), "strong"));
    legend.append(&gpu_key);
    // Dashed video-memory legend item ONLY when the dashed trace is rendered (MN2).
    if let Some(vram) = view.video_memory {
        let mem_key = line("key");
        mem_key.append(&label("– –", "faint"));
        mem_key.append(&label("Video memory", "secondary"));
        mem_key.append(&label(&vram.to_string(), "strong"));
        legend.append(&mem_key);
    }
    let caption = label("Last minute", "faint");
    caption.set_xalign(1.0);
    caption.set_hexpand(true);
    legend.append(&caption);
    card.append(&legend);
    let plot = gtk::Overlay::new();
    plot.add_css_class("plot");
    plot.set_child(Some(&widgets::area(&view.chart)));
    for (tick_text, align) in [("100%", gtk::Align::Start), ("50%", gtk::Align::Center)] {
        let tick = label(tick_text, "faint");
        tick.set_valign(align);
        tick.set_halign(gtk::Align::Start);
        plot.add_overlay(&tick);
    }
    card.append(&plot);
    let when = line("when");
    let since = label(view.since.as_str(), "faint");
    since.set_hexpand(true);
    when.append(&since);
    when.append(&label("now", "faint"));
    card.append(&when);
    card
}

fn stats(figures: &GraphicsFigures) -> gtk::Box {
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
    add("IN USE", figures.in_use.to_string(), None);
    if let Some(mem) = figures.memory {
        let sub = match (mem.total, mem.shared) {
            (Some(total), true) if total.unit == mem.used.unit => {
                Some(format!("of {} shared", total.amount))
            }
            (Some(total), true) => Some(format!("of {total} shared")),
            (Some(total), false) if total.unit == mem.used.unit => {
                Some(format!("of {}", total.amount))
            }
            (Some(total), false) => Some(format!("of {total}")),
            (None, true) => Some("shared".to_owned()),
            (None, false) => None,
        };
        add("MEMORY", mem.used.to_string(), sub);
    }
    if let Some(speed) = figures.speed {
        let value = format!("{:.1} GHz", f64::from(speed.get()) / 1000.0);
        let sub = figures
            .max_speed
            .map(|m| format!("of {:.1}", f64::from(m.get()) / 1000.0));
        add("SPEED", value, sub);
    }
    if let Some(t) = figures.temperature {
        add("TEMPERATURE", temperature(t.get()), None);
    }
    if let Some(driver) = &figures.driver {
        add(
            "DRIVER",
            driver.as_str().to_owned(),
            figures.kernel.as_ref().map(|k| k.as_str().to_owned()),
        );
    }
    row
}

fn users(page: &GraphicsPage) -> gtk::Box {
    let section = column("graphics-users");
    let head = line("network-head");
    let title = label("USING THE GRAPHICS", "eyebrow");
    title.set_hexpand(true);
    head.append(&title);
    for col in ["GRAPHICS", "MEMORY"] {
        let heading = label(col, "eyebrow");
        heading.add_css_class("column");
        heading.set_xalign(1.0);
        head.append(&heading);
    }
    section.append(&head);
    let list = column("panel");
    list.add_css_class("storage-list");
    for user in &page.users {
        let usage = widgets::usage_row(&user.row, false);
        if let Some(name) = &user.desktop_icon {
            let row = line("desktop-app");
            row.append(&gtk::Image::from_icon_name(name.as_str()));
            usage.set_hexpand(true);
            row.append(&usage);
            list.append(&row);
        } else {
            list.append(&usage);
        }
    }
    section.append(&list);
    section
}

fn shared_note(text: &str) -> Result<gtk::Box, ViewError> {
    let band = line("info-band");
    let glyph = icon("info")?;
    glyph.set_valign(gtk::Align::Center);
    band.append(&glyph);
    let caption = label(text, "secondary");
    caption.set_wrap(true);
    caption.set_hexpand(true);
    band.append(&caption);
    Ok(band)
}
