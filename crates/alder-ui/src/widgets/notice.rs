use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use alder_tokens::Tokens;
use alder_view::{ActionId, Banner, EmptyState, Toast, Tone};
use gtk4 as gtk;
use gtk4::prelude::*;

use super::button::button;
use super::{icon, metric};

fn tone_class(tone: Tone) -> &'static str {
    match tone {
        Tone::Neutral => "neutral",
        Tone::Ok => "ok",
        Tone::Warn => "warn",
        Tone::Danger => "danger",
        Tone::Info => "info",
        Tone::Accent => "accent",
    }
}

/// What a surface says when it has nothing to show: a ring with an icon, a headline, an
/// explanation and the next actions.
pub fn empty_state(view: &EmptyState, on_action: impl Fn(&ActionId) + 'static) -> gtk::Widget {
    let on_action: Rc<dyn Fn(&ActionId)> = Rc::new(on_action);
    let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
    column.add_css_class("alder-empty");
    column.set_halign(gtk::Align::Center);
    column.set_valign(gtk::Align::Center);
    let ring = gtk::Box::new(gtk::Orientation::Vertical, 0);
    ring.add_css_class("alder-ring");
    ring.set_halign(gtk::Align::Center);
    let glyph = icon(&view.icon);
    glyph.set_pixel_size(metric("empty-icon"));
    glyph.set_vexpand(true);
    ring.append(&glyph);
    column.append(&ring);
    let headline = gtk::Label::new(Some(view.title.as_str()));
    headline.add_css_class("alder-headline");
    column.append(&headline);
    if let Some(body) = &view.body {
        let text = gtk::Label::new(Some(body.as_str()));
        text.add_css_class("alder-body");
        text.set_wrap(true);
        text.set_justify(gtk::Justification::Center);
        text.set_max_width_chars(48);
        column.append(&text);
    }
    if !view.actions.is_empty() {
        let acts = gtk::Box::new(gtk::Orientation::Horizontal, metric("row-pad"));
        acts.add_css_class("alder-acts");
        acts.set_halign(gtk::Align::Center);
        for a in &view.actions {
            acts.append(&button(a, false, &on_action));
        }
        column.append(&acts);
    }
    column.upcast()
}

/// A strip across the top of a surface: an icon in the role's colour, a title and detail, and
/// the actions.
pub fn banner(view: &Banner, on_action: impl Fn(&ActionId) + 'static) -> gtk::Widget {
    let on_action: Rc<dyn Fn(&ActionId)> = Rc::new(on_action);
    let strip = gtk::Box::new(gtk::Orientation::Horizontal, metric("banner-gap"));
    strip.add_css_class("alder-banner");
    strip.set_valign(gtk::Align::Start);
    strip.add_css_class(tone_class(view.tone));
    if let Some(i) = &view.icon {
        let badge = gtk::Box::new(gtk::Orientation::Vertical, 0);
        badge.add_css_class("alder-bicon");
        badge.set_valign(gtk::Align::Center);
        let glyph = icon(i);
        glyph.set_vexpand(true);
        badge.append(&glyph);
        strip.append(&badge);
    }
    let text = gtk::Box::new(gtk::Orientation::Vertical, 0);
    text.set_hexpand(true);
    text.set_valign(gtk::Align::Center);
    let title = gtk::Label::new(Some(view.title.as_str()));
    title.add_css_class("alder-btitle");
    title.set_xalign(0.0);
    text.append(&title);
    if let Some(detail) = &view.detail {
        let d = gtk::Label::new(Some(detail.as_str()));
        d.add_css_class("alder-bdetail");
        d.set_xalign(0.0);
        d.set_wrap(true);
        text.append(&d);
    }
    strip.append(&text);
    for a in &view.actions {
        strip.append(&button(a, true, &on_action));
    }
    strip.upcast()
}

/// A brief in-window message that leaves by itself after `motion.toast-life` (`on_dismiss` hears
/// it) and with its optional undo. The reveal and exit fade take `motion.base` and are skipped
/// when the user has asked for reduced motion (GTK's `gtk-enable-animations`).
pub fn toast(
    view: &Toast,
    on_action: impl Fn(&ActionId) + 'static,
    on_dismiss: impl Fn() + 'static,
) -> gtk::Widget {
    let life = Tokens::load().ok().and_then(|t| t.duration("toast-life"));
    toast_for(view, life, on_action, on_dismiss)
}

/// [`toast`] with the lifetime chosen by the caller; `None` keeps it until something else removes
/// it (the gallery, so a screenshot can settle).
pub fn toast_for(
    view: &Toast,
    life: Option<Duration>,
    on_action: impl Fn(&ActionId) + 'static,
    on_dismiss: impl Fn() + 'static,
) -> gtk::Widget {
    let on_action: Rc<dyn Fn(&ActionId)> = Rc::new(on_action);
    let line = gtk::Box::new(gtk::Orientation::Horizontal, metric("toast-gap"));
    line.add_css_class("alder-toast");
    line.add_css_class(tone_class(view.tone));
    line.append(&gtk::Label::new(Some(view.text.as_str())));
    if let Some(undo) = &view.undo {
        line.append(&button(undo, true, &on_action));
    }
    let reveal = gtk::Revealer::new();
    reveal.set_transition_type(gtk::RevealerTransitionType::Crossfade);
    if let Some(d) = Tokens::load().ok().and_then(|t| t.duration("base")) {
        reveal.set_transition_duration(u32::try_from(d.as_millis()).unwrap_or(0));
    }
    reveal.set_child(Some(&line));
    reveal.set_reveal_child(true);
    if let Some(life) = life {
        let done = Rc::new(Cell::new(false));
        let weak = reveal.downgrade();
        gtk::glib::timeout_add_local_once(life, move || {
            if done.replace(true) {
                return;
            }
            if let Some(r) = weak.upgrade() {
                r.set_reveal_child(false);
            }
            on_dismiss();
        });
    }
    reveal.upcast()
}
