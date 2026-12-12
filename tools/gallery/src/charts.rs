//! Charts (`14-monitor-overview.png`, `14d-monitor-processor.png`): area with a dashed second
//! line, a stacked area, sparklines, the core grid, and the empty and one-sample states.

use alder_ui::widgets::{area, core_grid, sparkline, stacked_area};
use alder_view::{
    Chart, Chip, Core, CoreGrid, Dye, Label, Layer, Line, Monogram, Permille, Series, SeriesSlot,
    StackedChart, Text, ViewError,
};
use gtk4 as gtk;
use gtk4::prelude::*;

use crate::pages::Context;

fn show(built: Result<gtk::Widget, ViewError>) -> gtk::Widget {
    match built {
        Ok(w) => w,
        Err(e) => gtk::Label::new(Some(&format!("fixture refused: {e}"))).upcast(),
    }
}

fn series(slot: SeriesSlot, name: &str, points: &[u16]) -> Result<Series, ViewError> {
    Ok(Series {
        slot,
        name: Text::new(name),
        label: Label::new(name)?,
        points: points
            .iter()
            .map(|p| Permille::new(*p))
            .collect::<Result<_, _>>()?,
    })
}

fn line(s: Series, dashed: bool) -> Line {
    Line { series: s, dashed }
}

fn pm(n: u16) -> Result<Permille, ViewError> {
    Permille::new(n)
}

const WAVE: [u16; 24] = [
    220, 260, 240, 380, 520, 480, 420, 610, 700, 640, 560, 480, 420, 450, 520, 600, 580, 470, 390,
    350, 410, 500, 470, 430,
];
const ECHO: [u16; 24] = [
    120, 140, 180, 160, 300, 340, 280, 360, 420, 380, 330, 300, 260, 280, 310, 360, 340, 300, 240,
    220, 260, 300, 290, 270,
];

fn frame(title: &str, w: gtk::Widget) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 4);
    let c = gtk::Label::new(Some(title));
    c.set_xalign(0.0);
    c.add_css_class("caption");
    b.append(&c);
    b.append(&w);
    b
}

fn page(items: Vec<gtk::Box>) -> gtk::Widget {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 16);
    root.add_css_class("alder-main");
    root.set_vexpand(true);
    root.set_margin_top(16);
    root.set_margin_start(16);
    root.set_margin_end(16);
    for i in items {
        root.append(&i);
    }
    root.upcast()
}

pub fn lines(_: &Context) -> gtk::Widget {
    show(lines_page())
}

fn lines_page() -> Result<gtk::Widget, ViewError> {
    let net = Chart {
        label: Label::new("Network, download and upload")?,
        lines: vec![
            line(series(SeriesSlot::Network, "Download", &WAVE)?, false),
            line(series(SeriesSlot::Network, "Upload", &ECHO)?, true),
        ],
        guides: vec![pm(250)?, pm(500)?, pm(750)?],
    };
    let cpu = Chart {
        label: Label::new("Processor load")?,
        lines: vec![line(
            series(SeriesSlot::Processor, "Processor", &WAVE)?,
            false,
        )],
        guides: vec![pm(500)?],
    };
    let spark = |slot, name: &str| -> Result<Chart, ViewError> {
        Ok(Chart {
            label: Label::new(name)?,
            lines: vec![line(series(slot, name, &ECHO)?, false)],
            guides: vec![],
        })
    };
    let layers = StackedChart::new(
        Label::new("Memory by use")?,
        vec![
            Layer {
                series: series(
                    SeriesSlot::Memory,
                    "Apps",
                    &[300, 320, 340, 360, 380, 400, 410, 420],
                )?,
                opacity: pm(900)?,
            },
            Layer {
                series: series(
                    SeriesSlot::Memory,
                    "Cache",
                    &[200, 210, 220, 230, 240, 250, 250, 260],
                )?,
                opacity: pm(550)?,
            },
            Layer {
                series: series(
                    SeriesSlot::Memory,
                    "Buffers",
                    &[60, 60, 70, 70, 80, 80, 80, 90],
                )?,
                opacity: pm(280)?,
            },
        ],
        vec![pm(500)?],
    )?;
    let empty = Chart {
        label: Label::new("No samples yet")?,
        lines: vec![line(series(SeriesSlot::Storage, "Storage", &[])?, false)],
        guides: vec![pm(500)?],
    };
    let one = Chart {
        label: Label::new("One sample")?,
        lines: vec![line(
            series(SeriesSlot::Graphics, "Graphics", &[400])?,
            false,
        )],
        guides: vec![],
    };
    Ok(page(vec![
        frame("Area with a dashed second line (network card)", area(&net)),
        frame("Area, one line (processor)", area(&cpu)),
        frame("Stacked area (memory)", stacked_area(&layers)),
        frame("Sparklines", {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 16);
            for (s, n) in [
                (SeriesSlot::Processor, "Processor"),
                (SeriesSlot::Memory, "Memory"),
                (SeriesSlot::Graphics, "Graphics"),
                (SeriesSlot::Network, "Network"),
                (SeriesSlot::Storage, "Storage"),
            ] {
                row.append(&sparkline(&spark(s, n)?));
            }
            row.upcast()
        }),
        frame("No samples, then one sample", {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 16);
            row.append(&area(&empty));
            row.append(&area(&one));
            row.upcast()
        }),
    ]))
    .map(|w| w.upcast())
}

pub fn cores(_: &Context) -> gtk::Widget {
    show(cores_page())
}

fn cores_page() -> Result<gtk::Widget, ViewError> {
    let mut cores = Vec::new();
    for i in 0..12_u16 {
        let shift = (i * 37) % 300;
        let pts: Vec<u16> = WAVE
            .iter()
            .map(|p| (p.saturating_add(shift)).min(1000))
            .collect();
        let mark = (i == 3).then(|| -> Result<Chip, ViewError> {
            Ok(Chip::Grove {
                monogram: Monogram::new('F')?,
                dye: Dye::Fen,
                name: Text::new("rust"),
            })
        });
        cores.push(Core {
            name: Text::new(format!("Core {}", i + 1)),
            load: Text::new(format!("{}%", pts.last().copied().unwrap_or(0) / 10)),
            history: series(SeriesSlot::Processor, "Load", &pts)?,
            mark: mark.transpose()?,
            label: Label::new(format!("Core {}", i + 1))?,
        });
    }
    let grid = CoreGrid {
        label: Label::new("Cores")?,
        cores,
        columns: 6,
    };
    Ok(page(vec![frame(
        "Core grid, one core marked",
        core_grid(&grid),
    )]))
}
