//! 14c. Compose the kit's usage rows from the checked Table: its standard
//! ListView has no slot for an actionable footer inside an expanded group.
use crate::{
    end::Ender,
    overview::{column, icon, label, line},
    processes::FlatList,
    search::Results,
};
use alder_monitor_model::{
    OverviewView, ProcessGroup,
    apps::{Apps, Choices, Event, Footer, StopTarget, View},
    ending::{self, RowAction, RowKey, Target},
    processes::{Choices as ProcessChoices, Mode},
};
use alder_proc::GroveKey;
use alder_ui::widgets;
use alder_view::{RowId, TableRow, ViewError};
use libadwaita::{gtk, prelude::*};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

pub struct Page {
    pub root: gtk::Box,
    pub tools: gtk::Box,
    data: RefCell<Option<Apps>>,
    choices: Rc<RefCell<Choices>>,
    mode: Rc<RefCell<Mode>>,
    by_app_btn: gtk::ToggleButton,
    all_procs_btn: gtk::ToggleButton,
    search: gtk::SearchEntry,
    banner: gtk::Box,
    headings: Vec<gtk::Button>,
    rows: gtk::Box,
    head: gtk::Box,
    flat: Rc<FlatList>,
    results: Results,
    summary: gtk::Label,
    empty: gtk::Label,
    groups: RefCell<BTreeMap<ProcessGroup, Group>>,
    stop: Rc<dyn Fn(StopTarget)>,
    ender: Rc<Ender>,
}

/// A row's one button. It outlives samples, and belongs to one identity: what
/// it names is replaced by each sample, never moved to another row.
pub(crate) struct EndButton {
    button: gtk::Button,
    names: Rc<RefCell<Option<(Target, RowAction)>>>,
}

impl EndButton {
    pub(crate) fn new(ender: &Rc<Ender>) -> Self {
        let button = gtk::Button::new();
        button.add_css_class("row-end");
        button.set_valign(gtk::Align::Center);
        button.set_halign(gtk::Align::Center);
        let names: Rc<RefCell<Option<(Target, RowAction)>>> = Rc::default();
        let weak = Rc::downgrade(ender);
        let pressed = names.clone();
        button.connect_clicked(move |_| {
            let (Some(ender), Some((target, action))) = (weak.upgrade(), pressed.borrow().clone())
            else {
                return;
            };
            match action {
                RowAction::End => {
                    ender.step(ending::Event::End(target));
                }
                RowAction::ForceQuit(job) => ender.step(ending::Event::Review(job)),
                RowAction::Waiting => (),
            }
        });
        Self { button, names }
    }

    /// The cell at the end of a row; it keeps its width with no button in it.
    pub(crate) fn slot(&self) -> gtk::Box {
        let slot = line("row-slot");
        // The button is centred in the cell; the cell itself takes no spare width.
        self.button.set_hexpand(true);
        slot.set_hexpand(false);
        slot.append(&self.button);
        slot
    }

    pub(crate) fn update(&self, target: Option<&Target>, action: RowAction) {
        let shown = target.is_some_and(|t| !t.processes.is_empty()) || action != RowAction::End;
        self.button.set_visible(shown);
        self.button.set_sensitive(action != RowAction::Waiting);
        if self.button.label().as_deref() != Some(action.text()) {
            self.button.set_label(action.text());
        }
        if action == RowAction::End {
            self.button.remove_css_class("on");
        } else {
            self.button.add_css_class("on");
        }
        if let Some(t) = target {
            // Otherwise the visible word names the button, and every row's
            // reads alike.
            self.button
                .reset_relation(gtk::AccessibleRelation::LabelledBy);
            self.button
                .update_property(&[gtk::accessible::Property::Label(&format!(
                    "{} — {}",
                    action.text(),
                    t.title
                ))]);
        }
        self.names.replace(target.map(|t| (t.clone(), action)));
    }

    pub(crate) fn force_visible(&self) {
        self.button.add_css_class("on");
    }
}

struct Child {
    root: gtk::Box,
    usage: gtk::Box,
    end: EndButton,
}

struct Group {
    root: gtk::Box,
    toggle: gtk::Button,
    end: EndButton,
    children: gtk::Box,
    rows: BTreeMap<RowKey, Child>,
    footer: Option<Actions>,
}

impl Page {
    pub fn new(
        view: &OverviewView,
        choices: Rc<RefCell<Choices>>,
        mode: Rc<RefCell<Mode>>,
        process_choices: Rc<RefCell<ProcessChoices>>,
        fixture: bool,
        ender: Rc<Ender>,
        stop: impl Fn(StopTarget) + 'static,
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
        let initial_mode = *mode.borrow();
        let by_app_btn = gtk::ToggleButton::with_label("By app");
        let all_procs_btn = gtk::ToggleButton::with_label("All processes");
        all_procs_btn.set_group(Some(&by_app_btn));
        by_app_btn.set_active(initial_mode == Mode::ByApp);
        all_procs_btn.set_active(initial_mode == Mode::AllProcesses);
        modes.append(&by_app_btn);
        modes.append(&all_procs_btn);
        tools.append(&modes);
        let root = column("apps-page");
        let banner = column("apps-banner");
        banner.set_visible(false);
        root.append(&banner);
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
        head.append(&line("row-slot"));
        root.append(&head);
        let flat = FlatList::new(process_choices, ender.clone());
        root.append(&flat.head);
        let rows = column("app-tree");
        rows.add_css_class("panel");
        rows.set_overflow(gtk::Overflow::Hidden);
        rows.set_valign(gtk::Align::Start);
        let results = Results::new();
        let body = column("app-body");
        body.append(&rows);
        body.append(&flat.rows);
        body.append(results.widget());
        let scroll = gtk::ScrolledWindow::builder()
            .child(&body)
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
            banner,
            headings,
            rows,
            head,
            flat,
            results,
            empty,
            summary,
            groups: RefCell::default(),
            choices,
            mode,
            by_app_btn: by_app_btn.clone(),
            all_procs_btn: all_procs_btn.clone(),
            search: search.clone(),
            data: RefCell::default(),
            stop: Rc::new(stop),
            ender,
        });
        let weak = Rc::downgrade(&page);
        by_app_btn.connect_toggled(move |btn| {
            if btn.is_active()
                && let Some(page) = weak.upgrade()
            {
                page.mode.replace(Mode::ByApp);
                page.redraw();
            }
        });
        let weak = Rc::downgrade(&page);
        all_procs_btn.connect_toggled(move |btn| {
            if btn.is_active()
                && let Some(page) = weak.upgrade()
            {
                page.mode.replace(Mode::AllProcesses);
                page.redraw();
            }
        });
        let weak = Rc::downgrade(&page);
        page.flat.on_summary(move |text| {
            if let Some(page) = weak.upgrade() {
                let searching = !page.choices.borrow().query().trim().is_empty();
                let is_flat = *page.mode.borrow() == Mode::AllProcesses;
                if is_flat && !searching {
                    page.summary.set_text(text);
                }
            }
        });
        let weak = Rc::downgrade(&page);
        page.ender.on_change(move || {
            if let Some(page) = weak.upgrade() {
                page.redraw();
            }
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
        // Escape clears the field and brings the table back.
        search.connect_stop_search(|s| s.set_text(""));
        let weak = Rc::downgrade(&page);
        page.results.on_open(move |key| {
            if let Some(page) = weak.upgrade() {
                page.show(key);
            }
        });
        let weak = Rc::downgrade(&page);
        search.connect_search_changed(move |s| {
            if let Some(page) = weak.upgrade() {
                page.choices.borrow_mut().search(s.text().to_string());
                page.redraw();
            }
        });
        page.update(view)?;
        if !page.search.text().is_empty() {
            let field = page.search.downgrade();
            libadwaita::glib::idle_add_local_once(move || {
                if let Some(field) = field.upgrade() {
                    field.grab_focus();
                }
            });
        }
        Ok(page)
    }

    pub fn update(self: &Rc<Self>, view: &OverviewView) -> Result<(), ViewError> {
        self.data.replace(view.apps.clone());
        self.flat.update(view.processes.clone());
        self.apply_sample()
    }

    pub fn open(self: &Rc<Self>) -> Result<(), ViewError> {
        self.mode.replace(Mode::ByApp);
        self.by_app_btn.set_active(true);
        self.search.set_text("");
        self.apply_sample()
    }

    fn apply_sample(self: &Rc<Self>) -> Result<(), ViewError> {
        let focus = {
            let data = self.data.borrow();
            self.choices.borrow_mut().step(Event::Sample(data.as_ref()))
        };
        if focus.is_some() {
            self.mode.replace(Mode::ByApp);
            self.by_app_btn.set_active(true);
        }
        self.draw()?;
        let button = focus.and_then(|key| {
            let groups = self.groups.borrow();
            groups.get(&key).map(|group| group.toggle.downgrade())
        });
        if let Some(button) = button {
            // The page may not be attached yet. GTK scrolls the focused
            // button into view once the new rows have been allocated.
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

    /// A result's group, at its place in the tree.
    fn show(self: &Rc<Self>, key: ProcessGroup) {
        self.mode.replace(Mode::ByApp);
        self.by_app_btn.set_active(true);
        self.choices.borrow_mut().show(key.clone());
        self.search.set_text("");
        self.redraw();
        let toggle = self.groups.borrow().get(&key).map(|g| g.toggle.clone());
        if let Some(toggle) = toggle {
            toggle.grab_focus();
        }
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
        if let Some(banner) = view.as_ref().and_then(|v| v.banner.as_ref()) {
            // Keep the kit's banner widget alive across 1s ticks so button focus survives.
            if self.banner.first_child().is_none() {
                self.banner.append(&widgets::banner(banner, |id| {
                    if id.as_str() == "open-groves" {
                        crate::groves::open(None);
                    }
                }));
            }
            self.banner.set_visible(true);
        } else {
            while let Some(child) = self.banner.first_child() {
                self.banner.remove(&child);
            }
            self.banner.set_visible(false);
        }
        self.summary
            .set_text(data.as_ref().map_or("", |a| a.summary.as_str()));
        let is_flat = *self.mode.borrow() == Mode::AllProcesses;
        let _ = &self.all_procs_btn;
        let found = view
            .as_ref()
            .and_then(|v| v.search.as_ref().map(|s| (s, &v.ends)));
        let field = self.search.downgrade();
        self.results.draw(found, &self.ender, move || {
            if let Some(field) = field.upgrade() {
                field.set_text("");
            }
        })?;
        let searching = found.is_some();
        self.head.set_visible(!searching && !is_flat);
        self.rows.set_visible(!searching && !is_flat);
        self.flat.set_visible(!searching && is_flat);
        if is_flat && !searching {
            self.flat.draw();
            let flat_summary = self.flat.summary();
            self.summary.set_text(&flat_summary);
        }
        if let Some((search, _)) = found {
            self.summary.set_text(&search.footer);
        }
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
                    &view.ends,
                    &self.ender,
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
        self.empty
            .set_visible(groups.is_empty() && !searching && !is_flat);
        self.empty.set_text(if data.is_some() {
            "No processes"
        } else {
            "Process readings unavailable"
        });
        Ok(())
    }
}

impl Group {
    fn new(page: &Rc<Page>, key: ProcessGroup) -> Self {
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
        let end = EndButton::new(&page.ender);
        let head = line("app-line");
        toggle.set_hexpand(true);
        head.append(&toggle);
        head.append(&end.slot());
        root.append(&head);
        let children = column("processes");
        root.append(&children);
        page.rows.append(&root);
        Self {
            root,
            toggle,
            end,
            children,
            rows: BTreeMap::new(),
            footer: None,
        }
    }

    fn update(
        &mut self,
        group: &TableRow,
        selected: bool,
        footer: Option<&Footer>,
        stop: &Rc<dyn Fn(StopTarget)>,
        ends: &BTreeMap<RowId, Target>,
        ender: &Rc<Ender>,
    ) -> Result<(), ViewError> {
        let head = line("app-parent");
        head.append(&icon(if group.expanded {
            "chevron-down"
        } else {
            "chevron-right"
        })?);
        let mut parent = group.row.clone();
        let target = ends.get(&parent.id);
        let action = target.map_or(RowAction::End, |t| {
            ender.with(|e| e.decorate(&t.row, &mut parent))
        });
        self.end.update(target, action);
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
        let mut keep = std::collections::BTreeSet::new();
        let mut previous: Option<gtk::Box> = None;
        for row in &group.children {
            let target = ends.get(&row.id).ok_or(ViewError::UnknownSelection)?;
            keep.insert(target.row.clone());
            let child = self.rows.entry(target.row.clone()).or_insert_with(|| {
                let end = EndButton::new(ender);
                let root = line("app-line");
                let usage = column("app-usage");
                usage.set_hexpand(true);
                root.append(&usage);
                root.append(&end.slot());
                self.children.append(&root);
                Child { root, usage, end }
            });
            let mut row = row.clone();
            let action = ender.with(|e| e.decorate(&target.row, &mut row));
            child.end.update(Some(target), action);
            while let Some(w) = child.usage.first_child() {
                child.usage.remove(&w);
            }
            child.usage.append(&widgets::usage_row(&row, true));
            self.children
                .reorder_child_after(&child.root, previous.as_ref());
            previous = Some(child.root.clone());
        }
        self.rows.retain(|key, child| {
            let kept = keep.contains(key);
            if !kept {
                self.children.remove(&child.root);
            }
            kept
        });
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
                actions.target.replace(f.stop.clone());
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
    target: Rc<RefCell<Option<StopTarget>>>,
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

fn actions(f: &Footer, stop: Rc<dyn Fn(StopTarget)>) -> Result<Actions, ViewError> {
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
    let stop_target = Rc::new(RefCell::new(f.stop.clone()));
    let current = stop_target.clone();
    button.connect_clicked(move |_| {
        let target = current.borrow().clone();
        if let Some(target) = target {
            stop(target);
        }
    });
    foot.append(&button);
    Ok(Actions {
        root: foot,
        name,
        stop: button,
        target: stop_target,
    })
}
