//! The handoff menus and the Open with dialog (`15u-files-open-with-dark.png`,
//! `15c-files-grove-dark.png`, `15b-files-project-list.png`, `16-terminal.png`).

use alder_ui::widgets::{open_in, open_in_bar, open_with};
use alder_view::{
    ActionId, Always, IconName, Job, Label, Lead, Offer, OfferGroup, OpenIn, OpenItem, OpenWith,
    Readiness, Text, ViewError,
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

fn item(id: &str, job: Job, readiness: Readiness, what: &str) -> Result<OpenItem, ViewError> {
    Ok(OpenItem {
        id: ActionId::new(id)?,
        job,
        readiness,
        label: Label::new(what)?,
    })
}

fn page(items: Vec<(&str, gtk::Widget)>) -> gtk::Widget {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 14);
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

pub fn menus(_: &Context) -> gtk::Widget {
    show((|| {
        let host = OpenIn::new(
            Some(Text::new("On this computer")),
            vec![
                item(
                    "t",
                    Job::Terminal,
                    Readiness::Ready,
                    "Open this folder in Terminal",
                )?,
                item(
                    "e",
                    Job::Editor,
                    Readiness::Ready,
                    "Open this folder in Editor",
                )?,
                item(
                    "v",
                    Job::VsCode,
                    Readiness::Ready,
                    "Open this folder in VS Code",
                )?,
            ],
        )?;
        let grove = OpenIn::new(
            Some(Text::new("In the rust grove")),
            vec![
                item(
                    "gt",
                    Job::Terminal,
                    Readiness::Ready,
                    "Open this folder in Terminal, in the rust grove",
                )?,
                item(
                    "ge",
                    Job::Editor,
                    Readiness::Ready,
                    "Open this folder in Editor, in the rust grove",
                )?,
                item(
                    "gg",
                    Job::Groves,
                    Readiness::Ready,
                    "Open the rust grove in Groves",
                )?,
            ],
        )?;
        let stopped = OpenIn::new(
            Some(Text::new("In the work grove")),
            vec![
                item(
                    "st",
                    Job::Terminal,
                    Readiness::StartsGroveFirst,
                    "Open this folder in Terminal, starting the work grove",
                )?,
                item(
                    "sf",
                    Job::ShowInFiles,
                    Readiness::Ready,
                    "Show this folder in Files",
                )?,
            ],
        )?;
        let none = OpenIn::new(
            None,
            vec![item(
                "n",
                Job::Editor,
                Readiness::Unavailable,
                "Open this file in Editor: nothing opens it",
            )?],
        )?;
        Ok(page(vec![
            ("A host folder: menu rows", open_in(&host, |_| {})),
            (
                "A host folder: the header's buttons",
                open_in_bar(&host, |_| {}),
            ),
            ("A folder in a running grove", open_in(&grove, |_| {})),
            ("A folder in a stopped grove", open_in(&stopped, |_| {})),
            ("No handler at all", open_in(&none, |_| {})),
        ]))
    })())
}

pub fn dialog(_: &Context) -> gtk::Widget {
    show((|| {
        let offer = |id: &str, icon: &str, n: &str, d: &str| -> Result<Offer, ViewError> {
            Ok(Offer {
                id: ActionId::new(id)?,
                lead: Lead::Icon(IconName::new(icon)?),
                name: Text::new(n),
                detail: Some(Text::new(d)),
                label: Label::new(n)?,
            })
        };
        let view = OpenWith {
            title: Text::new("Open README.md with"),
            label: Label::new("Open with")?,
            query: Text::new(""),
            placeholder: Text::new("Search apps"),
            search_label: Label::new("Search apps")?,
            groups: vec![
                OfferGroup {
                    heading: Text::new("Suggested for Markdown"),
                    note: None,
                    offers: vec![
                        offer("editor", "file-text", "Editor", "Default for .md")?,
                        offer("code", "laptop", "VS Code", "On this computer")?,
                        offer("web", "globe", "Browser", "Shows the rendered page")?,
                    ],
                },
                OfferGroup {
                    heading: Text::new("In a grove"),
                    note: Some(Text::new("the file is shared with it")),
                    offers: vec![offer(
                        "grove-code",
                        "boxes",
                        "VS Code in rust",
                        "Attaches to the grove, opens ~/Projects/alder/README.md",
                    )?],
                },
            ],
            other: Some((
                ActionId::new("other")?,
                Text::new("Other application\u{2026}"),
                Label::new("Choose another application")?,
            )),
            selected: Some(ActionId::new("editor")?),
            always: Some(Always {
                text: Text::new("Always use this app for Markdown"),
                on: false,
                label: Label::new("Always use this app for Markdown")?,
            }),
            cancel: Text::new("Cancel"),
            open: Text::new("Open"),
        };
        view.check()?;
        Ok(page(vec![(
            "Open with",
            open_with(&view, |_| {}, |_| {}, |_| {}, |_, _| {}, || {}),
        )]))
    })())
}
