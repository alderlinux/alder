//! Meters, usage rows and the table (`14-monitor-overview.png`, `14c-monitor-apps.png`).

use alder_ui::widgets::{meter, segmented_meter, table, usage_row};
use alder_view::{
    AppIconName, Chip, Column, Dye, Figure, IconName, Label, Lead, Level, Meter, Monogram,
    Permille, RowId, Segment, SegmentedMeter, SeriesSlot, Sort, Table, TableRow, Text, Tint, Tone,
    UsageRow, ViewError,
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

fn pm(n: u16) -> Result<Permille, ViewError> {
    Permille::new(n)
}

fn fig(
    text: &str,
    sub: Option<&str>,
    level: Level,
    meter: Option<(u16, Tint, &str)>,
) -> Result<Figure, ViewError> {
    Ok(Figure {
        text: Text::new(text),
        sub: sub.map(Text::new),
        level,
        meter: match meter {
            Some((v, tint, l)) => Some(Meter {
                value: pm(v)?,
                tint,
                label: Label::new(l)?,
            }),
            None => None,
        },
    })
}

fn urow(
    id: &str,
    lead: Lead,
    title: &str,
    chip: Option<Chip>,
    detail: &str,
    figures: Vec<Figure>,
) -> Result<UsageRow, ViewError> {
    Ok(UsageRow {
        id: RowId::new(id)?,
        lead,
        title: Text::new(title),
        chip,
        detail: Some(Text::new(detail)),
        figures,
        label: Label::new(title)?,
    })
}

fn col(title: &str) -> Result<Column, ViewError> {
    Ok(Column {
        title: Text::new(title),
        sortable: true,
        label: Label::new(format!("Sort by {title}"))?,
    })
}

pub fn meters(_: &Context) -> gtk::Widget {
    show(meters_page())
}

fn meters_page() -> Result<gtk::Widget, ViewError> {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 18);
    root.add_css_class("alder-main");
    root.set_vexpand(true);
    root.set_margin_top(16);
    root.set_margin_start(16);
    root.set_margin_end(16);
    for (v, tint, l) in [
        (
            700,
            Tint::Series(SeriesSlot::Processor),
            "Processor, 70 percent",
        ),
        (520, Tint::Series(SeriesSlot::Memory), "Memory, 52 percent"),
        (310, Tint::Tone(Tone::Ok), "Healthy, 31 percent"),
        (860, Tint::Tone(Tone::Warn), "Nearly full, 86 percent"),
        (950, Tint::Tone(Tone::Danger), "Full, 95 percent"),
        (400, Tint::Dye(Dye::Fen), "rust grove, 40 percent"),
    ] {
        let m = meter(&Meter {
            value: pm(v)?,
            tint,
            label: Label::new(l)?,
        });
        m.set_halign(gtk::Align::Start);
        root.append(&m);
    }
    let seg = |n, slot| -> Result<Segment, ViewError> {
        Ok(Segment {
            share: pm(n)?,
            tint: Tint::Series(slot),
        })
    };
    root.append(&segmented_meter(&SegmentedMeter::new(
        vec![
            seg(410, SeriesSlot::Memory)?,
            seg(200, SeriesSlot::Network)?,
            seg(120, SeriesSlot::Storage)?,
        ],
        Label::new("Memory: 4.1 GB apps, 2 GB cache, 1.2 GB buffers, the rest free")?,
    )?));
    root.append(&segmented_meter(&SegmentedMeter::new(
        vec![],
        Label::new("Nothing used")?,
    )?));
    Ok(root.upcast())
}

fn processes() -> Result<Table, ViewError> {
    let cols = vec![col("Processor")?, col("Memory")?, col("Disk")?];
    let mem = |t: &str, v| {
        fig(
            t,
            None,
            Level::Normal,
            Some((v, Tint::Series(SeriesSlot::Memory), "Memory share")),
        )
    };
    let cpu = |t: &str, lvl| fig(t, None, lvl, None);
    let browser = urow(
        "firefox",
        Lead::App(AppIconName::new("firefox")?),
        "Firefox",
        None,
        "14 processes",
        vec![
            cpu("8%", Level::High)?,
            mem("2.4 GB", 300)?,
            cpu("0 B/s", Level::Low)?,
        ],
    )?;
    let tab = |id: &str, title: &str, d: &str, m: &str, v| {
        urow(
            id,
            Lead::None,
            title,
            None,
            d,
            vec![
                cpu("2%", Level::Normal)?,
                mem(m, v)?,
                cpu("0 B/s", Level::Low)?,
            ],
        )
    };
    let build = urow(
        "cargo",
        Lead::Icon(IconName::new("cpu")?),
        "cargo build",
        Some(Chip::Grove {
            monogram: Monogram::new('F')?,
            dye: Dye::Fen,
            name: Text::new("rust"),
        }),
        "Started in ~/src/alder",
        vec![
            cpu("61%", Level::High)?,
            mem("1.1 GB", 140)?,
            cpu("12 MB/s", Level::Normal)?,
        ],
    )?;
    let idle = urow(
        "files",
        Lead::App(AppIconName::new("folder")?),
        "Files",
        None,
        "Idle",
        vec![
            cpu("0%", Level::Low)?,
            mem("180 MB", 20)?,
            cpu("0 B/s", Level::Low)?,
        ],
    )?;
    Table::new(
        Label::new("Processes")?,
        cols,
        vec![
            TableRow {
                row: browser,
                children: vec![
                    tab("t1", "Tab: Alder docs", "pid 4121", "420 MB", 60)?,
                    tab("t2", "Tab: Mail", "pid 4177", "310 MB", 40)?,
                ],
                expanded: true,
            },
            TableRow {
                row: build,
                children: vec![],
                expanded: false,
            },
            TableRow {
                row: idle,
                children: vec![],
                expanded: false,
            },
        ],
        Some(Sort {
            column: 0,
            descending: true,
        }),
    )?
    .with_selected(RowId::new("cargo")?)
}

pub fn usage_table(_: &Context) -> gtk::Widget {
    show(processes().map(|t| {
        let w = table(&t, |_| {}, |_| {}, |_| {});
        w.add_css_class("alder-main");
        w
    }))
}

pub fn usage_rows(_: &Context) -> gtk::Widget {
    show(processes().map(|t| {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.add_css_class("alder-main");
        for top in &t.rows {
            root.append(&usage_row(&top.row, false));
        }
        root.upcast()
    }))
}
