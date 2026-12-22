//! The Network page as widgets (`21`, `21c`): a function of the model's view. It keeps nothing.

use std::rc::Rc;

use alder_settings_model::Event;
use alder_settings_model::network::{
    Detail, ModemRow, NetworkEvent, NetworkRow, NetworkView, Overview, VpnRow, WifiPart, WiredRow,
};
use alder_tokens::Tokens;
use libadwaita::gtk;
use libadwaita::gtk::prelude::*;

use crate::pages::{self as page, Send, focus_name, icon, text};
use crate::parts::{card, row, space, tile, words};

fn say(send: &Send, event: NetworkEvent) -> impl Fn() + 'static {
    let send = Rc::clone(send);
    move || send(Event::Network(event.clone()))
}

fn on_click(button: &gtk::Button, send: &Send, event: NetworkEvent) {
    let say = say(send, event);
    button.connect_clicked(move |_| say());
}

/// A switch that shows what the service says and asks for the other state.
fn switch(
    name: &str,
    label: &str,
    on: bool,
    send: &Send,
    event: impl Fn(bool) -> NetworkEvent + 'static,
) -> gtk::Switch {
    let switch = gtk::Switch::new();
    switch.set_active(on);
    switch.set_valign(gtk::Align::Center);
    switch.set_widget_name(&focus_name(name));
    switch.update_property(&[gtk::accessible::Property::Label(label)]);
    let send = Rc::clone(send);
    switch.connect_state_set(move |_, on| {
        send(Event::Network(event(on)));
        gtk::glib::Propagation::Stop
    });
    switch
}

/// The part of a row that is itself the button: the glyph and the words.
fn main_part(
    tokens: &Tokens,
    name: &str,
    label: &str,
    glyph: gtk::CenterBox,
    words: gtk::Box,
) -> gtk::Button {
    let button = gtk::Button::new();
    button.add_css_class("plain");
    button.set_hexpand(true);
    button.set_widget_name(&focus_name(name));
    button.update_property(&[gtk::accessible::Property::Label(label)]);
    let inside = gtk::Box::new(gtk::Orientation::Horizontal, space(tokens, "3"));
    inside.append(&glyph);
    inside.append(&words);
    button.set_child(Some(&inside));
    button
}

/// The arrow to a profile's own page.
fn arrow(name: &str, label: &str) -> gtk::Button {
    let button = gtk::Button::new();
    button.add_css_class("arrow");
    button.set_valign(gtk::Align::Center);
    button.set_widget_name(&focus_name(name));
    button.update_property(&[gtk::accessible::Property::Label(label)]);
    button.set_child(Some(&icon("chevron-right")));
    button
}

/// "Join a hidden network…", "Import a VPN file…".
fn add_row(tokens: &Tokens, name: &str, words: &str) -> gtk::Box {
    let line = row(tokens, Some("tight"));
    let title = gtk::Box::new(gtk::Orientation::Vertical, 0);
    title.set_valign(gtk::Align::Center);
    title.set_hexpand(true);
    title.append(&text(words, "add-title"));
    line.append(&main_part(
        tokens,
        name,
        words,
        tile(tokens, "plus", None),
        title,
    ));
    line
}

fn add_button(line: &gtk::Box) -> Option<gtk::Button> {
    line.first_child()?.downcast::<gtk::Button>().ok()
}

fn wired(tokens: &Tokens, wired: &WiredRow) -> gtk::Box {
    let list = card();
    let line = row(tokens, Some("tall"));
    let class = wired.connected.then_some("ok");
    line.append(&tile(tokens, "ethernet-port", class));
    line.append(&words("Wired", wired.detail.as_str()));
    list.append(&line);
    list
}

fn network(tokens: &Tokens, index: usize, network: &NetworkRow, send: &Send) -> gtk::Box {
    let line = row(tokens, Some("tall"));
    let class = network.connected.then_some("ok");
    let main = main_part(
        tokens,
        &format!("network-{index}"),
        network.label.as_str(),
        tile(tokens, "wifi", class),
        words(network.title.as_str(), network.detail.as_str()),
    );
    on_click(&main, send, NetworkEvent::Choose(network.ssid.clone()));
    line.append(&main);
    if network.locked {
        let lock = icon("lock");
        lock.add_css_class("faint");
        line.append(&lock);
    }
    if let Some(id) = &network.open {
        let open = arrow(
            &format!("open-{index}"),
            &format!("Settings of {}", network.title.as_str()),
        );
        on_click(&open, send, NetworkEvent::Open(id.clone()));
        line.append(&open);
    }
    line
}

/// A group's heading with a control at its end.
fn heading(column: &gtk::Box, title: &str, end: &gtk::Switch) {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    line.add_css_class("group-title");
    let words = text(title, "heading-words");
    words.set_accessible_role(gtk::AccessibleRole::Heading);
    words.set_hexpand(true);
    line.append(&words);
    line.append(end);
    column.append(&line);
}

fn wifi(column: &gtk::Box, tokens: &Tokens, part: &WifiPart, send: &Send) {
    let radio = |on| switch("wifi", "Wi-Fi", on, send, NetworkEvent::SetWifi);
    match part {
        WifiPart::Absent(words) => {
            let line = gtk::Box::new(gtk::Orientation::Horizontal, space(tokens, "2"));
            line.add_css_class("quiet");
            line.append(&icon("info"));
            let words = text(words.as_str(), "note");
            words.set_wrap(true);
            line.append(&words);
            column.append(&line);
        }
        WifiPart::Off(detail) => {
            let list = card();
            list.add_css_class("apart");
            let line = row(tokens, Some("tall"));
            line.append(&tile(tokens, "wifi-off", None));
            line.append(&words("Wi-Fi", detail.as_str()));
            line.append(&radio(false));
            list.append(&line);
            column.append(&list);
        }
        WifiPart::On(networks) => {
            heading(column, "Wi-Fi", &radio(true));
            let list = card();
            for (index, row) in networks.iter().enumerate() {
                list.append(&network(tokens, index, row, send));
            }
            let hidden = add_row(tokens, "hidden", "Join a hidden network…");
            if let Some(button) = add_button(&hidden) {
                on_click(&button, send, NetworkEvent::Hidden);
            }
            list.append(&hidden);
            column.append(&list);
        }
    }
}

fn vpn(tokens: &Tokens, index: usize, vpn: &VpnRow, send: &Send) -> gtk::Box {
    let line = row(tokens, Some("tall"));
    let class = if vpn.failed {
        Some("error")
    } else {
        vpn.connected.then_some("ok")
    };
    line.append(&tile(tokens, vpn.icon.as_str(), class));
    line.append(&words(vpn.title.as_str(), vpn.detail.as_str()));
    let id = vpn.id.clone();
    line.append(&switch(
        &format!("vpn-{index}"),
        vpn.title.as_str(),
        vpn.on,
        send,
        move |on| NetworkEvent::SetVpn(id.clone(), on),
    ));
    if vpn.failed {
        let again = gtk::Button::with_label("Try again");
        again.add_css_class("soft");
        again.set_valign(gtk::Align::Center);
        again.set_widget_name(&focus_name(&format!("again-{index}")));
        on_click(&again, send, NetworkEvent::SetVpn(vpn.id.clone(), true));
        line.append(&again);
    } else {
        let open = arrow(
            &format!("vpn-open-{index}"),
            &format!("Settings of {}", vpn.title.as_str()),
        );
        on_click(&open, send, NetworkEvent::Open(vpn.id.clone()));
        line.append(&open);
    }
    line
}

fn modem(tokens: &Tokens, modem: &ModemRow, send: &Send) -> gtk::Box {
    let list = card();
    list.add_css_class("apart");
    let line = row(tokens, Some("tall"));
    let class = modem.connected.then_some("ok");
    line.append(&tile(tokens, "smartphone", class));
    line.append(&words("Mobile broadband", modem.detail.as_str()));
    line.append(&switch(
        "modem",
        "Mobile broadband",
        modem.on,
        send,
        NetworkEvent::SetModem,
    ));
    list.append(&line);
    list
}

fn overview(column: &gtk::Box, tokens: &Tokens, list: &Overview, send: &Send) {
    if let Some(notice) = &list.notice {
        let banner = text(notice.as_str(), "notice");
        banner.set_wrap(true);
        banner.set_accessible_role(gtk::AccessibleRole::Alert);
        column.append(&banner);
    }
    if let Some(row) = &list.wired {
        column.append(&wired(tokens, row));
    }
    wifi(column, tokens, &list.wifi, send);
    if let Some(row) = &list.modem {
        column.append(&modem(tokens, row, send));
    }
    page::group(column, "VPN", false);
    let vpns = card();
    for (index, row) in list.vpns.iter().enumerate() {
        vpns.append(&vpn(tokens, index, row, send));
    }
    let import = add_row(tokens, "import", "Import a VPN file…");
    if let Some(button) = add_button(&import) {
        on_click(&button, send, NetworkEvent::Import);
    }
    vpns.append(&import);
    column.append(&vpns);
}

fn detail(column: &gtk::Box, tokens: &Tokens, detail: &Detail, send: &Send) {
    let list = card();
    list.add_css_class("apart");
    if let Some(on) = detail.autoconnect {
        let line = row(tokens, None);
        line.append(&words(
            "Connect automatically",
            "Join this network when it is in range.",
        ));
        let id = detail.id.clone();
        line.append(&switch(
            "autoconnect",
            "Connect automatically",
            on,
            send,
            move |on| NetworkEvent::SetAutoconnect(id.clone(), on),
        ));
        list.append(&line);
    }
    if let Some(address) = &detail.address {
        let line = row(tokens, Some("tight"));
        line.append(&words("Address", ""));
        let value = text(address.as_str(), "address");
        value.set_selectable(true);
        line.append(&value);
        list.append(&line);
    }
    let line = row(tokens, None);
    line.append(&words(
        detail.forget.as_str(),
        detail.forget_detail.as_str(),
    ));
    let forget = gtk::Button::with_label("Forget");
    forget.add_css_class("soft");
    forget.add_css_class("danger");
    forget.set_valign(gtk::Align::Center);
    forget.set_widget_name(&focus_name("forget"));
    on_click(&forget, send, NetworkEvent::Forget(detail.id.clone()));
    line.append(&forget);
    list.append(&line);
    column.append(&list);
}

pub fn build(view: &NetworkView, tokens: &Tokens, send: &Send) -> gtk::Widget {
    let column = page::column(tokens);
    match &view.detail {
        Some(open) => detail(&column, tokens, open, send),
        None => overview(&column, tokens, &view.list, send),
    }
    page::scrolled(&column, tokens)
}
