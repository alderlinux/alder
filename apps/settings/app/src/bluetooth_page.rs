//! The Bluetooth page as widgets (`13m` to `13p`): a function of the model's view, and the sheet
//! over it. It keeps nothing.

use std::cell::Cell;
use std::rc::Rc;

use alder_settings_model::Event;
use alder_settings_model::bluetooth::{
    BluetoothEvent, BluetoothView, CodecRow, Detail, FoundRow, Listening, MineRow, Overview, Sheet,
    Use,
};
use alder_tokens::Tokens;
use libadwaita::gtk;
use libadwaita::gtk::prelude::*;
use libadwaita::{self as adw, prelude::*};

use crate::pages::{self as page, Send, focus_name, icon, text};
use crate::parts::{card, row, size, space, tile, words};

fn on_click(button: &gtk::Button, send: &Send, event: BluetoothEvent) {
    let send = Rc::clone(send);
    button.connect_clicked(move |_| send(Event::Bluetooth(event.clone())));
}

fn soft(name: &str, words: &str) -> gtk::Button {
    let button = gtk::Button::with_label(words);
    button.add_css_class("soft");
    button.set_valign(gtk::Align::Center);
    button.set_widget_name(&focus_name(name));
    button
}

fn notice(column: &gtk::Box, words: &str) {
    let banner = text(words, "notice");
    banner.set_wrap(true);
    banner.set_accessible_role(gtk::AccessibleRole::Alert);
    column.append(&banner);
}

fn mine(tokens: &Tokens, index: usize, device: &MineRow, send: &Send) -> gtk::Button {
    let button = gtk::Button::new();
    button.add_css_class("device");
    button.set_widget_name(&focus_name(&format!("device-{index}")));
    button.update_property(&[gtk::accessible::Property::Label(device.label.as_str())]);
    let inside = row(tokens, Some("tall"));
    inside.append(&tile(tokens, device.icon.as_str(), None));
    inside.append(&words(device.title.as_str(), device.detail.as_str()));
    if let Some((percent, glyph, low)) = &device.battery {
        let meter = gtk::Box::new(gtk::Orientation::Horizontal, space(tokens, "1"));
        meter.add_css_class("meter");
        if *low {
            meter.add_css_class("low");
        }
        meter.append(&icon(glyph.as_str()));
        meter.append(&text(percent.as_str(), "figure"));
        inside.append(&meter);
    }
    let arrow = icon("chevron-right");
    arrow.add_css_class("faint");
    inside.append(&arrow);
    button.set_child(Some(&inside));
    on_click(&button, send, BluetoothEvent::Open(device.id.clone()));
    button
}

fn found(tokens: &Tokens, index: usize, device: &FoundRow, send: &Send) -> gtk::Box {
    let line = row(tokens, Some("tall"));
    line.append(&tile(tokens, device.icon.as_str(), None));
    line.append(&words(device.title.as_str(), device.detail.as_str()));
    let pair = soft(&format!("pair-{index}"), "Pair");
    pair.update_property(&[gtk::accessible::Property::Label(device.label.as_str())]);
    on_click(&pair, send, BluetoothEvent::Pair(device.id.clone()));
    line.append(&pair);
    line
}

fn overview(column: &gtk::Box, tokens: &Tokens, list: &Overview, send: &Send) {
    if let Some(words) = &list.notice {
        notice(column, words.as_str());
    }
    let top = card();
    let line = row(tokens, Some("tall"));
    line.append(&words("Bluetooth", list.line.as_str()));
    if let Some(on) = list.power {
        let switch = gtk::Switch::new();
        switch.set_active(on);
        switch.set_valign(gtk::Align::Center);
        switch.set_widget_name(&focus_name("bluetooth"));
        switch.update_property(&[gtk::accessible::Property::Label("Bluetooth")]);
        let send = Rc::clone(send);
        switch.connect_state_set(move |_, on| {
            send(Event::Bluetooth(BluetoothEvent::SetPower(on)));
            gtk::glib::Propagation::Stop
        });
        line.append(&switch);
    }
    top.append(&line);
    column.append(&top);
    if !list.mine.is_empty() {
        page::group(column, "Your devices", false);
        let devices = card();
        for (index, device) in list.mine.iter().enumerate() {
            devices.append(&mine(tokens, index, device, send));
        }
        column.append(&devices);
    }
    let Some(nearby) = &list.nearby else {
        return;
    };
    let heading = gtk::Box::new(gtk::Orientation::Horizontal, space(tokens, "3"));
    heading.add_css_class("group-title");
    let title = text("Nearby", "heading-words");
    title.set_accessible_role(gtk::AccessibleRole::Heading);
    heading.append(&title);
    let looking = gtk::Box::new(gtk::Orientation::Horizontal, space(tokens, "2"));
    looking.add_css_class("meter");
    // With motion switched off, a still glyph says the same.
    if gtk::Settings::default().is_none_or(|s| s.is_gtk_enable_animations()) {
        let spinner = gtk::Spinner::new();
        spinner.start();
        looking.append(&spinner);
    } else {
        looking.append(&icon("refresh-cw"));
    }
    looking.append(&text("Looking…", "figure"));
    heading.append(&looking);
    column.append(&heading);
    if !nearby.is_empty() {
        let devices = card();
        for (index, device) in nearby.iter().enumerate() {
            devices.append(&found(tokens, index, device, send));
        }
        column.append(&devices);
    }
}

fn codec(tokens: &Tokens, id: &Detail, line: &CodecRow, send: &Send) -> gtk::Button {
    let button = gtk::Button::builder()
        .accessible_role(gtk::AccessibleRole::Radio)
        .build();
    button.add_css_class("device");
    button.set_widget_name(&focus_name(&format!("codec-{}", line.title.as_str())));
    button.update_property(&[gtk::accessible::Property::Label(line.title.as_str())]);
    button.update_state(&[gtk::accessible::State::Checked(if line.chosen {
        gtk::AccessibleTristate::True
    } else {
        gtk::AccessibleTristate::False
    })]);
    button.set_sensitive(line.supported);
    let inside = row(tokens, Some("tight"));
    let radio = gtk::CenterBox::new();
    radio.add_css_class("radio");
    radio.set_valign(gtk::Align::Center);
    if line.chosen {
        radio.add_css_class("on");
        radio.set_center_widget(Some(&page::check(tokens)));
    }
    inside.append(&radio);
    let note = line.note.as_ref().map_or("", |n| n.as_str());
    inside.append(&words(line.title.as_str(), note));
    button.set_child(Some(&inside));
    on_click(
        &button,
        send,
        BluetoothEvent::SetCodec(id.id.clone(), line.codec),
    );
    button
}

fn sound(column: &gtk::Box, tokens: &Tokens, detail: &Detail, sound: &Listening, send: &Send) {
    page::group(column, "Sound", false);
    let list = card();
    let line = row(tokens, None);
    line.append(&words(
        "Use for",
        "Calls use a different profile, with lower quality.",
    ));
    let choice = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    choice.add_css_class("segmented");
    choice.set_valign(gtk::Align::Center);
    for (used_for, label) in [(Use::Music, "Music"), (Use::Calls, "Calls")] {
        let button = gtk::Button::with_label(label);
        button.set_widget_name(&focus_name(&format!("use-{label}")));
        let on = sound.used_for == used_for;
        if on {
            button.add_css_class("on");
        }
        button.update_state(&[gtk::accessible::State::Pressed(if on {
            gtk::AccessibleTristate::True
        } else {
            gtk::AccessibleTristate::False
        })]);
        button.set_sensitive(used_for == Use::Music || sound.takes_calls);
        on_click(
            &button,
            send,
            BluetoothEvent::UseFor(detail.id.clone(), used_for),
        );
        choice.append(&button);
    }
    line.append(&choice);
    list.append(&line);
    column.append(&list);
    page::group(column, "Codec", false);
    let under = text(sound.line.as_str(), "under");
    under.set_wrap(true);
    column.append(&under);
    let codecs = card();
    for line in &sound.codecs {
        codecs.append(&codec(tokens, detail, line, send));
    }
    column.append(&codecs);
}

fn detail(column: &gtk::Box, tokens: &Tokens, detail: &Detail, send: &Send) {
    if let Some(words) = &detail.notice {
        notice(column, words.as_str());
    }
    let head = gtk::Box::new(gtk::Orientation::Horizontal, space(tokens, "3"));
    head.add_css_class("device-head");
    let glyph = tile(tokens, detail.icon.as_str(), None);
    glyph.add_css_class("large");
    let side = size(tokens, "settings-glyph").saturating_add(space(tokens, "4"));
    glyph.set_size_request(side, side);
    head.append(&glyph);
    let named = gtk::Box::new(gtk::Orientation::Vertical, 0);
    named.set_valign(gtk::Align::Center);
    named.set_hexpand(true);
    let title = text(detail.title.as_str(), "device-name");
    title.set_accessible_role(gtk::AccessibleRole::Heading);
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    named.append(&title);
    named.append(&text(detail.state.as_str(), "hint"));
    head.append(&named);
    let connect = soft(
        "connect",
        if detail.connected {
            "Disconnect"
        } else {
            "Connect"
        },
    );
    on_click(
        &connect,
        send,
        BluetoothEvent::SetConnected(detail.id.clone(), !detail.connected),
    );
    head.append(&connect);
    let rename = soft("rename", "Rename…");
    on_click(&rename, send, BluetoothEvent::AskName);
    head.append(&rename);
    if detail.takes_files {
        let file = soft("send-file", "Send a file…");
        on_click(&file, send, BluetoothEvent::SendFile(detail.id.clone()));
        head.append(&file);
    }
    column.append(&head);
    if let Some(listening) = &detail.sound {
        sound(column, tokens, detail, listening, send);
    }
    let list = card();
    list.add_css_class("apart");
    let line = row(tokens, None);
    line.append(&words(
        "Forget this device",
        "It will need to be paired again to connect.",
    ));
    let forget = soft("forget", "Forget");
    forget.add_css_class("danger");
    on_click(&forget, send, BluetoothEvent::Forget(detail.id.clone()));
    line.append(&forget);
    list.append(&line);
    column.append(&list);
}

pub fn build(view: &BluetoothView, tokens: &Tokens, send: &Send) -> gtk::Widget {
    let column = page::column(tokens);
    match &view.detail {
        Some(open) => detail(&column, tokens, open, send),
        None => overview(&column, tokens, &view.list, send),
    }
    page::scrolled(&column, tokens)
}

/// The sheet on screen.
pub struct Live {
    dialog: adw::Dialog,
    shown: Sheet,
    /// Set before the app itself closes it, so that is not taken for a person's Cancel.
    closing: Rc<Cell<bool>>,
}

impl Live {
    /// Whether this already says what `sheet` says.
    pub fn fits(&self, sheet: &Sheet) -> bool {
        &self.shown == sheet
    }

    pub fn close(self) {
        self.closing.set(true);
        self.dialog.force_close();
    }
}

pub fn present(sheet: &Sheet, over: &adw::ApplicationWindow, tokens: &Tokens, send: &Send) -> Live {
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    body.add_css_class("settings");
    body.add_css_class("sheet");
    let title = match sheet {
        Sheet::Pair { title, .. } => title.as_str(),
        Sheet::Name { .. } => "Rename this device",
    };

    let head = gtk::CenterBox::new();
    head.add_css_class("sheet-head");
    let heading = text(title, "sheet-title");
    heading.set_accessible_role(gtk::AccessibleRole::Heading);
    head.set_center_widget(Some(&heading));
    let close = gtk::Button::new();
    close.set_child(Some(&icon("x")));
    close.add_css_class("arrow");
    close.set_valign(gtk::Align::Center);
    close.update_property(&[gtk::accessible::Property::Label("Close")]);
    head.set_end_widget(Some(&close));
    body.append(&head);

    let inside = gtk::Box::new(gtk::Orientation::Vertical, space(tokens, "3"));
    inside.add_css_class("sheet-body");
    let foot = gtk::Box::new(gtk::Orientation::Horizontal, space(tokens, "2"));
    foot.add_css_class("sheet-foot");
    let cancel = gtk::Button::with_label("Cancel");
    cancel.add_css_class("soft");
    let primary = |words: &str| {
        let button = gtk::Button::with_label(words);
        button.add_css_class("primary");
        button
    };
    let mut focus: gtk::Widget = cancel.clone().upcast();
    match sheet {
        Sheet::Pair {
            lead,
            figures,
            note,
            confirm,
            ..
        } => {
            let lead = text(lead.as_str(), "ask");
            lead.set_wrap(true);
            lead.set_xalign(0.5);
            lead.set_justify(gtk::Justification::Center);
            inside.append(&lead);
            if let Some(figures) = figures {
                let figures = text(figures.as_str(), "figures");
                figures.set_xalign(0.5);
                inside.append(&figures);
            }
            let note = text(note.as_str(), "note");
            note.set_hexpand(true);
            foot.append(&note);
            foot.append(&cancel);
            if *confirm {
                let pair = primary("Pair");
                on_click(&pair, send, BluetoothEvent::Confirm);
                foot.append(&pair);
            }
        }
        Sheet::Name { current } => {
            let entry = gtk::Entry::new();
            entry.add_css_class("field");
            entry.set_text(current.as_str());
            entry.update_property(&[gtk::accessible::Property::Label("Name")]);
            inside.append(&entry);
            let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            spacer.set_hexpand(true);
            foot.append(&spacer);
            foot.append(&cancel);
            let rename = primary("Rename");
            foot.append(&rename);
            let (asked, typed) = (Rc::clone(send), entry.clone());
            let submit = Rc::new(move || {
                asked(Event::Bluetooth(BluetoothEvent::Rename(
                    typed.text().to_string(),
                )));
            });
            let pressed = Rc::clone(&submit);
            rename.connect_clicked(move |_| pressed());
            entry.connect_activate(move |_| submit());
            focus = entry.upcast();
        }
    }
    body.append(&inside);
    body.append(&foot);

    let dialog = adw::Dialog::builder()
        .content_width(size(tokens, "settings-sheet-width"))
        .child(&body)
        .build();
    dialog.set_title(title);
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
            send(Event::Bluetooth(BluetoothEvent::Dismiss));
        }
    });
    dialog.present(Some(over));
    focus.grab_focus();
    Live {
        dialog,
        shown: sheet.clone(),
        closing,
    }
}
