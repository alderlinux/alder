//! The two columns below the machine cards.
use alder_apps::open::{Launch, Launcher};
use alder_apps_gio::GioLauncher;
use alder_domain::AppId;
use alder_monitor_model::{Consumer, Detail, GroveView, Laptop, MemoryUse, OverviewView};
use alder_ui::widgets::{self, MonogramSize};
use alder_view::{
    Chip, Figure, IconName, Label, Lead, Level, Meter, RowId, Text, UsageRow, ViewError,
};
use libadwaita::{gtk, prelude::*};

use crate::overview::{column, count, icon, label, line, quota, temperature};

fn detail(view: &Detail) -> Option<Text> {
    let mut parts = Vec::new();
    let processes = match view {
        Detail::App {
            tabs,
            windows,
            processes,
        } => {
            if let Some(n) = tabs {
                parts.push(count(*n, "tab"));
            }
            if let Some(n) = windows {
                parts.push(count(*n, "window"));
            }
            processes
        }
        Detail::Grove {
            command,
            busiest,
            idle,
            processes,
        } => {
            if let Some(cmd) = command {
                parts.push(cmd.as_str().to_owned());
            }
            for job in busiest {
                let mut name = job.command.as_str().to_owned();
                if job.count > 1 {
                    name.push_str(&format!(" ×{}", job.count));
                }
                parts.push(name);
            }
            if *idle {
                parts.push("idle".into());
            }
            processes
        }
    };
    if let Some(n) = processes {
        parts.push(format!("{n} processes"));
    }
    (!parts.is_empty()).then(|| Text::new(parts.join(" · ")))
}

fn usage(index: usize, row: &Consumer) -> Result<UsageRow, ViewError> {
    let mut lead = row.lead.clone();
    // The design's app artwork is named by role rather than vendor.
    if let Lead::App(name) = &mut lead {
        match name.as_str() {
            "chrome" => *name = IconName::new("web")?,
            "vscode" => *name = IconName::new("code")?,
            _ => {}
        }
    }
    // An absent reading must not shift the other figure into the wrong column.
    let [processor, memory] = [&row.processor, &row.memory].map(|v| {
        v.clone().unwrap_or_else(|| Figure {
            text: Text::new("—"),
            sub: None,
            meter: None,
            level: Level::Low,
        })
    });
    let detail = detail(&row.detail);
    let label = Label::new(format!(
        "{}: processor {}, memory {}",
        row.title.as_str(),
        processor.text.as_str(),
        memory.text.as_str()
    ))?;
    Ok(UsageRow {
        id: RowId::new(format!("consumer-{index}"))?,
        lead,
        title: row.title.clone(),
        chip: row.chip.clone(),
        detail,
        figures: vec![processor, memory],
        label,
    })
}

fn heading(title: &str) -> gtk::Box {
    let bar = line("group-title");
    let name = label(title, "eyebrow");
    name.set_hexpand(true);
    bar.append(&name);
    bar
}

fn consumers(view: &OverviewView) -> Result<gtk::Box, ViewError> {
    let left = column("consumers");
    let bar = heading("USING THE MOST");
    for title in ["PROCESSOR", "MEMORY"] {
        let name = label(title, "eyebrow");
        name.set_xalign(1.0);
        name.add_css_class("figure-title");
        bar.append(&name);
    }
    left.append(&bar);
    let panel = column("panel");
    match &view.consumers {
        Ok(rows) => {
            if rows.using_most.is_empty() {
                panel.append(&label("No app scopes found", "secondary"));
            }
            for (index, row) in rows.using_most.iter().enumerate() {
                let usage = widgets::usage_row(&usage(index, row)?, false);
                if let Some(name) = &row.desktop_icon {
                    // Desktop theme names need not be kit IconNames (e.g. org.example.Editor).
                    let line = line("desktop-app");
                    let image = gtk::Image::from_icon_name(name.as_str());
                    line.append(&image);
                    usage.set_hexpand(true);
                    line.append(&usage);
                    panel.append(&line);
                } else {
                    panel.append(&usage);
                }
            }
        }
        Err(_) => panel.append(&label("Process readings unavailable", "secondary")),
    }
    left.append(&panel);
    Ok(left)
}

fn open_button(name: &str, glyph: &str, caption: Option<&str>) -> Result<gtk::Button, ViewError> {
    let button = gtk::Button::new();
    button.add_css_class("flat");
    button.add_css_class("open-groves");
    button.update_property(&[gtk::accessible::Property::Label(name)]);
    let body = line("open-label");
    if let Some(text) = caption {
        body.append(&label(text, "strong"));
    }
    body.append(&icon(glyph)?);
    button.set_child(Some(&body));
    button.connect_clicked(|_| {
        let launcher = GioLauncher::new(alder_ui::activation_token);
        if let Err(error) = launcher.launch(&Launch::Activate(AppId::new("dev.alderlinux.Groves")))
        {
            tracing::warn!(%error, "could not open Groves");
        }
    });
    Ok(button)
}

fn limit(name: &str, reading: &str, meter: Option<&Meter>) -> gtk::Box {
    let body = column("limit");
    let text = line("limit-text");
    let title = label(name, "faint");
    title.set_hexpand(true);
    text.append(&title);
    text.append(&label(reading, "secondary"));
    body.append(&text);
    if let Some(view) = meter {
        let bar = widgets::meter(view);
        bar.set_halign(gtk::Align::Fill);
        body.append(&bar);
    }
    body
}

// CpuLoad counts hundredths of a percent of one core. Keep small, nonzero
// values visible rather than rounding to zero or up to a tenth of a core.
fn cores(load: u64) -> String {
    let whole = load / 10_000;
    let fraction = load % 10_000;
    if fraction == 0 {
        return whole.to_string();
    }
    format!("{whole}.{fraction:04}")
        .trim_end_matches('0')
        .to_owned()
}

fn grove(row: &GroveView, host_cores: u32) -> Result<gtk::Box, ViewError> {
    let body = column("grove");
    let head = line("grove-name");
    if let Chip::Grove {
        monogram,
        dye,
        name,
    } = &row.chip
    {
        head.append(&widgets::monogram(*monogram, *dye, MonogramSize::Small));
        head.append(&label(name.as_str(), "strong"));
    } else {
        head.append(&widgets::chip(&row.chip));
    }
    head.append(&widgets::chip(&row.status));
    let button = open_button(
        &format!("Open Groves for {}", row.key.as_str()),
        "chevron-right",
        None,
    )?;
    button.set_hexpand(true);
    button.set_halign(gtk::Align::End);
    head.append(&button);
    body.append(&head);
    let limits = line("limits");
    limits.set_homogeneous(true);
    if let Some(cpu) = &row.processor {
        let total = cpu
            .limit
            .map(quota)
            .unwrap_or_else(|| host_cores.to_string());
        let value = format!("{} of {total} cores", cores(cpu.used.get()));
        limits.append(&limit("Processor", &value, cpu.meter.as_ref()));
    }
    if let Some(memory) = &row.memory {
        let (value, meter) = match memory {
            MemoryUse::Limited { figure, meter } => (figure.to_string(), meter),
            MemoryUse::Unlimited { figure, meter } => (format!("{figure}, no limit"), meter),
        };
        limits.append(&limit("Memory", &value, meter.as_ref()));
    }
    if limits.first_child().is_some() {
        body.append(&limits);
    }
    Ok(body)
}

fn laptop(view: &Laptop) -> Result<gtk::Box, ViewError> {
    let panel = column("panel");
    let add = |glyph, name, reading: String| -> Result<(), ViewError> {
        let row = line("laptop");
        row.append(&icon(glyph)?);
        let title = label(name, "device");
        title.set_hexpand(true);
        row.append(&title);
        row.append(&label(&reading, "suffix"));
        panel.append(&row);
        Ok(())
    };
    if let Some(storage) = view.storage {
        add("hard-drive", "Storage", storage.to_string())?;
    }
    if let Some(temp) = view.temperature {
        add("thermometer-sun", "Temperature", temperature(temp.get()))?;
    }
    if let Some(battery) = &view.battery {
        let mut facts = vec![battery.level.to_string()];
        if let Some(draw) = &battery.draw {
            facts.push(draw.display.as_str().to_owned());
        }
        if let Some(left) = battery.left {
            facts.push(format!("{left} left"));
        }
        add("battery-medium", "Battery", facts.join(" · "))?;
    }
    Ok(panel)
}

pub struct Lists {
    pub grid: gtk::Grid,
    groves: gtk::Box,
    devices: gtk::Box,
}

impl Lists {
    pub fn new() -> Result<Self, ViewError> {
        let grid = gtk::Grid::builder().column_homogeneous(true).build();
        let right = column("details");
        let bar = heading("GROVES");
        bar.append(&open_button(
            "Open Groves",
            "arrow-up-right",
            Some("Open Groves"),
        )?);
        right.append(&bar);
        let groves = column("panel");
        right.append(&groves);
        let devices = column("devices");
        right.append(&devices);
        grid.attach(&right, 3, 0, 2, 1);
        Ok(Self {
            grid,
            groves,
            devices,
        })
    }

    pub fn update(&self, view: &OverviewView) -> Result<(), ViewError> {
        while let Some(child) = self.groves.first_child() {
            self.groves.remove(&child);
        }
        for row in &view.groves {
            self.groves.append(&grove(row, view.processor.cores.get())?);
        }
        if let Some(empty) = &view.grove_empty {
            self.groves.append(&widgets::empty_state(empty, |_| {}));
        }
        let left = consumers(view)?;
        if let Some(old) = self.grid.child_at(0, 0) {
            self.grid.remove(&old);
        }
        self.grid.attach(&left, 0, 0, 3, 1);
        let panel = laptop(&view.laptop)?;
        while let Some(child) = self.devices.first_child() {
            self.devices.remove(&child);
        }
        if panel.first_child().is_some() {
            self.devices.append(&heading("THIS LAPTOP"));
            self.devices.append(&panel);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alder_monitor_model::{fixtures, overview};

    #[test]
    fn a_missing_counter_keeps_the_other_column_and_its_meter() {
        let page = overview(&fixtures::overview_building().unwrap());
        let mut rows = page.consumers.unwrap().using_most;
        let rust = &mut rows[0];
        rust.processor = None;
        let row = usage(0, rust).unwrap();
        assert_eq!(
            row.detail.unwrap().as_str(),
            "cargo build · rustc ×8 · rust-analyzer"
        );
        assert_eq!(row.figures[0].text.as_str(), "—");
        assert!(row.figures[0].meter.is_none());
        assert_eq!(row.figures[1], rust.memory.clone().unwrap());
        assert_eq!(
            detail(&rows[1].detail).unwrap().as_str(),
            "14 tabs · 23 processes"
        );
    }

    #[test]
    fn core_figures_preserve_the_reading() {
        assert_eq!(cores(60_000), "6");
        assert_eq!(cores(120), "0.012");
        assert_eq!(cores(1), "0.0001");
        assert_eq!(cores(0), "0");
    }
}
