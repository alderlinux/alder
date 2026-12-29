//! The results of 14l and 14r. Rows are kept by identity across samples, so an
//! End button never moves to another process.
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

use alder_monitor_model::ProcessGroup;
use alder_ui::widgets;
use alder_view::{RowId, ViewError};
use libadwaita::{gtk, prelude::*};

use crate::{
    apps::EndButton,
    end::Ender,
    model::{
        apps::{Hit, Search},
        ending::{RowAction, RowKey, Target},
    },
    overview::{column, icon, label, line},
};

type Open = Rc<dyn Fn(ProcessGroup)>;

pub struct Results {
    root: gtk::Box,
    groups: Section,
    processes: Section,
    empty: gtk::Box,
    open: RefCell<Option<Open>>,
}

struct Section {
    root: gtk::Box,
    count: gtk::Label,
    panel: gtk::Box,
    rows: RefCell<BTreeMap<RowKey, Row>>,
}

struct Row {
    root: gtk::Box,
    /// Holds the usage row; a button where the result opens its group.
    content: gtk::Box,
    open: Option<gtk::Button>,
    end: EndButton,
}

impl Section {
    fn new(title: &str, figures: &[&str]) -> Self {
        let root = column("result-section");
        let head = line("result-head");
        head.append(&label(title, "eyebrow"));
        let count = label("", "faint");
        count.set_hexpand(true);
        head.append(&count);
        for figure in figures {
            let title = label(figure, "figure-title");
            title.set_xalign(1.0);
            head.append(&title);
        }
        if !figures.is_empty() {
            head.append(&line("row-slot"));
        }
        root.append(&head);
        let panel = column("panel");
        panel.set_overflow(gtk::Overflow::Hidden);
        root.append(&panel);
        Self {
            root,
            count,
            panel,
            rows: RefCell::default(),
        }
    }

    fn draw(
        &self,
        hits: &[Hit],
        ends: &BTreeMap<RowId, Target>,
        ender: &Rc<Ender>,
        open: Option<&Open>,
    ) -> Result<(), ViewError> {
        self.root.set_visible(!hits.is_empty());
        self.count.set_text(&match hits.len() {
            1 => "1 match".to_owned(),
            n => format!("{n} matches"),
        });
        let mut rows = self.rows.borrow_mut();
        let mut keep = BTreeSet::new();
        let mut previous: Option<gtk::Box> = None;
        for hit in hits {
            let target = ends.get(&hit.row.id).ok_or(ViewError::UnknownSelection)?;
            keep.insert(target.row.clone());
            let row = rows.entry(target.row.clone()).or_insert_with(|| {
                let row = Row::new(ender, open.map(|open| (open.clone(), hit.key.clone())));
                self.panel.append(&row.root);
                row
            });
            let mut view = hit.row.clone();
            let action: RowAction = ender.with(|e| e.decorate(&target.row, &mut view));
            row.end.update(Some(target), action);
            while let Some(w) = row.content.first_child() {
                row.content.remove(&w);
            }
            let usage = widgets::usage_row(&view, target.row.command.is_some());
            usage.set_hexpand(true);
            mark(&usage, hit.mark);
            row.content.append(&usage);
            if let Some(open) = &row.open {
                row.content.append(&icon("chevron-right")?);
                open.update_property(&[gtk::accessible::Property::Label(view.label.as_str())]);
            }
            self.panel.reorder_child_after(&row.root, previous.as_ref());
            previous = Some(row.root.clone());
        }
        rows.retain(|key, row| {
            let kept = keep.contains(key);
            if !kept {
                self.panel.remove(&row.root);
            }
            kept
        });
        Ok(())
    }
}

impl Row {
    fn new(ender: &Rc<Ender>, open: Option<(Open, ProcessGroup)>) -> Self {
        let root = line("app-line");
        let content = line("app-usage");
        content.set_hexpand(true);
        let open = open.map(|(open, key)| {
            let button = gtk::Button::new();
            button.add_css_class("flat");
            button.add_css_class("group-button");
            button.set_hexpand(true);
            button.set_child(Some(&content));
            button.connect_clicked(move |_| open(key.clone()));
            button
        });
        match &open {
            Some(button) => root.append(button),
            None => root.append(&content),
        }
        let end = EndButton::new(ender);
        root.append(&end.slot());
        Self {
            root,
            content,
            open,
            end,
        }
    }
}

/// Split the row's title so the matched letters can be drawn apart.
fn mark(widget: &gtk::Widget, (from, to): (usize, usize)) {
    let mut child = widget.first_child();
    while let Some(current) = child {
        child = current.next_sibling();
        let title = current
            .downcast_ref::<gtk::Label>()
            .filter(|l| l.has_css_class("alder-utitle"));
        let Some(title) = title else {
            mark(&current, (from, to));
            continue;
        };
        let text = title.text();
        let parts = [
            (text.get(..from), false),
            (text.get(from..to), true),
            (text.get(to..), false),
        ];
        let Some(head) = current.parent().and_downcast::<gtk::Box>() else {
            continue;
        };
        let words = line("marked");
        for (part, hit) in parts {
            if let Some(part) = part.filter(|p| !p.is_empty()) {
                let piece = label(part, "alder-utitle");
                if hit {
                    piece.add_css_class("mark-hit");
                }
                words.append(&piece);
            }
        }
        head.insert_child_after(&words, Some(title));
        head.remove(title);
    }
}

impl Results {
    pub fn new() -> Self {
        let root = column("search-results");
        let groups = Section::new("APPS AND GROVES", &[]);
        let processes = Section::new("PROCESSES", &["PROCESSOR", "MEMORY"]);
        root.append(&groups.root);
        root.append(&processes.root);
        let empty = column("result-empty");
        empty.set_vexpand(true);
        root.append(&empty);
        root.set_visible(false);
        Self {
            root,
            groups,
            processes,
            empty,
            open: RefCell::default(),
        }
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.root
    }

    /// What a grove or app result does when pressed.
    pub fn on_open(&self, open: impl Fn(ProcessGroup) + 'static) {
        self.open.replace(Some(Rc::new(open)));
    }

    pub fn draw(
        &self,
        found: Option<(&Search, &BTreeMap<RowId, Target>)>,
        ender: &Rc<Ender>,
        clear: impl Fn() + 'static,
    ) -> Result<(), ViewError> {
        self.root.set_visible(found.is_some());
        let none = BTreeMap::new();
        let (groups, processes, ends) = match found {
            Some((s, ends)) => (s.groups.as_slice(), s.processes.as_slice(), ends),
            None => (&[][..], &[][..], &none),
        };
        let open = self.open.borrow().clone();
        self.groups.draw(groups, ends, ender, open.as_ref())?;
        self.processes.draw(processes, ends, ender, None)?;
        // Built once for each search that finds nothing, so its button keeps focus.
        let empty = found.and_then(|(s, _)| s.empty.as_ref());
        let shown = self.empty.widget_name();
        let wanted = empty.map_or("", |e| e.title.as_str());
        if shown != wanted {
            while let Some(w) = self.empty.first_child() {
                self.empty.remove(&w);
            }
            if let Some(empty) = empty {
                self.empty
                    .append(&widgets::empty_state(empty, move |_| clear()));
            }
            self.empty.set_widget_name(wanted);
        }
        Ok(())
    }
}
