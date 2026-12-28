//! The app window frame: sidebar, header and content, as Files and Monitor draw them
//! (`15-files-home.png`, `14-monitor-overview.png`; `base.css` and `files.js`/`monitor.js`).

use alder_ui::widgets::{app_window, header, sidebar};
use alder_view::{
    Action, ActionId, AppIconName, Brand, Crumb, Dye, Header, HeaderForm, IconName, Label, Lead,
    Monogram, Row, RowId, Section, Sidebar, Tab, Text, Tone, Tool, Trailing, ViewError,
};
use gtk4 as gtk;
use gtk4::prelude::*;

use crate::pages::Context;

fn icon(n: &str) -> Result<IconName, ViewError> {
    IconName::new(n)
}

fn row(id: &str, lead: Lead, title: &str, trailing: Trailing) -> Result<Row, ViewError> {
    Ok(Row {
        id: RowId::new(id)?,
        lead,
        title: Text::new(title),
        subtitle: None,
        trailing,
        label: Label::new(title)?,
        enabled: true,
    })
}

fn place(id: &str, glyph: &str, title: &str, trailing: Trailing) -> Result<Row, ViewError> {
    row(id, Lead::Icon(icon(glyph)?), title, trailing)
}

fn tool(
    id: &str,
    glyph: &str,
    label: &str,
    active: bool,
    enabled: bool,
) -> Result<Tool, ViewError> {
    let mut action = Action::new(ActionId::new(id)?, Text::new(label), Label::new(label)?)
        .with_icon(icon(glyph)?);
    action.enabled = enabled;
    Ok(Tool { action, active })
}

fn fill_content(label: &str) -> gtk::Widget {
    let l = gtk::Label::new(Some(label));
    l.set_vexpand(true);
    l.add_css_class("dim-label");
    l.upcast()
}

fn show(built: Result<gtk::Widget, ViewError>) -> gtk::Widget {
    match built {
        Ok(w) => w,
        Err(e) => gtk::Label::new(Some(&format!("fixture refused: {e}"))).upcast(),
    }
}

fn window(side: &Sidebar, head: &Header, content: &gtk::Widget) -> gtk::Widget {
    let side = sidebar(side, |_| {}, |_| {});
    let head = header(head, |_| {}, |_| {}, |_| {});
    let w = app_window(Some(&side), &head, content);
    w.set_vexpand(true);
    w.set_hexpand(true);
    w
}

/// Files, on Home (`15-files-home.png`): path field in the header, groves with status dots,
/// devices, the Trash's count.
pub fn files(_: &Context) -> gtk::Widget {
    show(files_window())
}

fn files_window() -> Result<gtk::Widget, ViewError> {
    let grove = |id: &str, letter: char, dye: Dye, name: &str| {
        row(
            id,
            Lead::Grove(Monogram::new(letter)?, dye),
            name,
            Trailing::Dot(Tone::Ok),
        )
    };
    let sections = vec![
        Section {
            heading: None,
            rows: vec![
                place("home", "house", "Home", Trailing::None)?,
                place("recent", "clock", "Recents", Trailing::None)?,
                place("starred", "star", "Starred", Trailing::None)?,
                place("projects", "folder-git-2", "Projects", Trailing::None)?,
                place("downloads", "download", "Downloads", Trailing::Count(3))?,
                place("pictures", "image", "Pictures", Trailing::None)?,
            ],
        },
        Section {
            heading: Some(Text::new("Groves")),
            rows: vec![
                grove("g-work", 'U', Dye::Ochre, "work")?,
                grove("g-rust", 'F', Dye::Fen, "rust")?,
                grove("g-sandbox", 'A', Dye::Slate, "sandbox")?,
            ],
        },
        Section {
            heading: Some(Text::new("Devices")),
            rows: vec![
                place(
                    "laptop",
                    "laptop",
                    "This laptop",
                    Trailing::Text(Text::new("212 GB free")),
                )?,
                place(
                    "usb",
                    "usb",
                    "KINGSTON",
                    Trailing::Action(
                        Action::new(
                            ActionId::new("eject-usb")?,
                            Text::new("Eject"),
                            Label::new("Eject KINGSTON")?,
                        )
                        .with_icon(icon("eject")?),
                    ),
                )?,
            ],
        },
        Section {
            heading: Some(Text::new("Network")),
            rows: vec![place("nas", "server", "nas · Photos", Trailing::None)?],
        },
        Section {
            heading: None,
            rows: vec![place("trash", "trash-2", "Trash", Trailing::Count(12))?],
        },
    ];
    let side = Sidebar::new(
        Label::new("Places")?,
        Some(Brand {
            app: AppIconName::new("files")?,
            title: Text::new("Files"),
        }),
        sections,
        Some(RowId::new("home")?),
    )?;
    let crumb = |glyph: Option<&str>, text: &str| -> Result<Crumb, ViewError> {
        Ok(Crumb {
            icon: glyph.map(IconName::new).transpose()?,
            text: Text::new(text),
            label: Label::new(text)?,
        })
    };
    let head = Header {
        leading: vec![
            tool("back", "chevron-left", "Back", false, true)?,
            tool("forward", "chevron-right", "Forward", false, false)?,
        ],
        form: HeaderForm::Path(vec![crumb(Some("house"), "Home")?]),
        trailing: vec![
            tool("search", "search", "Search", false, true)?,
            tool("grid", "layout-grid", "Icon view", true, true)?,
            tool("list", "list", "List view", false, true)?,
            tool("details", "panel-right", "Details pane", false, true)?,
            tool("menu", "menu", "Main menu", false, true)?,
        ],
    };
    Ok(window(&side, &head, &fill_content("Files go here")))
}

/// Monitor, on Overview (`14-monitor-overview.png`): the title form, a section caption and a
/// count.
pub fn monitor(_: &Context) -> gtk::Widget {
    show(monitor_window())
}

fn monitor_window() -> Result<gtk::Widget, ViewError> {
    let sections = vec![
        Section {
            heading: None,
            rows: vec![
                place("overview", "gauge", "Overview", Trailing::None)?,
                place(
                    "apps",
                    "layout-grid",
                    "Apps & groves",
                    Trailing::Text(Text::new("10")),
                )?,
            ],
        },
        Section {
            heading: Some(Text::new("Performance")),
            rows: vec![
                place("cpu", "cpu", "Processor", Trailing::None)?,
                place("memory", "memory-stick", "Memory", Trailing::None)?,
                place("gpu", "monitor", "Graphics", Trailing::None)?,
                place("disk", "hard-drive", "Storage", Trailing::None)?,
                place("net", "network", "Network", Trailing::None)?,
                place("power", "zap", "Power", Trailing::None)?,
            ],
        },
        Section {
            heading: None,
            rows: vec![place(
                "startup",
                "rocket",
                "Startup apps",
                Trailing::Text(Text::new("6")),
            )?],
        },
    ];
    let side = Sidebar::new(
        Label::new("Monitor sections")?,
        Some(Brand {
            app: AppIconName::new("monitor")?,
            title: Text::new("Monitor"),
        }),
        sections,
        Some(RowId::new("overview")?),
    )?;
    let head = Header {
        leading: vec![],
        form: HeaderForm::Title(Text::new("Overview")),
        trailing: vec![
            tool("search", "search", "Search", false, true)?,
            tool("menu", "menu", "Main menu", false, true)?,
        ],
    };
    Ok(window(&side, &head, &fill_content("Overview goes here")))
}

/// Tabbed header form (`HeaderForm::Tabs`) showcasing the shared tab bar widget (#1532).
pub fn tabs(_: &Context) -> gtk::Widget {
    show(tabs_window())
}

fn tabs_window() -> Result<gtk::Widget, ViewError> {
    let head = Header {
        leading: vec![tool("new", "plus", "New tab", false, true)?],
        form: HeaderForm::Tabs(vec![
            Tab {
                id: ActionId::new("tab-host")?,
                title: Text::new("Host — ~/Projects"),
                label: Label::new("Host tab")?,
                tooltip: Some(Text::new("Host — ~/Projects")),
                lead: Lead::Icon(icon("terminal")?),
                current: false,
                indicator: None,
                close_label: Some(Label::new("Close Host tab")?),
            },
            Tab {
                id: ActionId::new("tab-rust")?,
                title: Text::new("rust — cargo test"),
                label: Label::new("rust grove tab")?,
                tooltip: Some(Text::new("rust — cargo test")),
                lead: Lead::Grove(Monogram::new('R')?, Dye::Fen),
                current: true,
                indicator: Some(Tone::Ok),
                close_label: Some(Label::new("Close rust tab")?),
            },
            Tab {
                id: ActionId::new("tab-work")?,
                title: Text::new("work — build"),
                label: Label::new("work grove tab")?,
                tooltip: Some(Text::new("work — build")),
                lead: Lead::Grove(Monogram::new('W')?, Dye::Ochre),
                current: false,
                indicator: Some(Tone::Accent),
                close_label: Some(Label::new("Close work tab")?),
            },
        ]),
        trailing: vec![
            tool("search", "search", "Search", false, true)?,
            tool("menu", "menu", "Main menu", false, true)?,
        ],
    };
    let head = header(&head, |_| {}, |_| {}, |_| {});
    let w = app_window(None, &head, &fill_content("Tabbed content goes here"));
    w.set_vexpand(true);
    w.set_hexpand(true);
    Ok(w)
}
