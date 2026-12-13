//! The header and the folder context menu use the same kit handoff group.
use alder_files_model::{
    EntryKey, EntryView,
    doors::{Doors, HomeNotes, Pick},
};
use alder_ui::widgets;
use alder_view::{Chip, OpenIn};
use libadwaita::{gtk, prelude::*};
use std::rc::Rc;

pub fn banner(
    chip: &Chip,
    doors: &Doors,
    notes: Option<&HomeNotes>,
    offers: &OpenIn,
    picked: impl Fn(Pick) + 'static,
) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.add_css_class("files-project");
    let words = gtk::Box::new(gtk::Orientation::Vertical, 0);
    words.set_hexpand(true);
    let title = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    title.add_css_class("files-grove-title");
    title.append(&widgets::chip(chip));
    let (tone, status) = doors.status();
    title.append(&widgets::status_pill(tone, &status));
    words.append(&title);
    let detail = gtk::Label::new(Some(&doors.explanation(notes)));
    detail.add_css_class("files-sort");
    detail.set_xalign(0.0);
    detail.set_ellipsize(gtk::pango::EllipsizeMode::End);
    words.append(&detail);
    row.append(&words);
    let picked = Rc::new(picked);
    if doors.can_start() {
        let start = gtk::Button::with_label("Start");
        start.add_css_class("alder-btn");
        start.set_valign(gtk::Align::Center);
        let action = picked.clone();
        start.connect_clicked(move |_| action(Pick::Start));
        row.append(&start);
    }
    let bar = widgets::open_in_bar(offers, move |id| picked(Pick::Open(id.clone())));
    bar.set_valign(gtk::Align::Center);
    row.append(&bar);
    row
}

pub type FolderMenu = Rc<dyn Fn(&gtk::Widget, &EntryKey)>;

pub fn bind(widget: &impl IsA<gtk::Widget>, entry: &EntryView, menu: Option<&FolderMenu>) {
    let Some(menu) = menu.cloned() else { return };
    if entry.kind != alder_fileops::EntryKind::Folder {
        return;
    }
    let key = entry.key.clone();
    let click = gtk::GestureClick::new();
    click.set_button(gtk::gdk::BUTTON_SECONDARY);
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    click.connect_pressed(move |gesture, _, _, _| {
        if let Some(widget) = gesture.widget() {
            gesture.set_state(gtk::EventSequenceState::Claimed);
            menu(&widget, &key);
        }
    });
    widget.add_controller(click);
}

pub fn popup(
    anchor: &gtk::Widget,
    offers: &OpenIn,
    open: impl Fn() + 'static,
    pick: impl Fn(Pick) + 'static,
) {
    let popover = gtk::Popover::new();
    popover.set_parent(anchor);
    popover.set_has_arrow(false);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let button = gtk::Button::with_label("Open");
    button.set_has_frame(false);
    button.add_css_class("alder-mi");
    let weak = popover.downgrade();
    button.connect_clicked(move |_| {
        if let Some(menu) = weak.upgrade().filter(|menu| menu.is_mapped()) {
            menu.popdown();
            open();
        }
    });
    body.append(&button);
    if !offers.items.is_empty() {
        body.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let weak = popover.downgrade();
        body.append(&widgets::open_in(offers, move |id| {
            if let Some(menu) = weak.upgrade().filter(|menu| menu.is_mapped()) {
                menu.popdown();
                pick(Pick::Open(id.clone()));
            }
        }));
    }
    popover.set_child(Some(&body));
    popover.connect_closed(|menu| menu.unparent());
    popover.popup();
}
