//! Storage (14h): the transfers chart, the mounted drives and who is writing.
//! Monitor never ejects or formats.
use alder_monitor_model::{
    OverviewView,
    storage::{DriveRow, TransferChart, Writer},
};
use alder_ui::widgets;
use alder_view::{SeriesSlot, ViewError};
use libadwaita::{glib::markup_escape_text, gtk, prelude::*};

use crate::overview::{column, heading, icon, label, line, marker};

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
        let page = view.storage_page.as_ref().map_err(Clone::clone)?;
        let header = heading(
            view,
            "hard-drive",
            "Storage",
            &markup_escape_text(page.headline.as_str()),
        )?;
        while let Some(child) = self.body.first_child() {
            self.body.remove(&child);
        }
        self.body.append(&header);
        match &page.chart {
            Some(chart) => self.body.append(&transfers(chart)),
            None => self
                .body
                .append(&label("Disk activity is not measured yet.", "secondary")),
        }
        if !page.drives.is_empty() {
            self.body.append(&title("DRIVES"));
            let list = column("panel");
            list.add_css_class("storage-list");
            for d in &page.drives {
                list.append(&drive(d));
            }
            self.body.append(&list);
            self.body.append(&key());
        }
        if !page.writers.is_empty() {
            self.body.append(&title("WRITING THE MOST"));
            let list = column("panel");
            list.add_css_class("storage-list");
            for w in &page.writers {
                list.append(&writer(w)?);
            }
            self.body.append(&list);
        }
        Ok(())
    }
}

fn title(text: &str) -> gtk::Box {
    let row = line("storage-head");
    row.append(&label(text, "eyebrow"));
    row
}

fn transfers(view: &TransferChart) -> gtk::Box {
    let card = column("transfer-chart");
    card.add_css_class("panel");
    let legend = line("transfer-legend");
    for (name, value, filled) in [
        ("Writing", &view.writing, true),
        ("Reading", &view.reading, false),
    ] {
        let key = line("key");
        if filled {
            key.append(&marker(SeriesSlot::Storage));
        } else {
            key.append(&label("– –", "faint"));
        }
        key.append(&label(name, "secondary"));
        key.append(&label(value.as_ref().map_or("—", |v| v.as_str()), "strong"));
        legend.append(&key);
    }
    let caption = label("Last minute", "faint");
    caption.set_xalign(1.0);
    caption.set_hexpand(true);
    legend.append(&caption);
    card.append(&legend);
    let plot = gtk::Overlay::new();
    plot.add_css_class("plot");
    plot.set_child(Some(&widgets::area(&view.chart)));
    for (text, align) in [
        (&view.top, gtk::Align::Start),
        (&view.middle, gtk::Align::Center),
    ] {
        let tick = label(text.as_str(), "faint");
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

fn drive(view: &DriveRow) -> gtk::Box {
    let row = line("drive");
    row.append(&widgets::icon(&view.icon));
    let words = column("drive-words");
    words.set_hexpand(true);
    words.append(&label(view.title.as_str(), "strong"));
    words.append(&label(view.detail.as_str(), "secondary"));
    words.append(&widgets::segmented_meter(&view.meter));
    row.append(&words);
    let figures = column("drive-figures");
    figures.set_valign(gtk::Align::Center);
    for (text, class) in [(&view.free, "strong"), (&view.note, "secondary")] {
        let figure = label(text.as_str(), class);
        figure.set_xalign(1.0);
        figures.append(&figure);
    }
    row.append(&figures);
    row.update_property(&[gtk::accessible::Property::Label(&format!(
        "{}, {}, {}, {}",
        view.title.as_str(),
        view.detail.as_str(),
        view.free.as_str(),
        view.note.as_str()
    ))]);
    row
}

fn key() -> gtk::Box {
    let row = line("drive-key");
    for (name, opacity) in [("Used", 1.0), ("Free", 0.2)] {
        let item = line("key");
        let dot = marker(SeriesSlot::Storage);
        dot.set_opacity(opacity);
        item.append(&dot);
        item.append(&label(name, "secondary"));
        row.append(&item);
    }
    row
}

fn writer(view: &Writer) -> Result<gtk::Box, ViewError> {
    let row = line("writer");
    row.append(&icon("hard-drive")?);
    let name = line("writer-name");
    name.set_hexpand(true);
    name.append(&label(view.name.as_str(), "secondary"));
    if let Some(chip) = &view.chip {
        name.append(&widgets::chip(chip));
    }
    row.append(&name);
    row.append(&label(view.rate.as_str(), "strong"));
    row.update_property(&[gtk::accessible::Property::Label(view.label.as_str())]);
    Ok(row)
}
