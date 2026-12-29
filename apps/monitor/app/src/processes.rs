//! All processes (14m): flat sortable list of every process with `(PID, start_time)`
//! copper selection, PS1 grove chips, omitted unreadable figures, and `#357` End reuse.
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

use alder_monitor_model::{
    ending::RowAction,
    processes::{AllProcesses, Choices, Column, ProcessEntry},
};
use alder_proc::ProcessRef;
use alder_ui::widgets;
use alder_view::{Chip, Text, Tone};
use libadwaita::{gtk, prelude::*};

use crate::{
    apps::EndButton,
    end::Ender,
    overview::{column, label, line},
};

type SummaryCallback = Rc<dyn Fn(&str)>;

pub struct FlatList {
    pub head: gtk::Box,
    pub rows: gtk::Box,
    headings: Vec<(Column, gtk::Button)>,
    choices: Rc<RefCell<Choices>>,
    data: RefCell<Option<AllProcesses>>,
    widgets: RefCell<BTreeMap<ProcessRef, RowWidget>>,
    ender: Rc<Ender>,
    on_summary: RefCell<Option<SummaryCallback>>,
}

struct RowWidget {
    root: gtk::Box,
    select: gtk::Button,
    name: gtk::Label,
    grove_slot: gtk::Box,
    ending_slot: gtk::Box,
    pid: gtk::Label,
    owner: gtk::Label,
    cpu: gtk::Label,
    memory: gtk::Label,
    disk: gtk::Label,
    end: EndButton,
    grove_name: Option<String>,
}

impl FlatList {
    pub fn new(choices: Rc<RefCell<Choices>>, ender: Rc<Ender>) -> Rc<Self> {
        let head = line("alder-th");
        head.add_css_class("proc-head");
        let mut headings = Vec::with_capacity(Column::ALL.len());
        for col in Column::ALL {
            let button = gtk::Button::new();
            button.add_css_class("alder-th-col");
            match col {
                Column::Name => {
                    button.set_hexpand(true);
                    button.set_halign(gtk::Align::Start);
                }
                Column::Pid => {
                    button.add_css_class("proc-pid-col");
                    button.set_halign(gtk::Align::Start);
                }
                Column::Owner => {
                    button.add_css_class("proc-own-col");
                    button.set_halign(gtk::Align::Start);
                }
                Column::Processor | Column::Memory | Column::Disk => {
                    button.add_css_class("figure-title");
                }
            }
            head.append(&button);
            headings.push((col, button));
        }
        head.append(&line("row-slot"));

        let rows = column("proc-list");
        rows.add_css_class("panel");
        rows.set_overflow(gtk::Overflow::Hidden);
        rows.set_valign(gtk::Align::Start);

        let list = Rc::new(Self {
            head,
            rows,
            headings,
            choices,
            data: RefCell::default(),
            widgets: RefCell::default(),
            ender,
            on_summary: RefCell::default(),
        });

        for &(col, ref button) in &list.headings {
            let weak = Rc::downgrade(&list);
            button.connect_clicked(move |_| {
                if let Some(list) = weak.upgrade() {
                    list.choices.borrow_mut().sort_by(col);
                    list.draw();
                }
            });
        }
        list
    }

    pub fn on_summary(&self, f: impl Fn(&str) + 'static) {
        self.on_summary.replace(Some(Rc::new(f)));
    }

    pub fn set_visible(&self, visible: bool) {
        self.head.set_visible(visible);
        self.rows.set_visible(visible);
    }

    pub fn update(self: &Rc<Self>, table: Option<AllProcesses>) {
        if let Some(ref t) = table {
            self.choices.borrow_mut().reconcile(t);
        } else {
            self.choices.borrow_mut().select(None);
        }
        self.data.replace(table);
        self.draw();
    }

    pub fn summary(&self) -> String {
        let data = self.data.borrow();
        data.as_ref()
            .map_or_else(String::new, |t| t.summary.clone())
    }

    pub fn draw(self: &Rc<Self>) {
        let data = self.data.borrow().clone();
        let choices = *self.choices.borrow();
        let Some(table) = data else {
            let mut widgets = self.widgets.borrow_mut();
            for row in widgets.values() {
                self.rows.remove(&row.root);
            }
            widgets.clear();
            let cb = self.on_summary.borrow().clone();
            if let Some(cb) = cb {
                cb("");
            }
            return;
        };
        let view = table.view(&choices);
        self.update_headings(view.sort, view.descending);
        let cb = self.on_summary.borrow().clone();
        if let Some(cb) = cb {
            cb(&view.summary);
        }

        let mut widgets = self.widgets.borrow_mut();
        let mut keep = BTreeSet::new();
        let mut previous: Option<gtk::Box> = None;
        for entry in &view.rows {
            let pid_ref = entry.process;
            keep.insert(pid_ref);
            let selected = view.selected == Some(pid_ref);
            let row = widgets.entry(pid_ref).or_insert_with(|| {
                let created = RowWidget::new(self, pid_ref);
                self.rows.append(&created.root);
                created
            });
            row.update(entry, selected, &self.ender);
            self.rows.reorder_child_after(&row.root, previous.as_ref());
            previous = Some(row.root.clone());
        }
        widgets.retain(|key, row| {
            let kept = keep.contains(key);
            if !kept {
                self.rows.remove(&row.root);
            }
            kept
        });
    }

    fn update_headings(&self, active: Column, descending: bool) {
        for &(col, ref button) in &self.headings {
            let arrow = if col == active {
                if descending { " ↓" } else { " ↑" }
            } else {
                ""
            };
            let text = format!("{}{arrow}", col.title().to_uppercase());
            if button.label().as_deref() != Some(&text) {
                button.set_label(&text);
                if let Some(l) = button.child().and_downcast::<gtk::Label>() {
                    let align = match col {
                        Column::Name | Column::Pid | Column::Owner => 0.0,
                        Column::Processor | Column::Memory | Column::Disk => 1.0,
                    };
                    l.set_xalign(align);
                }
            }
            if col == active {
                button.add_css_class("on");
            } else {
                button.remove_css_class("on");
            }
        }
    }
}

impl RowWidget {
    fn new(list: &Rc<FlatList>, process: ProcessRef) -> Self {
        let root = line("proc-row");
        let select = gtk::Button::new();
        select.add_css_class("flat");
        select.add_css_class("proc-select");
        select.set_hexpand(true);

        let content = line("proc-cells");
        let name_box = line("proc-name-box");
        name_box.set_hexpand(true);
        let name = label("", "proc-name");
        name.add_css_class("mono");
        name.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let grove_slot = line("proc-chip-slot");
        let ending_slot = line("proc-ending-slot");
        name_box.append(&name);
        name_box.append(&grove_slot);
        name_box.append(&ending_slot);
        content.append(&name_box);

        let pid = label("", "proc-pid");
        pid.set_xalign(0.0);
        pid.set_ellipsize(gtk::pango::EllipsizeMode::End);
        content.append(&pid);

        let owner = label("", "proc-own");
        owner.set_xalign(0.0);
        owner.set_ellipsize(gtk::pango::EllipsizeMode::End);
        content.append(&owner);

        let cpu = label("", "proc-num");
        cpu.set_xalign(1.0);
        content.append(&cpu);

        let memory = label("", "proc-num");
        memory.set_xalign(1.0);
        content.append(&memory);

        let disk = label("", "proc-num");
        disk.set_xalign(1.0);
        content.append(&disk);

        select.set_child(Some(&content));
        let weak = Rc::downgrade(list);
        select.connect_clicked(move |_| {
            if let Some(list) = weak.upgrade() {
                list.choices.borrow_mut().select(Some(process));
                list.draw();
            }
        });

        let end = EndButton::new(&list.ender);
        root.append(&select);
        root.append(&end.slot());

        Self {
            root,
            select,
            name,
            grove_slot,
            ending_slot,
            pid,
            owner,
            cpu,
            memory,
            disk,
            end,
            grove_name: None,
        }
    }

    fn update(&mut self, entry: &ProcessEntry, selected: bool, ender: &Rc<Ender>) {
        if self.name.text().as_str() != entry.name {
            self.name.set_text(&entry.name);
        }
        let wanted_grove = entry.grove.as_ref().and_then(|chip| match chip {
            Chip::Grove { name, .. } => Some(name.as_str().to_owned()),
            _ => None,
        });
        if self.grove_name != wanted_grove {
            while let Some(child) = self.grove_slot.first_child() {
                self.grove_slot.remove(&child);
            }
            if let Some(chip) = &entry.grove {
                self.grove_slot.append(&widgets::chip(chip));
            }
            self.grove_name = wanted_grove;
        }

        let pid_str = entry.process.pid.get().to_string();
        if self.pid.text().as_str() != pid_str {
            self.pid.set_text(&pid_str);
        }
        let owner_str = entry.owner.as_ref().map_or("—", |o| o.as_str());
        if self.owner.text().as_str() != owner_str {
            self.owner.set_text(owner_str);
        }
        let cpu_str = entry.cpu.map_or_else(|| "–".to_owned(), |c| c.to_string());
        if self.cpu.text().as_str() != cpu_str {
            self.cpu.set_text(&cpu_str);
        }
        if entry.cpu_high {
            self.cpu.add_css_class("hi");
        } else {
            self.cpu.remove_css_class("hi");
        }
        if entry.cpu.is_none() {
            self.cpu.add_css_class("lo");
        } else {
            self.cpu.remove_css_class("lo");
        }

        let mem_str = entry.memory.to_string();
        if self.memory.text().as_str() != mem_str {
            self.memory.set_text(&mem_str);
        }

        let disk_str = entry.disk.map_or_else(|| "–".to_owned(), |d| d.to_string());
        if self.disk.text().as_str() != disk_str {
            self.disk.set_text(&disk_str);
        }
        if entry.disk.is_none() {
            self.disk.add_css_class("lo");
        } else {
            self.disk.remove_css_class("lo");
        }

        let status = ender.with(|e| e.status_of_process(entry.process));
        let action = match status {
            Some(s) if s.force_quit => RowAction::ForceQuit(s.job),
            Some(_) => RowAction::Waiting,
            None => RowAction::End,
        };
        let has_pill = self.ending_slot.first_child().is_some();
        if status.is_some() && !has_pill {
            self.ending_slot
                .append(&widgets::status_pill(Tone::Warn, &Text::new("Ending")));
        } else if status.is_none() && has_pill {
            while let Some(child) = self.ending_slot.first_child() {
                self.ending_slot.remove(&child);
            }
        }

        if selected {
            self.root.add_css_class("selected");
        } else {
            self.root.remove_css_class("selected");
        }
        self.select
            .update_state(&[gtk::accessible::State::Selected(Some(selected))]);
        self.select
            .update_property(&[gtk::accessible::Property::Label(&format!(
                "{}, PID {}, owner {}, processor {}, memory {}, disk {}",
                entry.name, pid_str, owner_str, cpu_str, mem_str, disk_str
            ))]);

        // Show End on the selected row (or any row currently in Ending/Force quit).
        let show_target = if selected || action != RowAction::End {
            entry.end.as_ref()
        } else {
            None
        };
        self.end.update(show_target, action);
        if selected && show_target.is_some() {
            self.end.force_visible();
        }
    }
}
