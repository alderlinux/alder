//! Dialogs, the job popover and the progress ring (`14e-monitor-end-dark.png`,
//! `15d-files-copy-conflict.png`).

use alder_ui::widgets::{JobLine, confirm, conflict, progress_ring};
use alder_view::{
    Action, ActionId, Confirm, Conflict, Emphasis, Label, Permille, Progress, ProgressState, Side,
    Text, ViewError,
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

fn act(id: &str, text: &str, e: Emphasis) -> Result<Action, ViewError> {
    Ok(Action::new(ActionId::new(id)?, Text::new(text), Label::new(text)?).with_emphasis(e))
}

fn page(items: Vec<(&str, gtk::Widget)>) -> gtk::Widget {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 18);
    root.add_css_class("alder-main");
    root.set_vexpand(true);
    root.set_margin_top(16);
    root.set_margin_start(16);
    root.set_margin_end(16);
    for (caption, w) in items {
        let c = gtk::Label::new(Some(caption));
        c.set_xalign(0.0);
        c.add_css_class("caption");
        root.append(&c);
        w.set_halign(gtk::Align::Start);
        root.append(&w);
    }
    root.upcast()
}

pub fn dialogs(_: &Context) -> gtk::Widget {
    show((|| {
        let end = Confirm::new(
            Text::new("End Firefox?"),
            Text::new("Firefox and its 14 processes stop now. Unsaved tabs may be lost."),
            act("end", "End Firefox", Emphasis::Danger)?,
            act("cancel", "Cancel", Emphasis::Plain)?,
        )?;
        let copy = Conflict::new(
            Text::new("IMG_4821.HEIC already exists"),
            Side {
                heading: Text::new("Already here"),
                detail: Text::new("2.4 MB, changed 3 Nov"),
            },
            Side {
                heading: Text::new("Copying"),
                detail: Text::new("2.6 MB, changed today"),
            },
            vec![
                act("replace", "Replace", Emphasis::Primary)?,
                act("both", "Keep both", Emphasis::Plain)?,
                act("skip", "Skip", Emphasis::Plain)?,
            ],
            Some(Label::new("Do the same for the other 13 files")?),
        )?;
        Ok(page(vec![
            ("Confirm, destructive", confirm(&end, |_| {})),
            ("Conflict", conflict(&copy, |_, _| {})),
        ]))
    })())
}

pub fn jobs(_: &Context) -> gtk::Widget {
    show((|| {
        let job = |t: &str, s, d: Option<&str>| -> Result<Progress, ViewError> {
            Ok(Progress {
                label: Label::new(t)?,
                state: s,
                detail: d.map(Text::new),
            })
        };
        let pm = Permille::new;
        let copying = job(
            "Copying 14 photos",
            ProgressState::Running(pm(380)?),
            Some("3 of 14, 38 MB/s"),
        )?;
        let paused = job(
            "Moving Projects",
            ProgressState::Attention(pm(640)?),
            Some("Needs your decision"),
        )?;
        let rings = gtk::Box::new(gtk::Orientation::Horizontal, 16);
        for p in [
            job("Starting", ProgressState::Indeterminate, None)?,
            job("Copying", ProgressState::Running(pm(250)?), None)?,
            job("Copying", ProgressState::Running(pm(1000)?), None)?,
            paused.clone(),
        ] {
            rings.append(&progress_ring(&p));
        }
        let pop = gtk::Box::new(gtk::Orientation::Vertical, 8);
        pop.add_css_class("alder-pop");
        pop.append(JobLine::new(&copying).widget());
        pop.append(JobLine::new(&paused).widget());
        Ok(page(vec![
            (
                "Progress ring: starting, 25%, done, needs attention",
                rings.upcast(),
            ),
            ("Job lines", pop.upcast()),
        ]))
    })())
}
