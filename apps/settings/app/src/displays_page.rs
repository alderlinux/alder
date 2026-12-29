//! Settings → Displays (`#1450`): the Night light section (toggle, schedule, colour temperature)
//! and the Display arrangement handoff to KDE's display settings (`kcm_kscreen`).

use std::rc::Rc;

use alder_settings_model::Event;
use alder_settings_model::displays::{
    Displays, DisplaysEvent, MAX_TEMPERATURE, MIN_TEMPERATURE, NightLightSchedule,
    TEMPERATURE_PRESETS, TEMPERATURE_STEP, TimeOption,
};
use alder_tokens::Tokens;
use libadwaita::gtk;
use libadwaita::gtk::prelude::*;

use crate::pages::{self as page, Send, focus_name, icon, name, text};
use crate::parts::{card, row, size, space, tile, words};

fn segmented_schedule(active: NightLightSchedule, sensitive: bool, send: &Send) -> gtk::Box {
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    bar.add_css_class("alder-segmented");
    bar.set_valign(gtk::Align::Center);
    bar.set_sensitive(sensitive);
    for schedule in NightLightSchedule::ALL {
        let chosen = schedule == active;
        let btn = gtk::Button::with_label(schedule.label());
        btn.set_has_frame(false);
        btn.set_widget_name(&focus_name(&format!("night-schedule-{}", schedule.id())));
        if chosen {
            btn.add_css_class("on");
        }
        btn.update_state(&[gtk::accessible::State::Pressed(if chosen {
            gtk::AccessibleTristate::True
        } else {
            gtk::AccessibleTristate::False
        })]);
        let send = Rc::clone(send);
        btn.connect_clicked(move |_| {
            send(Event::Displays(DisplaysEvent::SetSchedule(schedule)));
        });
        bar.append(&btn);
    }
    bar
}

fn time_dropdown(
    options: &[TimeOption],
    selected: usize,
    widget_id: &str,
    a11y_label: &str,
    sensitive: bool,
    on_pick: impl Fn(u16) + 'static,
) -> gtk::DropDown {
    let labels: Vec<&str> = options.iter().map(|o| o.label.as_str()).collect();
    let list = gtk::DropDown::from_strings(&labels);
    list.add_css_class("choice");
    list.set_valign(gtk::Align::Center);
    list.set_widget_name(&focus_name(widget_id));
    list.set_sensitive(sensitive);
    list.update_property(&[gtk::accessible::Property::Label(a11y_label)]);
    list.set_selected(u32::try_from(selected).unwrap_or(0));
    let values: Vec<u16> = options.iter().map(|o| o.hhmm).collect();
    list.connect_selected_notify(move |dd| {
        let idx = usize::try_from(dd.selected()).ok();
        if let Some(&hhmm) = idx.and_then(|i| values.get(i)) {
            on_pick(hhmm);
        }
    });
    list
}

fn temperature_presets(active_kelvin: u32, sensitive: bool, send: &Send) -> gtk::Box {
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    bar.add_css_class("alder-segmented");
    bar.set_valign(gtk::Align::Center);
    bar.set_sensitive(sensitive);
    for (label, kelvin) in TEMPERATURE_PRESETS {
        let chosen = active_kelvin == kelvin;
        let btn = gtk::Button::with_label(label);
        btn.set_has_frame(false);
        btn.set_widget_name(&focus_name(&format!("night-temp-{kelvin}")));
        if chosen {
            btn.add_css_class("on");
        }
        btn.update_state(&[gtk::accessible::State::Pressed(if chosen {
            gtk::AccessibleTristate::True
        } else {
            gtk::AccessibleTristate::False
        })]);
        let send = Rc::clone(send);
        btn.connect_clicked(move |_| {
            send(Event::Displays(DisplaysEvent::SetTemperature(kelvin)));
        });
        bar.append(&btn);
    }
    bar
}

fn kscreen_card(view: &Displays, tokens: &Tokens, send: &Send) -> gtk::Box {
    let inside = gtk::Box::new(gtk::Orientation::Horizontal, space(tokens, "3"));
    inside.append(&tile(tokens, "monitor", None));
    inside.append(&words(
        view.kscreen.title.as_str(),
        view.kscreen.hint.as_str(),
    ));
    let out = icon("external-link");
    out.add_css_class("about-out");
    inside.append(&out);

    let button = gtk::Button::new();
    button.add_css_class("list-row");
    button.add_css_class("single");
    button.set_child(Some(&inside));
    button.set_widget_name(&focus_name("kscreen"));
    name(&button, &view.kscreen.label);
    let send = Rc::clone(send);
    button.connect_clicked(move |_| send(Event::Displays(DisplaysEvent::OpenKscreen)));

    let list = card();
    list.append(&button);
    list
}

/// Builds Settings → Displays under the header.
pub fn build(view: &Displays, tokens: &Tokens, send: &Send) -> gtk::Widget {
    let column = page::column(tokens);
    let nl = &view.night_light;
    let controls_active = nl.available && nl.enabled;

    page::group(&column, "Night light", true);
    let list = card();

    // Master Night light toggle row.
    let toggle_row = row(tokens, None);
    let tile_class = (nl.available && nl.enabled).then_some("busy");
    toggle_row.append(&tile(tokens, nl.icon.as_str(), tile_class));
    toggle_row.append(&words(nl.title.as_str(), nl.hint.as_str()));
    let switch = gtk::Switch::new();
    switch.set_active(nl.enabled);
    switch.set_sensitive(nl.available);
    switch.set_valign(gtk::Align::Center);
    switch.set_widget_name(&focus_name("night-light-enabled"));
    name(&switch, &nl.switch_label);
    let send_toggle = Rc::clone(send);
    switch.connect_state_set(move |_, on| {
        send_toggle(Event::Displays(DisplaysEvent::SetEnabled(on)));
        gtk::glib::Propagation::Stop
    });
    toggle_row.append(&switch);
    list.append(&toggle_row);

    // Schedule mode row.
    let sched_row = row(tokens, None);
    sched_row.append(&words("Schedule", nl.schedule.detail()));
    sched_row.append(&segmented_schedule(nl.schedule, controls_active, send));
    list.append(&sched_row);

    // Manual start/end time row (only when Manual schedule is selected).
    if nl.schedule == NightLightSchedule::Manual {
        let times_row = row(tokens, Some("tight"));
        times_row.append(&words(
            "Schedule times",
            "When Night light turns on in the evening and off in the morning.",
        ));

        let from_pair = gtk::Box::new(gtk::Orientation::Horizontal, space(tokens, "2"));
        from_pair.append(&text("From", "caption-before"));
        let send_from = Rc::clone(send);
        from_pair.append(&time_dropdown(
            &nl.evening_options,
            nl.evening_selected,
            "night-from",
            "Night light start time",
            controls_active,
            move |hhmm| send_from(Event::Displays(DisplaysEvent::SetEveningBegin(hhmm))),
        ));
        times_row.append(&from_pair);

        let until_pair = gtk::Box::new(gtk::Orientation::Horizontal, space(tokens, "2"));
        until_pair.append(&text("Until", "caption-before"));
        let send_until = Rc::clone(send);
        until_pair.append(&time_dropdown(
            &nl.morning_options,
            nl.morning_selected,
            "night-until",
            "Night light end time",
            controls_active,
            move |hhmm| send_until(Event::Displays(DisplaysEvent::SetMorningBegin(hhmm))),
        ));
        times_row.append(&until_pair);

        list.append(&times_row);
    }

    // Colour temperature slider + value readout row.
    let temp_row = row(tokens, None);
    temp_row.append(&words(
        "Colour temperature",
        "Lower values are warmer and reduce blue light.",
    ));
    let scale = gtk::Scale::with_range(
        gtk::Orientation::Horizontal,
        f64::from(MIN_TEMPERATURE),
        f64::from(MAX_TEMPERATURE),
        f64::from(TEMPERATURE_STEP),
    );
    scale.set_draw_value(false);
    scale.set_value(f64::from(nl.temperature));
    scale.set_sensitive(controls_active);
    scale.set_size_request(size(tokens, "settings-slider"), -1);
    scale.set_valign(gtk::Align::Center);
    scale.set_widget_name(&focus_name("night-temp-slider"));
    scale.update_property(&[gtk::accessible::Property::Label(
        "Night light colour temperature",
    )]);
    let readout = gtk::Label::new(Some(nl.temperature_text.as_str()));
    readout.add_css_class("number");
    readout.set_xalign(1.0);
    readout.set_size_request(size(tokens, "settings-value-width"), -1);
    let send_temp = Rc::clone(send);
    let current_temp = nl.temperature;
    scale.connect_value_changed(move |s| {
        let rounded = (s.value() / f64::from(TEMPERATURE_STEP)).round() as u32 * TEMPERATURE_STEP;
        if rounded != current_temp {
            send_temp(Event::Displays(DisplaysEvent::SetTemperature(rounded)));
        }
    });
    temp_row.append(&scale);
    temp_row.append(&readout);
    list.append(&temp_row);

    // Quick temperature presets row.
    let preset_row = row(tokens, Some("tight"));
    preset_row.append(&words("Warmth preset", ""));
    preset_row.append(&temperature_presets(nl.temperature, controls_active, send));
    list.append(&preset_row);

    column.append(&list);

    // Display arrangement handoff to KDE's kcm_kscreen.
    page::group(&column, "Display arrangement", false);
    column.append(&kscreen_card(view, tokens, send));

    if let Some(notice) = &view.notice {
        let label = text(notice.as_str(), "hint");
        label.set_wrap(true);
        label.set_margin_top(space(tokens, "3"));
        column.append(&label);
    }

    page::scrolled(&column, tokens)
}
