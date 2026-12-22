//! Network (14i): the chosen connection's chart and figures, and in the sample
//! who is using it. A menu appears only when there is a choice to make.
use std::{cell::RefCell, rc::Rc};

use alder_monitor_model::{
    OverviewView,
    network::{LinkView, NetworkPage},
};
use alder_ui::widgets;
use alder_view::{SeriesSlot, ViewError};
use libadwaita::{glib::markup_escape_text, gtk, prelude::*};

use crate::overview::{column, heading, label, line, marker};

/// The interface last shown, so that the page does not move to another one
/// when their totals change places.
pub type Chosen = Rc<RefCell<Option<String>>>;

pub struct Page {
    pub root: gtk::ScrolledWindow,
    body: gtk::Box,
    chosen: Chosen,
    view: RefCell<Option<OverviewView>>,
}

impl Page {
    pub fn new(view: &OverviewView, chosen: Chosen) -> Result<Rc<Self>, ViewError> {
        let body = column("overview");
        let root = gtk::ScrolledWindow::builder().child(&body).build();
        let this = Rc::new(Self {
            root,
            body,
            chosen,
            view: RefCell::new(None),
        });
        this.update(view)?;
        Ok(this)
    }

    pub fn update(self: &Rc<Self>, view: &OverviewView) -> Result<(), ViewError> {
        self.view.replace(Some(view.clone()));
        // An open menu would close under the pointer; the next sample draws.
        if self.menu_open() {
            return Ok(());
        }
        self.draw()
    }

    fn menu_open(&self) -> bool {
        self.root
            .root()
            .and_then(|w| w.focus())
            .is_some_and(|w| w.ancestor(gtk::Popover::static_type()).is_some())
    }

    fn draw(self: &Rc<Self>) -> Result<(), ViewError> {
        let view = self.view.borrow();
        let Some(view) = view.as_ref() else {
            return Ok(());
        };
        let page = view.network_page.as_ref().map_err(Clone::clone)?;
        let shown = page.shown(self.chosen.borrow().as_deref());
        if let Some(link) = shown {
            self.chosen.replace(Some(link.interface.clone()));
        }
        let header = heading(
            view,
            "network",
            "Network",
            &markup_escape_text(shown.map_or("Nothing is connected.", |l| l.headline.as_str())),
        )?;
        let focused = self
            .body
            .focus_child()
            .is_some_and(|c| c.has_css_class("network-figures"));
        while let Some(child) = self.body.first_child() {
            self.body.remove(&child);
        }
        self.body.append(&header);
        if let Some(link) = shown {
            match link.chart {
                Some(_) => self.body.append(&chart(link)),
                None => self
                    .body
                    .append(&label("This connection is not measured yet.", "secondary")),
            }
            let (figures, menu) = self.figures(page, link);
            self.body.append(&figures);
            if focused && let Some(menu) = menu {
                menu.grab_focus();
            }
        }
        if !page.users.is_empty() {
            let head = line("network-head");
            let title = label("USING THE NETWORK", "eyebrow");
            title.set_hexpand(true);
            head.append(&title);
            for name in ["DOWN", "UP"] {
                let l = label(name, "eyebrow");
                l.add_css_class("column");
                l.set_xalign(1.0);
                head.append(&l);
            }
            self.body.append(&head);
            let list = column("panel");
            list.add_css_class("storage-list");
            for user in &page.users {
                list.append(&widgets::usage_row(user, false));
            }
            self.body.append(&list);
        }
        Ok(())
    }

    fn figures(
        self: &Rc<Self>,
        page: &NetworkPage,
        shown: &LinkView,
    ) -> (gtk::Box, Option<gtk::DropDown>) {
        let row = line("stats");
        row.add_css_class("panel");
        row.add_css_class("network-figures");
        let stat = column("stat");
        stat.append(&label("CONNECTION", "eyebrow"));
        let value = line("stat-value");
        let mut menu = None;
        if page.links.len() > 1 {
            let names: Vec<String> = page
                .links
                .iter()
                .map(|l| format!("{} · {}", l.kind.as_str(), l.name.as_str()))
                .collect();
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            let pick = gtk::DropDown::from_strings(&names);
            pick.update_property(&[gtk::accessible::Property::Label("Connection")]);
            if let Some(i) = page.links.iter().position(|l| l == shown) {
                pick.set_selected(u32::try_from(i).unwrap_or_default());
            }
            let interfaces: Vec<String> = page.links.iter().map(|l| l.interface.clone()).collect();
            let weak = Rc::downgrade(self);
            pick.connect_selected_notify(move |pick| {
                let chosen = usize::try_from(pick.selected())
                    .ok()
                    .and_then(|i| interfaces.get(i));
                if let (Some(page), Some(chosen)) = (weak.upgrade(), chosen) {
                    page.chosen.replace(Some(chosen.clone()));
                    // Redrawing removes the menu that is telling us.
                    gtk::glib::idle_add_local_once(move || {
                        if let Err(error) = page.draw() {
                            tracing::warn!(%error, "cannot display Network");
                        }
                    });
                }
            });
            value.append(&pick);
            menu = Some(pick);
        } else {
            value.append(&label(shown.kind.as_str(), "strong"));
            let detail = label(shown.name.as_str(), "secondary");
            detail.set_valign(gtk::Align::End);
            value.append(&detail);
        }
        stat.append(&value);
        row.append(&stat);
        (row, menu)
    }
}

fn chart(view: &LinkView) -> gtk::Box {
    let card = column("transfer-chart");
    card.add_css_class("panel");
    let legend = line("transfer-legend");
    for (name, value, filled) in [("Down", &view.down, true), ("Up", &view.up, false)] {
        let key = line("key");
        if filled {
            key.append(&marker(SeriesSlot::Network));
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
    if let Some(chart) = &view.chart {
        plot.set_child(Some(&widgets::area(chart)));
    }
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
