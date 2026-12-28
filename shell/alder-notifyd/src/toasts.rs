//! The presenter: toasts as one layer-shell surface at the bottom right, 8 px above the taskbar.
//! It maps the model's visible list to widgets and clicks to messages. It keeps nothing it cannot
//! rebuild from the model.

use alder_shell_model::notify::{Notification, Notifications, Urgency, body_markup};
use gtk::prelude::*;
use gtk4 as gtk;
use gtk4_layer_shell::{Edge, Layer};

use crate::{Answer, Shared, answer, now, rearm};

#[derive(Clone)]
pub struct Toasts {
    window: gtk::Window,
    column: gtk::Box,
}

impl Toasts {
    pub fn new(app: &gtk::Application) -> Self {
        let tokens = alder_tokens::Tokens::load().ok();
        let gap = tokens.as_ref().map(|t| t.shell("panel-gap")).unwrap_or(8.0) as i32;
        let window = gtk::Window::new();
        window.set_application(Some(app));
        window.add_css_class("alder-surface");
        // Above windows, below nothing; no exclusive zone, so the bar's zone puts it above the bar.
        alder_ui::layer_surface(
            &window,
            "alder-toasts",
            Layer::Overlay,
            &[Edge::Bottom, Edge::Right],
        );
        // The surface hugs the screen edge and the bar; the gap (token panel-gap) is inside it,
        // together with room for the shadow, which a layer surface would otherwise clip.
        let room = 32;
        let column = gtk::Box::new(gtk::Orientation::Vertical, gap);
        column.set_margin_top(room);
        column.set_margin_start(room);
        column.set_margin_end(gap);
        column.set_margin_bottom(gap);
        window.set_child(Some(&column));
        Self { window, column }
    }

    pub fn render(&self, model: &Notifications, shared: &Shared) {
        while let Some(c) = self.column.first_child() {
            self.column.remove(&c);
        }
        let visible = model.visible();
        // Newest on top, so the newest is nearest the top of the stack and the oldest nearest the bar.
        for n in &visible {
            self.column.append(&toast(n, shared));
        }
        self.window.set_visible(!visible.is_empty());
    }
}

/// The sending app's icon: the `app_icon` argument (a name or a path), else the icon of the
/// `desktop-entry` hint's .desktop file, else of the one named like `app_name`, else a theme icon
/// named like the app, else the generic one.
pub(crate) fn icon(n: &Notification, size: i32) -> gtk::Image {
    let theme = gtk::gdk::Display::default().map(|d| gtk::IconTheme::for_display(&d));
    let has = |name: &str| theme.as_ref().is_some_and(|t| t.has_icon(name));
    let from_entry = |id: &str| {
        let info = gio_unix::DesktopAppInfo::new(&format!("{id}.desktop"))?;
        gtk::gio::prelude::AppInfoExt::icon(&info)
    };
    let img = if n.icon.starts_with('/') {
        gtk::Image::from_file(&n.icon)
    } else if !n.icon.is_empty() && has(&n.icon) {
        gtk::Image::from_icon_name(&n.icon)
    } else if let Some(ic) = n
        .desktop_entry
        .as_ref()
        .map(|a| a.as_str())
        .and_then(from_entry)
    {
        gtk::Image::from_gicon(&ic)
    } else if let Some(ic) =
        from_entry(&n.app_name).or_else(|| from_entry(&n.app_name.to_lowercase()))
    {
        gtk::Image::from_gicon(&ic)
    } else if has(&n.app_name.to_lowercase()) {
        gtk::Image::from_icon_name(&n.app_name.to_lowercase())
    } else {
        gtk::Image::from_icon_name("info-symbolic")
    };
    img.set_pixel_size(size);
    img.add_css_class("app-icon");
    img.set_valign(gtk::Align::Start);
    img
}

/// An icon button drawn at the mockup's size (`06-notifications.png`), not GTK's 16 px.
pub(crate) fn icon_button(name: &str, size: i32) -> gtk::Button {
    let button = gtk::Button::from_icon_name(name);
    if let Some(image) = button.child().and_downcast::<gtk::Image>() {
        image.set_pixel_size(size);
    }
    button
}

/// An icon beside a label, at the mockup's size.
pub(crate) fn glyph(name: &str) -> gtk::Image {
    let image = gtk::Image::from_icon_name(name);
    image.set_pixel_size(14);
    image
}

fn toast(n: &Notification, shared: &Shared) -> gtk::Widget {
    let card = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    card.add_css_class("toast");
    if n.urgency == Urgency::Critical {
        card.add_css_class("critical");
    }
    card.append(&icon(n, 40));

    let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
    text.set_hexpand(true);
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let title = gtk::Label::new(Some(&n.summary));
    title.add_css_class("title");
    title.set_xalign(0.0);
    title.set_hexpand(true);
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let age = gtk::Label::new(Some("now"));
    age.add_css_class("age");
    let close = icon_button("x-symbolic", 13);
    close.add_css_class("close");
    close.set_valign(gtk::Align::Start);
    head.append(&title);
    head.append(&age);
    head.append(&close);
    text.append(&head);

    if !n.body.is_empty() {
        let body = gtk::Label::new(None);
        body.set_markup(&body_markup(&n.body));
        body.add_css_class("body");
        body.set_xalign(0.0);
        body.set_wrap(true);
        body.set_lines(2);
        body.set_ellipsize(gtk::pango::EllipsizeMode::End);
        text.append(&body);
    }

    // Up to two actions; the `default` action is the card itself.
    let buttons: Vec<_> = n
        .actions
        .iter()
        .filter(|(k, _)| k != "default" && k != "inline-reply")
        .take(2)
        .collect();
    if !buttons.is_empty() {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        row.set_margin_top(6);
        for (i, (key, label)) in buttons.iter().enumerate() {
            let b = gtk::Button::with_label(label);
            b.add_css_class("action");
            if i == 0 {
                b.add_css_class("primary");
            }
            let (id, key, shared) = (n.id, key.clone(), shared.clone());
            b.connect_clicked(move |_| answer(&shared, id, Answer::Invoke(&key)));
            row.append(&b);
        }
        text.append(&row);
    }
    card.append(&text);

    let id = n.id;
    let has_default = n.actions.iter().any(|(k, _)| k == "default");
    // Click on the card: its default action if it has one, then dismiss.
    let click = gtk::GestureClick::new();
    let s = shared.clone();
    click.connect_released(move |_, _, _, _| {
        let what = if has_default {
            Answer::Invoke("default")
        } else {
            Answer::Dismiss
        };
        answer(&s, id, what);
    });
    card.add_controller(click);
    let s = shared.clone();
    close.connect_clicked(move |_| answer(&s, id, Answer::Dismiss));

    // Hover pauses the timeout. Neither handler redraws: a redraw from `leave` would remove the
    // card now under the pointer, which leaves again, without end.
    let motion = gtk::EventControllerMotion::new();
    let s = shared.clone();
    motion.connect_enter(move |_, _, _| {
        s.borrow_mut().model.pause(id, now());
        rearm(&s);
    });
    let s = shared.clone();
    motion.connect_leave(move |_| {
        s.borrow_mut().model.resume(id, now());
        rearm(&s);
    });
    card.add_controller(motion);
    card.upcast()
}
