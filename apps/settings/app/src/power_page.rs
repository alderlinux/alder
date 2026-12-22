//! The Power page as widgets (`21i`, `21j`): a function of the model's view. It keeps nothing.

use std::rc::Rc;

use alder_settings_model::Event;
use alder_settings_model::power::{Choice, ChoiceRow, ModeRow, Power, PowerEvent, Setting};
use alder_tokens::Tokens;
use libadwaita::gtk;
use libadwaita::gtk::prelude::*;

use crate::pages::{self as page, Send, focus_name, text};
use crate::parts::{card, row, size, space, tile, words};

fn battery(page: &Power, tokens: &Tokens, send: &Send) -> Option<gtk::Box> {
    let battery = page.battery.as_ref()?;
    let list = card();
    let line = row(tokens, None);
    line.append(&tile(tokens, battery.icon.as_str(), Some("ok")));
    let column = gtk::Box::new(gtk::Orientation::Vertical, space(tokens, "2"));
    column.set_hexpand(true);
    column.set_valign(gtk::Align::Center);
    column.append(&text(battery.words.as_str(), "row-title"));
    let bar = gtk::ProgressBar::new();
    bar.add_css_class("level");
    bar.set_fraction(f64::from(battery.percent) / 100.0);
    bar.update_property(&[gtk::accessible::Property::Label("Battery")]);
    column.append(&bar);
    line.append(&column);
    list.append(&line);
    let line = row(tokens, Some("tight"));
    line.append(&words("Show the percentage in the taskbar", ""));
    let switch = gtk::Switch::new();
    switch.set_active(battery.in_taskbar);
    switch.set_valign(gtk::Align::Center);
    switch.set_widget_name(&focus_name("percent"));
    switch.update_property(&[gtk::accessible::Property::Label(
        "Show the percentage in the taskbar",
    )]);
    let asked = Rc::clone(send);
    switch.connect_state_set(move |_, on| {
        asked(Event::Power(PowerEvent::Choose(Setting::Percent(on))));
        // The switch shows the file, which the next view carries.
        gtk::glib::Propagation::Stop
    });
    line.append(&switch);
    list.append(&line);
    Some(list)
}

fn mode(tokens: &Tokens, mode: &ModeRow, send: &Send) -> gtk::Button {
    let button = gtk::Button::builder()
        .accessible_role(gtk::AccessibleRole::Radio)
        .build();
    button.add_css_class("device");
    button.set_widget_name(&focus_name(&format!("mode-{}", mode.mode.id())));
    page::name(&button, &mode.label);
    button.update_state(&[gtk::accessible::State::Checked(if mode.chosen {
        gtk::AccessibleTristate::True
    } else {
        gtk::AccessibleTristate::False
    })]);
    let inside = row(tokens, None);
    let radio = gtk::CenterBox::new();
    radio.add_css_class("radio");
    radio.set_valign(gtk::Align::Center);
    if mode.chosen {
        radio.add_css_class("on");
        radio.set_center_widget(Some(&page::check(tokens)));
    }
    inside.append(&radio);
    inside.append(&tile(tokens, mode.icon.as_str(), None));
    inside.append(&words(mode.title.as_str(), mode.detail.as_str()));
    button.set_child(Some(&inside));
    let (send, chosen) = (Rc::clone(send), mode.mode);
    button.connect_clicked(move |_| send(Event::Power(PowerEvent::ChooseMode(chosen))));
    button
}

fn list_of(choice: &Choice, name: &str, send: &Send) -> gtk::DropDown {
    let names: Vec<&str> = choice.options.iter().map(|(t, _)| t.as_str()).collect();
    let list = gtk::DropDown::from_strings(&names);
    list.add_css_class("choice");
    list.set_valign(gtk::Align::Center);
    list.set_widget_name(&focus_name(name));
    list.set_sensitive(!choice.read_only);
    list.update_property(&[gtk::accessible::Property::Label(choice.label.as_str())]);
    list.set_selected(u32::try_from(choice.selected).unwrap_or(0));
    let settings: Vec<Setting> = choice.options.iter().map(|(_, s)| *s).collect();
    let send = Rc::clone(send);
    list.connect_selected_notify(move |list| {
        let chosen = usize::try_from(list.selected()).ok();
        if let Some(setting) = chosen.and_then(|i| settings.get(i)) {
            send(Event::Power(PowerEvent::Choose(*setting)));
        }
    });
    list
}

fn choices(
    tokens: &Tokens,
    class: Option<&str>,
    of: &ChoiceRow,
    name: &str,
    send: &Send,
) -> gtk::Box {
    let line = row(tokens, class);
    line.append(&words(
        of.title.as_str(),
        of.detail.as_ref().map_or("", |d| d.as_str()),
    ));
    for (index, choice) in of.choices.iter().enumerate() {
        let pair = gtk::Box::new(gtk::Orientation::Horizontal, space(tokens, "2"));
        if let Some(caption) = &choice.caption {
            pair.append(&text(caption.as_str(), "caption-before"));
        }
        pair.append(&list_of(choice, &format!("choice-{name}-{index}"), send));
        line.append(&pair);
    }
    line
}

/// The page under its header.
pub fn build(view: &Power, tokens: &Tokens, send: &Send) -> gtk::Widget {
    let column = page::column(tokens);
    let mut first = true;
    let mut group = |column: &gtk::Box, title: &str| {
        page::group(column, title, std::mem::take(&mut first));
    };
    if let Some(list) = battery(view, tokens, send) {
        group(&column, "Battery");
        column.append(&list);
    }
    if !view.modes.is_empty() {
        group(&column, "Power mode");
        let list = card();
        for row in &view.modes {
            list.append(&mode(tokens, row, send));
        }
        column.append(&list);
    }
    if !view.idle.is_empty() {
        group(&column, "When idle");
        let list = card();
        // Two lists a row sit closer than one.
        let tight = view.idle.iter().any(|r| r.choices.len() > 1);
        for (index, idle) in view.idle.iter().enumerate() {
            list.append(&choices(
                tokens,
                tight.then_some("tight"),
                idle,
                &format!("idle{index}"),
                send,
            ));
        }
        column.append(&list);
    }
    for (title, name, one) in [
        ("Lid", "lid", &view.lid),
        ("Power button", "button", &view.button),
    ] {
        if let Some(one) = one {
            group(&column, title);
            let list = card();
            list.append(&choices(tokens, None, one, name, send));
            column.append(&list);
        }
    }
    if let Some(notice) = &view.notice {
        let notice = text(notice.as_str(), "hint");
        notice.set_wrap(true);
        notice.set_margin_top(space(tokens, "3"));
        notice.set_width_request(size(tokens, "settings-slider"));
        column.append(&notice);
    }
    page::scrolled(&column, tokens)
}
