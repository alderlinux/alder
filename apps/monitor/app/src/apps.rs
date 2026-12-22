//! 14c. Compose the kit's usage rows from the checked Table: its standard
//! ListView has no slot for an actionable footer inside an expanded group.
use crate::overview::{column, icon, label, line};
use alder_monitor_model::{
    OverviewView,
    apps::{Apps, Choices, Event, Footer, View},
};
use alder_proc::{GroupKey, GroveKey};
use alder_ui::widgets;
use alder_view::{IconName, Lead, TableRow, ViewError};
use libadwaita::{gtk, prelude::*};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

pub struct Page {
    pub root: gtk::Box,
    pub tools: gtk::Box,
    data: RefCell<Option<Apps>>,
    choices: Rc<RefCell<Choices>>,
    search: gtk::SearchEntry,
    headings: Vec<gtk::Button>,
    rows: gtk::Box,
    summary: gtk::Label,
    empty: gtk::Label,
    groups: RefCell<BTreeMap<GroupKey, Group>>,
    stop: Rc<dyn Fn(GroveKey)>,
}

struct Group {
    root: gtk::Box,
    toggle: gtk::Button,
    children: gtk::Box,
    footer: Option<Actions>,
}

impl Page {
    pub fn new(
        view: &OverviewView,
        choices: Rc<RefCell<Choices>>,
        fixture: bool,
        stop: impl Fn(GroveKey) + 'static,
    ) -> Result<Rc<Self>, ViewError> {
        let tools = line("apps-tools");
        tools.set_valign(gtk::Align::Center);
        let search = gtk::SearchEntry::new();
        search.set_text(choices.borrow().query());
        search.add_css_class("process-query");
        search.set_placeholder_text(Some("Search apps, groves and processes"));
        search.update_property(&[gtk::accessible::Property::Label(
            "Search apps, groves and processes",
        )]);
        tools.append(&search);
        let modes = line("ranges");
        for (name, active) in [("By app", true), ("All processes", false)] {
            let mode = gtk::ToggleButton::with_label(name);
            mode.set_active(active);
            mode.set_sensitive(false);
            modes.append(&mode);
        }
        tools.append(&modes);
        let root = column("apps-page");
        let head = line("alder-th");
        let mut headings = Vec::new();
        for i in 0..5 {
            let button = gtk::Button::new();
            button.add_css_class("alder-th-col");
            if i == 0 {
                button.set_hexpand(true);
                button.set_halign(gtk::Align::Start);
            } else {
                button.add_css_class("figure-title");
            }
            head.append(&button);
            headings.push(button);
        }
        root.append(&head);
        let rows = column("app-tree");
        rows.add_css_class("panel");
        rows.set_overflow(gtk::Overflow::Hidden);
        rows.set_valign(gtk::Align::Start);
        let scroll = gtk::ScrolledWindow::builder()
            .child(&rows)
            .vexpand(true)
            .build();
        let empty = label("", "secondary");
        root.append(&empty);
        root.append(&scroll);
        let foot = line("app-summary");
        let summary = label("", "secondary");
        summary.set_hexpand(true);
        foot.append(&summary);
        foot.append(&label(
            if fixture {
                "Sample data"
            } else {
                "Updated every second"
            },
            "secondary",
        ));
        root.append(&foot);
        let page = Rc::new(Self {
            root,
            tools,
            headings,
            rows,
            empty,
            summary,
            groups: RefCell::default(),
            choices,
            search: search.clone(),
            data: RefCell::default(),
            stop: Rc::new(stop),
        });
        for (i, button) in page.headings.iter().enumerate() {
            let weak = Rc::downgrade(&page);
            button.connect_clicked(move |_| {
                if let Some(page) = weak.upgrade() {
                    page.choices.borrow_mut().sort(i.checked_sub(1));
                    page.redraw();
                }
            });
        }
        let weak = Rc::downgrade(&page);
        search.connect_search_changed(move |s| {
            if let Some(page) = weak.upgrade() {
                page.choices.borrow_mut().search(s.text().to_string());
                page.redraw();
            }
        });
        page.update(view)?;
        Ok(page)
    }

    pub fn update(self: &Rc<Self>, view: &OverviewView) -> Result<(), ViewError> {
        self.data.replace(view.apps.clone());
        self.apply_sample()
    }

    pub fn open(self: &Rc<Self>) -> Result<(), ViewError> {
        self.search.set_text("");
        self.apply_sample()
    }

    fn apply_sample(self: &Rc<Self>) -> Result<(), ViewError> {
        let focus = self
            .choices
            .borrow_mut()
            .step(Event::Sample(self.data.borrow().as_ref()));
        self.draw()?;
        if let Some(key) = focus
            && let Some(group) = self.groups.borrow().get(&key)
        {
            // The page may not be attached yet. GTK scrolls the focused
            // button into view once the new rows have been allocated.
            let button = group.toggle.downgrade();
            libadwaita::glib::idle_add_local_once(move || {
                if let Some(button) = button.upgrade()
                    && button.has_css_class("selected")
                {
                    button.grab_focus();
                }
            });
        }
        Ok(())
    }

    fn redraw(self: &Rc<Self>) {
        if let Err(error) = self.draw() {
            tracing::warn!(%error,"Cannot display process rows");
        }
    }

    fn header(&self, view: &View) {
        let titles = std::iter::once(("Name", view.name_descending)).chain(
            view.table.columns.iter().enumerate().map(|(i, c)| {
                (
                    c.title.as_str(),
                    view.table
                        .sort
                        .filter(|s| s.column == i)
                        .map(|s| s.descending),
                )
            }),
        );
        for (b, (name, order)) in self.headings.iter().zip(titles) {
            let arrow = match order {
                Some(true) => " ↓",
                Some(false) => " ↑",
                None => "",
            };
            let text = format!("{}{arrow}", name.to_uppercase());
            if b.label().as_deref() != Some(&text) {
                b.set_label(&text);
                if let Some(l) = b.child().and_downcast::<gtk::Label>() {
                    l.set_xalign(1.0);
                }
                if order.is_some() {
                    b.add_css_class("on");
                } else {
                    b.remove_css_class("on");
                }
            }
        }
        if let Some(last) = self.headings.last() {
            last.set_visible(view.table.columns.len() == 4);
        }
    }

    // Reorder existing buttons by identity, not rank. A sample must not move
    // focus, lose a press in flight or retarget a pending confirmation.
    fn draw(self: &Rc<Self>) -> Result<(), ViewError> {
        let data = self.data.borrow();
        let view = data
            .as_ref()
            .map(|a| a.view(&self.choices.borrow()))
            .transpose()?;
        self.summary
            .set_text(data.as_ref().map_or("", |a| a.summary.as_str()));
        let mut groups = self.groups.borrow_mut();
        let mut previous: Option<gtk::Box> = None;
        let mut keep = std::collections::BTreeSet::new();
        if let Some(view) = view {
            self.header(&view);
            for row in view.table.rows {
                let key = view
                    .keys
                    .get(&row.row.id)
                    .ok_or(ViewError::UnknownSelection)?;
                keep.insert(key.clone());
                let group = groups
                    .entry(key.clone())
                    .or_insert_with(|| Group::new(self, key.clone()));
                group.update(
                    &row,
                    view.table.selected.as_ref() == Some(&row.row.id),
                    view.footers.get(&row.row.id),
                    &self.stop,
                )?;
                self.rows
                    .reorder_child_after(&group.root, previous.as_ref());
                previous = Some(group.root.clone());
            }
        }
        groups.retain(|key, g| {
            if keep.contains(key) {
                true
            } else {
                self.rows.remove(&g.root);
                false
            }
        });
        self.empty.set_visible(groups.is_empty());
        self.empty.set_text(if data.is_some() {
            "No matches"
        } else {
            "Process readings unavailable"
        });
        Ok(())
    }
}

impl Group {
    fn new(page: &Rc<Page>, key: GroupKey) -> Self {
        let root = column("app-group");
        let toggle = gtk::Button::new();
        toggle.add_css_class("flat");
        toggle.add_css_class("group-button");
        let weak = Rc::downgrade(page);
        toggle.connect_clicked(move |_| {
            if let Some(page) = weak.upgrade() {
                page.choices.borrow_mut().toggle(key.clone());
                page.redraw();
            }
        });
        root.append(&toggle);
        let children = column("processes");
        root.append(&children);
        page.rows.append(&root);
        Self {
            root,
            toggle,
            children,
            footer: None,
        }
    }

    fn update(
        &mut self,
        group: &TableRow,
        selected: bool,
        footer: Option<&Footer>,
        stop: &Rc<dyn Fn(GroveKey)>,
    ) -> Result<(), ViewError> {
        let head = line("app-parent");
        head.append(&icon(if group.expanded {
            "chevron-down"
        } else {
            "chevron-right"
        })?);
        let mut parent = group.row.clone();
        if let Lead::App(name) = &mut parent.lead {
            match name.as_str() {
                "chrome" => *name = IconName::new("web")?,
                "vscode" => *name = IconName::new("code")?,
                _ => (),
            }
        }
        let usage = widgets::usage_row(&parent, false);
        usage.set_hexpand(true);
        head.append(&usage);
        self.toggle.set_child(Some(&head));
        self.toggle
            .update_property(&[gtk::accessible::Property::Label(parent.label.as_str())]);
        if selected {
            self.toggle.add_css_class("selected");
        } else {
            self.toggle.remove_css_class("selected");
        }
        self.toggle.update_state(&[
            gtk::accessible::State::Expanded(Some(group.expanded)),
            gtk::accessible::State::Selected(Some(selected)),
        ]);
        while let Some(w) = self.children.first_child() {
            self.children.remove(&w);
        }
        for row in &group.children {
            self.children.append(&widgets::usage_row(row, true));
        }
        self.children.set_visible(group.expanded);
        if let Some(f) = footer {
            if self.footer.is_none() {
                let actions = actions(f, stop.clone())?;
                self.root.append(&actions.root);
                self.footer = Some(actions);
            }
            if let Some(actions) = &self.footer {
                actions.name.set_text(&f.processes.map_or_else(
                    || format!("{} grove", f.key.as_str()),
                    |n| {
                        format!(
                            "{n} {} in the grove’s cgroup, measured on this computer.",
                            if n == 1 { "process" } else { "processes" }
                        )
                    },
                ));
                actions.stop.set_sensitive(f.can_stop);
            }
        } else if let Some(actions) = self.footer.take() {
            self.root.remove(&actions.root);
        }
        Ok(())
    }
}

struct Actions {
    root: gtk::Box,
    name: gtk::Label,
    stop: gtk::Button,
}

fn action(glyph: &str, title: &str, key: &GroveKey) -> Result<gtk::Button, ViewError> {
    let button = gtk::Button::new();
    let body = line("action");
    body.append(&icon(glyph)?);
    body.append(&label(title, "secondary"));
    button.set_child(Some(&body));
    button.update_property(&[gtk::accessible::Property::Label(&format!(
        "{title} — {}",
        key.as_str()
    ))]);
    Ok(button)
}

fn actions(f: &Footer, stop: Rc<dyn Fn(GroveKey)>) -> Result<Actions, ViewError> {
    let foot = line("grove-actions");
    foot.append(&icon("container")?);
    let name = label("", "secondary");
    name.set_hexpand(true);
    name.set_ellipsize(gtk::pango::EllipsizeMode::End);
    foot.append(&name);
    let open = action("arrow-up-right", "Open in Groves", &f.key)?;
    let target = f.key.clone();
    open.connect_clicked(move |_| crate::groves::open(Some(target.clone())));
    foot.append(&open);
    let button = action("circle-stop", "Stop grove…", &f.key)?;
    let target = f.key.clone();
    button.connect_clicked(move |_| stop(target.clone()));
    foot.append(&button);
    Ok(Actions {
        root: foot,
        name,
        stop: button,
    })
}
