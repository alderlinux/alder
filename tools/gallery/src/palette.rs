//! The command palette (`15f-files-palette-dark.png`, `16e-terminal-palette.png`,
//! `17c-editor-palette.png`).

use alder_ui::widgets::palette;
use alder_view::{
    ActionId, Chip, Dye, Hint, IconName, Keycap, Label, Lead, Monogram, Palette, PaletteEntry,
    PaletteGroup, Text, ViewError,
};
use gtk4 as gtk;
use gtk4::prelude::*;

use crate::pages::Context;

fn entry(
    q: &str,
    id: &str,
    icon: &str,
    title: &str,
    sub: Option<&str>,
    chip: Option<Chip>,
    keys: &[&str],
) -> Result<PaletteEntry, ViewError> {
    Ok(PaletteEntry {
        id: ActionId::new(id)?,
        lead: Lead::Icon(IconName::new(icon)?),
        title: Text::new(title),
        marks: alder_view::Marks::new(&Text::new(title), alder_command::marks(q, title))?,
        subtitle: sub.map(Text::new),
        chip,
        keys: keys
            .iter()
            .map(|k| Keycap::new(*k))
            .collect::<Result<_, _>>()?,
        label: Label::new(title)?,
        enabled: true,
    })
}

fn hints() -> Result<Vec<Hint>, ViewError> {
    let h = |keys: &[&str], t: &str| -> Result<Hint, ViewError> {
        Ok(Hint {
            keys: keys
                .iter()
                .map(|k| Keycap::new(*k))
                .collect::<Result<_, _>>()?,
            text: Text::new(t),
        })
    };
    Ok(vec![
        h(&["\u{2191}", "\u{2193}"], "to move")?,
        h(&["\u{21b5}"], "to run")?,
        h(&["Esc"], "to close")?,
    ])
}

fn build(
    query: &str,
    groups: Vec<PaletteGroup>,
    selected: Option<&str>,
) -> Result<gtk::Widget, ViewError> {
    let view = Palette::new(
        Label::new("Command palette")?,
        Label::new("Type a command or a file name")?,
        Text::new(query),
        Text::new("Type a command or a file name"),
        groups,
        selected.map(ActionId::new).transpose()?,
        hints()?,
    )?;
    let shell = gtk::Box::new(gtk::Orientation::Vertical, 0);
    shell.add_css_class("alder-main");
    shell.set_vexpand(true);
    let pal = palette(&view, |_| {}, |_| {}, |_| {}, || {});
    pal.set_halign(gtk::Align::Center);
    pal.set_margin_top(40);
    shell.append(&pal);
    Ok(shell.upcast())
}

fn show(built: Result<gtk::Widget, ViewError>) -> gtk::Widget {
    match built {
        Ok(w) => w,
        Err(e) => gtk::Label::new(Some(&format!("fixture refused: {e}"))).upcast(),
    }
}

pub fn results(_: &Context) -> gtk::Widget {
    show((|| {
        let grove = Chip::Grove {
            monogram: Monogram::new('F')?,
            dye: Dye::Fen,
            name: Text::new("rust"),
        };
        build(
            "ph",
            vec![
                PaletteGroup {
                    caption: Some(Text::new("Files")),
                    entries: vec![
                        entry(
                            "ph",
                            "p1",
                            "image",
                            "Photos",
                            Some("On this computer, in ~/Pictures"),
                            None,
                            &[],
                        )?,
                        entry(
                            "ph",
                            "p2",
                            "folder-git-2",
                            "phase-0-notes.md",
                            Some("In ~/src/alder/docs"),
                            Some(grove),
                            &[],
                        )?,
                    ],
                },
                PaletteGroup {
                    caption: Some(Text::new("Commands")),
                    entries: vec![
                        entry(
                            "ph",
                            "c1",
                            "layout-grid",
                            "Show hidden files",
                            None,
                            None,
                            &["Ctrl", "H"],
                        )?,
                        entry(
                            "ph",
                            "c2",
                            "plus",
                            "New folder",
                            None,
                            None,
                            &["Ctrl", "Shift", "N"],
                        )?,
                    ],
                },
            ],
            Some("p1"),
        )
    })())
}

pub fn none(_: &Context) -> gtk::Widget {
    show(build("zzzz", vec![], None))
}
