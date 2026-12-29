//! The tray chevron and its popover: status-notifier items behind one button (design v3, "Tray
//! chevron"). What is shown is `alder_tray::Host` (the model's rules: passive items hidden, no
//! chevron without items); a left click activates the item (or opens its menu when it has no
//! action of its own), a right click opens its dbusmenu, a middle click is the secondary action.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::sni::item::argb32_to_rgba8888;
use crate::sni::{Host, Icon, Item};
use alder_shell_model::tray::{MenuKind, MenuNode, Toggle, clean_menu};
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use gtk4 as gtk;

/// The size of an item's picture in the popover, in logical pixels.
const SIZE: i32 = 20;

/// Make `chevron` the tray's button: hidden until an item is visible, then a popover of icons.
pub fn wire(chevron: &gtk::Button) {
    let popover = gtk::Popover::new();
    popover.add_css_class("tray-pop");
    popover.set_position(gtk::PositionType::Top);
    popover.set_has_arrow(false);
    popover.set_offset(0, -8);
    popover.set_parent(chevron);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    row.add_css_class("tray-row");
    popover.set_child(Some(&row));
    chevron.set_visible(false);

    let slot: Rc<RefCell<Option<Host>>> = Rc::default();
    let redraw = {
        let (slot, chevron, popover, row) =
            (slot.clone(), chevron.clone(), popover.clone(), row.clone());
        move || {
            let Some(host) = slot.borrow().clone() else {
                return;
            };
            let items = host.items();
            chevron.set_visible(!items.is_empty());
            if host.needs_attention() {
                chevron.add_css_class("attn");
            } else {
                chevron.remove_css_class("attn");
            }
            while let Some(c) = row.first_child() {
                row.remove(&c);
            }
            for item in items {
                row.append(&item_button(&item, &popover));
            }
            if row.first_child().is_none() {
                popover.popdown();
            }
        }
    };
    let r = redraw.clone();
    // The host calls back from the main loop, never from inside `start`, so the slot is set.
    *slot.borrow_mut() = Host::start(r);
    let p = popover.clone();
    chevron.connect_clicked(move |_| {
        if p.is_visible() {
            p.popdown();
        } else {
            p.popup();
        }
    });
    // The popover and the slot live as long as the bar: the closures above own them.
    std::mem::forget(popover);
    std::mem::forget(slot);
}

fn item_button(item: &Rc<Item>, popover: &gtk::Popover) -> gtk::Button {
    let data = item.data();
    let b = gtk::Button::new();
    b.add_css_class("tray-item");
    b.set_child(Some(&icon(&data.icon, SIZE)));
    let tip = if data.title.is_empty() {
        &data.id
    } else {
        &data.title
    };
    b.set_tooltip_text(Some(tip));

    let (it, pop) = (item.clone(), popover.clone());
    b.connect_clicked(move |btn| {
        if it.data().item_is_menu {
            show_menu(&it, btn);
        } else {
            it.activate(0, 0);
            pop.popdown();
        }
    });
    for (button, secondary) in [(gdk::BUTTON_SECONDARY, false), (gdk::BUTTON_MIDDLE, true)] {
        let g = gtk::GestureClick::new();
        g.set_button(button);
        let (it, btn) = (item.clone(), b.clone());
        g.connect_released(move |_, _, _, _| {
            if secondary {
                it.secondary_activate(0, 0);
            } else {
                show_menu(&it, &btn);
            }
        });
        b.add_controller(g);
    }
    b
}

/// Fetch the item's dbusmenu and pop it up over `anchor`; without a dbusmenu, ask the app to draw
/// its own context menu.
fn show_menu(item: &Rc<Item>, anchor: &gtk::Button) {
    let (item, anchor) = (item.clone(), anchor.clone());
    alder_ui::tasks::spawn_local(async move {
        let Some(fetched) = item.menu().await else {
            item.context_menu(0, 0);
            return;
        };
        let nodes = clean_menu(fetched.nodes);
        if nodes.is_empty() {
            item.context_menu(0, 0);
            return;
        }
        let group = gio::SimpleActionGroup::new();
        let menu = build(&nodes, &fetched.icons, &group, &item);
        let pop = gtk::PopoverMenu::from_model(Some(&menu));
        pop.add_css_class("qs-menu");
        pop.set_position(gtk::PositionType::Top);
        pop.set_has_arrow(false);
        pop.set_parent(&anchor);
        anchor.insert_action_group("tm", Some(&group));
        pop.connect_closed(|p| {
            let p = p.clone();
            glib::idle_add_local_once(move || p.unparent());
        });
        pop.popup();
    });
}

fn attach_menu_icon(mi: &gio::MenuItem, node: &MenuNode, icons: &HashMap<i32, Vec<u8>>) {
    if let Some(bytes) = icons.get(&node.id)
        && !bytes.is_empty()
    {
        mi.set_icon(&gio::BytesIcon::new(&glib::Bytes::from(bytes)));
    } else if !node.icon_name.is_empty() {
        mi.set_icon(&gio::ThemedIcon::new(&node.icon_name));
    }
}

fn build(
    nodes: &[MenuNode],
    icons: &HashMap<i32, Vec<u8>>,
    group: &gio::SimpleActionGroup,
    item: &Rc<Item>,
) -> gio::Menu {
    let root = gio::Menu::new();
    let mut section = gio::Menu::new();
    for n in nodes {
        if n.kind == MenuKind::Separator {
            root.append_section(None, &section);
            section = gio::Menu::new();
            continue;
        }
        if !n.children.is_empty() {
            let sub = build(&n.children, icons, group, item);
            let mi = gio::MenuItem::new_submenu(Some(&n.label), &sub);
            attach_menu_icon(&mi, n, icons);
            section.append_item(&mi);
            continue;
        }
        let name = format!("n{}", n.id);
        let action = match n.toggle {
            Toggle::None => gio::SimpleAction::new(&name, None),
            Toggle::Check(on) | Toggle::Radio(on) => {
                gio::SimpleAction::new_stateful(&name, None, &on.to_variant())
            }
        };
        action.set_enabled(n.enabled);
        let (it, id) = (item.clone(), n.id);
        action.connect_activate(move |_, _| it.menu_click(id));
        group.add_action(&action);
        let mi = gio::MenuItem::new(Some(&n.label), Some(&format!("tm.{name}")));
        attach_menu_icon(&mi, n, icons);
        section.append_item(&mi);
    }
    root.append_section(None, &section);
    root
}

/// The item's picture: its theme icon (the item may bring its own theme directory), else its
/// pixels, else a generic glyph.
fn icon(icon: &Icon, size: i32) -> gtk::Image {
    let img = make_icon(icon);
    img.set_pixel_size(size);
    img.add_css_class("tray-icon");
    img
}

fn make_icon(icon: &Icon) -> gtk::Image {
    let theme = gdk::Display::default().map(|d| gtk::IconTheme::for_display(&d));
    if let (Some(t), false) = (&theme, icon.theme_path.is_empty()) {
        t.add_search_path(&icon.theme_path);
    }
    if icon.name.starts_with('/') && std::path::Path::new(&icon.name).is_file() {
        return gtk::Image::from_file(&icon.name);
    }
    if !icon.name.is_empty() && theme.as_ref().is_some_and(|t| t.has_icon(&icon.name)) {
        return gtk::Image::from_icon_name(&icon.name);
    }
    if let Some(p) = &icon.pixmap
        && let Some(rgba) = argb32_to_rgba8888(p.width, p.height, &p.argb)
    {
        let bytes = glib::Bytes::from_owned(rgba);
        let stride = usize::try_from(p.width).unwrap_or(0).saturating_mul(4);
        let tex = gdk::MemoryTexture::new(
            p.width,
            p.height,
            gdk::MemoryFormat::R8g8b8a8,
            &bytes,
            stride,
        );
        return gtk::Image::from_paintable(Some(&tex));
    }
    crate::bar::glyph("app-window", SIZE)
}
