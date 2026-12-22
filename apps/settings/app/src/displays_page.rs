//! The Displays page as widgets (`21f`, `21h`) and the question over it (`21g`): functions of the
//! model's view. The desks can be dragged, or moved with the arrow keys.

use std::rc::Rc;

use alder_settings_model::displays::{
    Ask, Choice, Connector, Desk, Detail, Displays, DisplaysEvent,
};
use alder_settings_model::{Event, Preview};
use alder_tokens::Tokens;
use libadwaita as adw;
use libadwaita::gtk;
use libadwaita::gtk::prelude::*;
use libadwaita::gtk::{gdk, glib};
use libadwaita::prelude::*;

use crate::pages::{self as page, Send, focus_name, text};
use crate::parts::{card, row, size, space, words};
use crate::preview;

/// A movement shorter than this is a press.
const DRAG: f64 = 8.0;

fn say(send: &Send, event: DisplaysEvent) {
    send(Event::Displays(event));
}

fn radio(tokens: &Tokens, on: bool) -> gtk::CenterBox {
    let radio = gtk::CenterBox::new();
    radio.add_css_class("radio");
    radio.set_valign(gtk::Align::Center);
    if on {
        radio.add_css_class("on");
        radio.set_center_widget(Some(&page::check(tokens)));
    }
    radio
}

fn desk_card(tokens: &Tokens, desk: &Desk, picture: (i32, i32), send: &Send) -> gtk::Button {
    let button = gtk::Button::builder()
        .accessible_role(gtk::AccessibleRole::Radio)
        .build();
    button.add_css_class("pick");
    button.add_css_class("desk");
    if desk.selected {
        button.add_css_class("on");
    }
    button.set_widget_name(&focus_name(&format!("desk-{}", desk.connector.0)));
    button.update_property(&[gtk::accessible::Property::Label(&desk.label)]);
    button.update_state(&[gtk::accessible::State::Checked(if desk.selected {
        gtk::AccessibleTristate::True
    } else {
        gtk::AccessibleTristate::False
    })]);
    let inside = gtk::Box::new(gtk::Orientation::Vertical, 0);
    // The picture is laid over a box of the wanted size, so that its own size does not count.
    let room = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    room.set_size_request(picture.0, picture.1);
    let frame = gtk::Overlay::new();
    frame.set_child(Some(&room));
    let dark = gtk::Settings::default().is_some_and(|s| s.is_gtk_application_prefer_dark_theme());
    let style = if dark { Preview::Dark } else { Preview::Light };
    let drawing = preview::picture(tokens, style, "");
    drawing.set_size_request(-1, -1);
    frame.add_overlay(&drawing);
    inside.append(&frame);
    let caption = gtk::Box::new(gtk::Orientation::Horizontal, space(tokens, "2"));
    caption.add_css_class("caption");
    caption.append(&radio(tokens, desk.selected));
    let label = gtk::Label::new(Some(&desk.label));
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    caption.append(&label);
    if desk.main {
        let note = text("Main", "note");
        note.set_hexpand(true);
        note.set_xalign(1.0);
        caption.append(&note);
    }
    inside.append(&caption);
    button.set_child(Some(&inside));
    let (send, connector) = (Rc::clone(send), desk.connector.clone());
    button.connect_clicked(move |_| say(&send, DisplaysEvent::Select(connector.clone())));
    button
}

/// Whole logical pixels for a distance on the page.
fn logical(distance: f64, scale: f64) -> i32 {
    (distance / scale).round() as i32
}

/// The desks in proportion, where they sit.
fn desks(tokens: &Tokens, desks: &[Desk], send: &Send) -> gtk::Widget {
    let widest = desks.iter().map(|d| d.width).max().unwrap_or(1).max(1);
    let scale = f64::from(size(tokens, "settings-display-width")) / f64::from(widest);
    let drawn = |logical: i32| (f64::from(logical) * scale).round() as i32;
    let pad = space(tokens, "2");
    let gap = space(tokens, "3");
    let fixed = gtk::Fixed::new();
    fixed.set_halign(gtk::Align::Center);
    // Padded, for the chosen card's ring.
    fixed.add_css_class("desks");
    let mut order: Vec<&Desk> = desks.iter().collect();
    order.sort_by_key(|d| (d.x, d.y));
    let mut columns: Vec<i32> = order.iter().map(|d| d.x).collect();
    columns.dedup();
    let mut rows: Vec<i32> = order.iter().map(|d| d.y).collect();
    rows.sort_unstable();
    rows.dedup();
    // Cards are larger than their pictures: each step across or down keeps them apart.
    let caption = size(tokens, "settings-row-tight");
    for desk in order {
        let column = columns.iter().position(|&x| x == desk.x).unwrap_or(0);
        let below = rows.iter().position(|&y| y == desk.y).unwrap_or(0);
        let extra =
            |steps: usize, each: i32| i32::try_from(steps).unwrap_or(0).saturating_mul(each);
        let stacked = desks
            .iter()
            .any(|d| d.y >= desk.y + desk.height || desk.y >= d.y + d.height);
        let x = drawn(desk.x) + extra(column, gap + 2 * pad);
        let y = drawn(desk.y)
            + if stacked {
                extra(below, caption + 2 * pad)
            } else {
                0
            };
        let button = desk_card(tokens, desk, (drawn(desk.width), drawn(desk.height)), send);
        fixed.put(&button, f64::from(x), f64::from(y));

        let drag = gtk::GestureDrag::new();
        drag.set_propagation_phase(gtk::PropagationPhase::Capture);
        let (moving, card) = (fixed.clone(), button.clone());
        drag.connect_drag_update(move |gesture, dx, dy| {
            if dx.hypot(dy) >= DRAG {
                gesture.set_state(gtk::EventSequenceState::Claimed);
                // The gesture reads from the card it moves, so the offset adds up.
                let (at_x, at_y) = moving.child_position(&card);
                moving.move_(&card, at_x + dx, at_y + dy);
            }
        });
        let (moving, card) = (fixed.clone(), button.clone());
        let (moved, connector) = (Rc::clone(send), desk.connector.clone());
        drag.connect_drag_end(move |_, _, _| {
            let (at_x, at_y) = moving.child_position(&card);
            let (dx, dy) = (at_x - f64::from(x), at_y - f64::from(y));
            moving.move_(&card, f64::from(x), f64::from(y));
            if dx.hypot(dy) >= DRAG {
                say(
                    &moved,
                    DisplaysEvent::Place(connector.clone(), logical(dx, scale), logical(dy, scale)),
                );
            }
        });
        button.add_controller(drag);
        arrows(&button, desks, desk, send);
    }
    fixed.upcast()
}

/// The arrow keys move a focused desk to that side of the others.
fn arrows(button: &gtk::Button, desks: &[Desk], desk: &Desk, send: &Send) {
    let span: i32 = desks
        .iter()
        .map(|d| d.width.max(d.height))
        .sum::<i32>()
        .saturating_mul(2);
    let keys = gtk::EventControllerKey::new();
    let (send, connector): (Send, Connector) = (Rc::clone(send), desk.connector.clone());
    keys.connect_key_pressed(move |_, key, _, state| {
        if !state.contains(gdk::ModifierType::ALT_MASK) {
            return glib::Propagation::Proceed;
        }
        let (dx, dy) = match key {
            gdk::Key::Left => (-span, 0),
            gdk::Key::Right => (span, 0),
            gdk::Key::Up => (0, -span),
            gdk::Key::Down => (0, span),
            _ => return glib::Propagation::Proceed,
        };
        say(&send, DisplaysEvent::Place(connector.clone(), dx, dy));
        glib::Propagation::Stop
    });
    button.add_controller(keys);
    button.set_tooltip_text(Some("Drag, or press Alt and an arrow key, to move it"));
}

/// A title, an optional line and a control at the end.
fn line(tokens: &Tokens, title: &str, detail: &str, end: &impl IsA<gtk::Widget>) -> gtk::Box {
    let line = row(tokens, detail.is_empty().then_some("tight"));
    line.append(&words(title, detail));
    end.set_valign(gtk::Align::Center);
    line.append(end);
    line
}

/// One choice of a few, side by side.
fn segmented<T: Clone + 'static>(
    tokens: &Tokens,
    name: &str,
    choices: &[Choice<T>],
    send: &Send,
    event: impl Fn(T) -> DisplaysEvent + Clone + 'static,
) -> gtk::Box {
    let group = gtk::Box::new(gtk::Orientation::Horizontal, space(tokens, "1") / 2);
    group.add_css_class("segmented");
    for (index, choice) in choices.iter().enumerate() {
        let button = gtk::Button::with_label(&choice.label);
        button.set_widget_name(&focus_name(&format!("{name}-{index}")));
        if choice.chosen {
            button.add_css_class("on");
        }
        button.update_state(&[gtk::accessible::State::Pressed(if choice.chosen {
            gtk::AccessibleTristate::True
        } else {
            gtk::AccessibleTristate::False
        })]);
        let (send, value, event) = (Rc::clone(send), choice.value.clone(), event.clone());
        button.connect_clicked(move |_| say(&send, event(value.clone())));
        group.append(&button);
    }
    group
}

fn resolutions(detail: &Detail, send: &Send) -> gtk::DropDown {
    let names: Vec<&str> = detail
        .resolutions
        .iter()
        .map(|c| c.label.as_str())
        .collect();
    let list = gtk::DropDown::from_strings(&names);
    list.add_css_class("choice");
    list.set_widget_name(&focus_name("resolution"));
    list.update_property(&[gtk::accessible::Property::Label("Resolution")]);
    let chosen = detail
        .resolutions
        .iter()
        .position(|c| c.chosen)
        .unwrap_or(0);
    list.set_selected(u32::try_from(chosen).unwrap_or(0));
    let sizes: Vec<(u32, u32)> = detail.resolutions.iter().map(|c| c.value).collect();
    let send = Rc::clone(send);
    list.connect_selected_notify(move |list| {
        let chosen = usize::try_from(list.selected()).ok();
        if let Some(&(width, height)) = chosen.and_then(|i| sizes.get(i)) {
            say(&send, DisplaysEvent::SetResolution(width, height));
        }
    });
    list
}

fn settings(tokens: &Tokens, detail: &Detail, send: &Send) -> gtk::Box {
    let list = card();
    if let Some((connector, main)) = &detail.main {
        let switch = gtk::Switch::new();
        switch.set_active(*main);
        // There is always one: it is moved by choosing another.
        switch.set_sensitive(!main);
        switch.set_widget_name(&focus_name("main"));
        switch.update_property(&[gtk::accessible::Property::Label("Use as the main display")]);
        let (send, connector) = (Rc::clone(send), connector.clone());
        switch.connect_state_set(move |_, _| {
            say(&send, DisplaysEvent::SetMain(connector.clone()));
            glib::Propagation::Stop
        });
        list.append(&line(
            tokens,
            "Use as the main display",
            "New windows and notifications appear here.",
            &switch,
        ));
    }
    if let Some(percent) = detail.brightness {
        let slider = gtk::Scale::with_range(gtk::Orientation::Horizontal, 1.0, 100.0, 1.0);
        slider.set_draw_value(false);
        slider.set_value(f64::from(percent));
        slider.set_size_request(size(tokens, "settings-slider"), -1);
        slider.set_widget_name(&focus_name("brightness"));
        slider.update_property(&[gtk::accessible::Property::Label("Brightness")]);
        let send = Rc::clone(send);
        slider.connect_value_changed(move |slider| {
            say(
                &send,
                DisplaysEvent::SetBrightness(slider.value().round() as u8),
            );
        });
        list.append(&line(tokens, "Brightness", "", &slider));
    }
    list.append(&line(tokens, "Resolution", "", &resolutions(detail, send)));
    list.append(&line(
        tokens,
        "Scale",
        "Makes text and everything else larger.",
        &segmented(
            tokens,
            "scale",
            &detail.scales,
            send,
            DisplaysEvent::SetScale,
        ),
    ));
    if detail.rates.len() > 1 {
        list.append(&line(
            tokens,
            "Refresh rate",
            "",
            &segmented(tokens, "rate", &detail.rates, send, DisplaysEvent::SetRate),
        ));
    }
    list
}

/// The page under its header.
pub fn build(view: &Displays, tokens: &Tokens, send: &Send) -> gtk::Widget {
    let column = page::column(tokens);
    column.append(&desks(tokens, &view.desks, send));
    if let Some(hint) = view.hint {
        let hint = text(hint, "note");
        hint.add_css_class("desks-hint");
        hint.set_xalign(0.5);
        column.append(&hint);
    }
    if let Some(mirrored) = view.mirrored {
        let choices = [(false, "Join"), (true, "Mirror")].map(|(value, label)| Choice {
            value,
            label: label.to_owned(),
            chosen: value == mirrored,
        });
        let list = card();
        list.add_css_class("apart");
        list.append(&line(
            tokens,
            "With two displays",
            "Join them into one desk, or show the same picture on both.",
            &segmented(tokens, "mirror", &choices, send, DisplaysEvent::SetMirror),
        ));
        column.append(&list);
    }
    if let Some(detail) = &view.detail {
        let list = settings(tokens, detail, send);
        if detail.title.is_empty() {
            list.add_css_class("apart");
        } else {
            page::group(&column, &detail.title, false);
        }
        column.append(&list);
    }
    for words in [view.alone.map(str::to_owned), view.refused.clone()]
        .into_iter()
        .flatten()
    {
        let hint = text(&words, "hint");
        hint.set_wrap(true);
        hint.set_margin_top(space(tokens, "3"));
        column.append(&hint);
    }
    page::scrolled(&column, tokens)
}

/// The open question: its words and bar move each second, the dialog stays.
pub struct Question {
    dialog: adw::Dialog,
    lead: gtk::Label,
    bar: gtk::ProgressBar,
    /// Set while the app closes the dialog, so that closing says nothing.
    closing: Rc<std::cell::Cell<bool>>,
}

impl Question {
    pub fn show(&self, ask: &Ask) {
        self.lead.set_label(&ask.lead);
        self.bar.set_fraction(f64::from(ask.left) / 100.0);
    }

    pub fn close(self) {
        self.closing.set(true);
        self.dialog.force_close();
    }
}

/// Puts the question over `parent`.
pub fn ask(tokens: &Tokens, ask: &Ask, parent: &adw::ApplicationWindow, send: &Send) -> Question {
    let dialog = adw::Dialog::new();
    dialog.set_title(ask.title);
    dialog.set_content_width(size(tokens, "settings-sheet-width"));
    let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
    column.add_css_class("settings");
    column.add_css_class("question");

    let head = gtk::CenterBox::new();
    head.add_css_class("question-head");
    head.set_center_widget(Some(&text(ask.title, "row-title")));
    let close = gtk::Button::new();
    close.set_child(Some(&page::icon("x")));
    close.add_css_class("close");
    close.update_property(&[gtk::accessible::Property::Label("Revert and close")]);
    let closer = dialog.clone();
    close.connect_clicked(move |_| {
        closer.close();
    });
    head.set_end_widget(Some(&close));
    column.append(&head);

    let body = gtk::Box::new(gtk::Orientation::Vertical, space(tokens, "3"));
    body.add_css_class("question-body");
    let lead = text(&ask.lead, "question-lead");
    lead.set_xalign(0.5);
    lead.set_accessible_role(gtk::AccessibleRole::Status);
    body.append(&lead);
    let bar = gtk::ProgressBar::new();
    bar.add_css_class("level");
    bar.update_property(&[gtk::accessible::Property::Label("Time left")]);
    body.append(&bar);
    let note = text(ask.note, "hint");
    note.set_xalign(0.5);
    note.set_wrap(true);
    note.set_justify(gtk::Justification::Center);
    body.append(&note);
    let foot = gtk::Box::new(gtk::Orientation::Horizontal, space(tokens, "2"));
    foot.add_css_class("question-foot");
    let words = text(ask.foot, "note");
    words.set_hexpand(true);
    foot.append(&words);
    let revert = gtk::Button::with_label("Revert");
    revert.add_css_class("soft");
    let asked = Rc::clone(send);
    revert.connect_clicked(move |_| say(&asked, DisplaysEvent::Revert));
    foot.append(&revert);
    let keep = gtk::Button::with_label("Keep");
    keep.add_css_class("primary");
    let asked = Rc::clone(send);
    keep.connect_clicked(move |_| say(&asked, DisplaysEvent::Keep));
    foot.append(&keep);
    body.append(&foot);
    column.append(&body);
    dialog.set_child(Some(&column));

    // Escape, the close button and anything else that closes it puts the old settings back.
    let closing = Rc::new(std::cell::Cell::new(false));
    let (asked, silent) = (Rc::clone(send), Rc::clone(&closing));
    dialog.connect_closed(move |_| {
        if !silent.get() {
            say(&asked, DisplaysEvent::Dismiss);
        }
    });
    let question = Question {
        dialog: dialog.clone(),
        lead,
        bar,
        closing,
    };
    question.show(ask);
    // Keep must be chosen: Enter pressed by habit on an unreadable screen reverts.
    dialog.present(Some(parent));
    revert.grab_focus();
    question
}
