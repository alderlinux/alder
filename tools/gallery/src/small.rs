//! The small pieces: the monogram, the grove chip, tags and status pills (`08h-groves-states.png`,
//! `14-monitor-overview.png`), and the empty state, banners and toast (`14r-monitor-no-results-dark.png`,
//! `14q-monitor-groves-down.png`, `17d-editor-changed-on-disk.png`, `15-files-home.png`'s Trash).

use std::time::Duration;

use alder_ui::widgets::{
    MonogramSize, banner, chip, empty_state, monogram, status_pill, toast_for,
};
use alder_view::{
    Action, ActionId, Banner, Chip, Dye, Emphasis, EmptyState, IconName, Label, Monogram, Text,
    Toast, Tone, ViewError,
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

fn column() -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 14);
    b.set_vexpand(true);
    b.add_css_class("alder-main");
    b.set_margin_top(16);
    b.set_margin_bottom(16);
    b.set_margin_start(16);
    b.set_margin_end(16);
    b
}

fn row(caption: &str) -> (gtk::Box, gtk::Box) {
    let outer = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let c = gtk::Label::new(Some(caption));
    c.set_xalign(0.0);
    c.add_css_class("caption");
    outer.append(&c);
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    outer.append(&line);
    (outer, line)
}

fn action(id: &str, text: &str, emphasis: Emphasis) -> Result<Action, ViewError> {
    Ok(Action::new(ActionId::new(id)?, Text::new(text), Label::new(text)?).with_emphasis(emphasis))
}

pub fn chips(_: &Context) -> gtk::Widget {
    show(chips_page())
}

fn chips_page() -> Result<gtk::Widget, ViewError> {
    let root = column();
    let (r, line) = row("Monogram: the six dyes");
    for (letter, dye) in [
        ('U', Dye::Ochre),
        ('F', Dye::Fen),
        ('A', Dye::Slate),
        ('D', Dye::Clay),
        ('S', Dye::Moss),
        ('R', Dye::Heather),
    ] {
        line.append(&monogram(Monogram::new(letter)?, dye, MonogramSize::Row));
    }
    root.append(&r);
    let (r, line) = row("Monogram sizes: chip, row, small, card, page");
    for size in [
        MonogramSize::Chip,
        MonogramSize::Row,
        MonogramSize::Small,
        MonogramSize::Card,
        MonogramSize::Page,
    ] {
        line.append(&monogram(Monogram::new('F')?, Dye::Fen, size));
    }
    root.append(&r);
    let (r, line) = row("Grove chip");
    for (letter, dye, name) in [
        ('F', Dye::Fen, "rust"),
        ('U', Dye::Ochre, "work"),
        ('A', Dye::Slate, "sandbox"),
    ] {
        line.append(&chip(&Chip::Grove {
            monogram: Monogram::new(letter)?,
            dye,
            name: Text::new(name),
        }));
    }
    root.append(&r);
    let (r, line) = row("Tag");
    line.append(&chip(&Chip::Tag {
        icon: Some(IconName::new("boxes")?),
        text: Text::new("Grove"),
    }));
    line.append(&chip(&Chip::Tag {
        icon: None,
        text: Text::new("Read only"),
    }));
    root.append(&r);
    let (r, line) = row("Status pill");
    for (tone, text) in [
        (Tone::Ok, "Running"),
        (Tone::Warn, "Needs an update"),
        (Tone::Danger, "Failed to start"),
        (Tone::Accent, "Updating"),
        (Tone::Info, "Starting"),
        (Tone::Neutral, "Stopped"),
    ] {
        line.append(&status_pill(tone, &Text::new(text)));
    }
    root.append(&r);
    Ok(root.upcast())
}

pub fn notices(_: &Context) -> gtk::Widget {
    show(notices_page())
}

fn notices_page() -> Result<gtk::Widget, ViewError> {
    let root = column();
    let empty = empty_state(
        &EmptyState {
            icon: IconName::new("search")?,
            title: Text::new("Nothing is called \u{201c}zzz\u{201d}"),
            body: Some(Text::new(
                "No app, grove or running process matches. Monitor searches names, commands and the folders a process was started in.",
            )),
            actions: vec![
                action("clear", "Clear the search", Emphasis::Plain)?,
                action("files", "Search files in Files", Emphasis::Plain)?,
            ],
        },
        |_| {},
    );
    empty.set_margin_top(24);
    empty.set_margin_bottom(24);
    root.append(&empty);
    let b = |tone,
             icon: &str,
             title: &str,
             detail: &str,
             acts: Vec<Action>|
     -> Result<gtk::Widget, ViewError> {
        Ok(banner(
            &Banner {
                tone,
                icon: Some(IconName::new(icon)?),
                title: Text::new(title),
                detail: Some(Text::new(detail)),
                actions: acts,
            },
            |_| {},
        ))
    };
    root.append(&b(
        Tone::Info,
        "refresh-cw",
        "Cargo.toml changed on disk while you were editing it",
        "git pull in the rust grove changed 2 lines. Your 3 unsaved lines are elsewhere: nothing overlaps.",
        vec![action("disk", "Use the disk\u{2019}s version", Emphasis::Plain)?, action("both", "Keep both", Emphasis::Primary)?],
    )?);
    root.append(&b(
        Tone::Danger,
        "info",
        "Groves isn\u{2019}t running",
        "Monitor can\u{2019}t read the groves\u{2019} limits or names.",
        vec![action("open", "Open Groves", Emphasis::Plain)?],
    )?);
    root.append(&b(
        Tone::Warn,
        "info",
        "1 name is taken",
        "Start at 7 or change the name.",
        vec![],
    )?);
    let t = toast_for(
        &Toast {
            text: Text::new("Moved 12 items to Trash"),
            tone: Tone::Neutral,
            undo: Some(action("undo", "Undo", Emphasis::Plain)?),
        },
        None::<Duration>,
        |_| {},
        || {},
    );
    t.set_halign(gtk::Align::Start);
    root.append(&t);
    Ok(root.upcast())
}
