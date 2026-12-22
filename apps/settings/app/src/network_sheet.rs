//! The sheet that asks for a network's password (`21b`): a dialog over the page. It stays up
//! while the model says so, so what was typed survives a wrong password; only its words change.

use std::cell::Cell;
use std::rc::Rc;

use alder_settings_model::Event;
use alder_settings_model::network::{NetworkEvent, Password, Sheet};
use alder_tokens::Tokens;
use libadwaita::gtk;
use libadwaita::gtk::prelude::*;
use libadwaita::{self as adw, prelude::*};

use crate::pages::{Send, icon, text};
use crate::parts::{size, space};

/// The line that says what went wrong: its first words in the warning colour.
struct Problem {
    line: gtk::Box,
    bold: gtk::Label,
    rest: gtk::Label,
}

/// The sheet on screen.
pub struct Live {
    dialog: adw::Dialog,
    shown: Sheet,
    problem: Problem,
    join: gtk::Button,
    /// Set before the app itself closes it, so that is not taken for a person's Cancel.
    closing: Rc<Cell<bool>>,
}

impl Live {
    /// Whether this is the sheet for `sheet`, whatever it now says.
    pub fn fits(&self, sheet: &Sheet) -> bool {
        self.shown.title == sheet.title && self.shown.asks_name == sheet.asks_name
    }

    pub fn show(&mut self, sheet: &Sheet) {
        if let Some((bold, rest)) = &sheet.problem {
            self.problem.bold.set_text(bold.as_str());
            self.problem.rest.set_text(rest.as_str());
        }
        self.problem.line.set_visible(sheet.problem.is_some());
        self.join.set_sensitive(!sheet.joining);
        self.join
            .set_label(if sheet.joining { "Joining…" } else { "Join" });
        self.shown = sheet.clone();
    }

    pub fn close(self) {
        self.closing.set(true);
        self.dialog.force_close();
    }
}

fn button(words: &str, class: &str) -> gtk::Button {
    let button = gtk::Button::with_label(words);
    button.add_css_class(class);
    button
}

pub fn present(sheet: &Sheet, over: &adw::ApplicationWindow, tokens: &Tokens, send: &Send) -> Live {
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    body.add_css_class("settings");
    body.add_css_class("sheet");

    let head = gtk::CenterBox::new();
    head.add_css_class("sheet-head");
    let title = text(sheet.title.as_str(), "sheet-title");
    title.set_accessible_role(gtk::AccessibleRole::Heading);
    head.set_center_widget(Some(&title));
    let close = gtk::Button::new();
    close.set_child(Some(&icon("x")));
    close.add_css_class("arrow");
    close.set_valign(gtk::Align::Center);
    close.update_property(&[gtk::accessible::Property::Label("Close")]);
    head.set_end_widget(Some(&close));
    body.append(&head);

    let inside = gtk::Box::new(gtk::Orientation::Vertical, space(tokens, "3"));
    inside.add_css_class("sheet-body");
    let lead = text(sheet.lead.as_str(), "lead");
    lead.set_wrap(true);
    inside.append(&lead);
    let name = sheet.asks_name.then(|| {
        let entry = gtk::Entry::new();
        entry.add_css_class("field");
        entry.set_placeholder_text(Some("Network name"));
        entry.update_property(&[gtk::accessible::Property::Label("Network name")]);
        inside.append(&entry);
        entry
    });
    let password = gtk::PasswordEntry::new();
    password.add_css_class("field");
    password.set_show_peek_icon(true);
    password.update_property(&[gtk::accessible::Property::Label("Password")]);
    inside.append(&password);
    let problem = Problem {
        line: gtk::Box::new(gtk::Orientation::Horizontal, space(tokens, "1")),
        bold: text("", "problem-head"),
        rest: text("", "problem"),
    };
    problem.line.set_accessible_role(gtk::AccessibleRole::Alert);
    problem.rest.set_wrap(true);
    problem.line.append(&problem.bold);
    problem.line.append(&problem.rest);
    problem.line.set_visible(false);
    inside.append(&problem.line);
    body.append(&inside);

    let foot = gtk::Box::new(gtk::Orientation::Horizontal, space(tokens, "2"));
    foot.add_css_class("sheet-foot");
    let note = text("It is remembered.", "note");
    note.set_hexpand(true);
    foot.append(&note);
    let cancel = button("Cancel", "soft");
    let join = button("Join", "primary");
    foot.append(&cancel);
    foot.append(&join);
    body.append(&foot);

    let dialog = adw::Dialog::builder()
        .content_width(size(tokens, "settings-sheet-width"))
        .child(&body)
        .build();
    dialog.set_title(sheet.title.as_str());

    let submit = {
        let (send, name, password) = (Rc::clone(send), name.clone(), password.clone());
        move || {
            send(Event::Network(NetworkEvent::Submit {
                name: name
                    .as_ref()
                    .map_or_else(String::new, |e| e.text().to_string()),
                password: Password(password.text().to_string()),
            }));
        }
    };
    let submit = Rc::new(submit);
    let asked = Rc::clone(&submit);
    join.connect_clicked(move |_| asked());
    password.connect_activate(move |_| submit());
    for button in [&close, &cancel] {
        let dialog = dialog.clone();
        button.connect_clicked(move |_| {
            dialog.close();
        });
    }
    let closing = Rc::new(Cell::new(false));
    let (ours, send) = (Rc::clone(&closing), Rc::clone(send));
    // Escape, the cross and Cancel end up here.
    dialog.connect_closed(move |_| {
        if !ours.get() {
            send(Event::Network(NetworkEvent::Dismiss));
        }
    });
    let mut live = Live {
        dialog: dialog.clone(),
        shown: sheet.clone(),
        problem,
        join,
        closing,
    };
    live.show(sheet);
    dialog.present(Some(over));
    match &name {
        Some(entry) => entry.grab_focus(),
        None => password.grab_focus(),
    };
    live
}
