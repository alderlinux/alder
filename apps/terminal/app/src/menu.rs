//! The arrow owns a native popover, rebuilt from an unfiltered snapshot on each open.
use crate::{commands::Commands, header::SendEvent};
use alder_terminal_model::{Axis, Event, MenuGrove, MenuKey, Target};
use alder_tokens::Tokens;
use alder_ui::widgets;
use libadwaita::gtk::{
    self, Align,
    Orientation::{Horizontal, Vertical},
    gdk, gio, glib,
    prelude::*,
};
use std::rc::Rc;

pub type Fill = Box<dyn FnOnce(Vec<MenuGrove>)>;

pub struct Menu {
    pub button: gtk::MenuButton,
    pub popover: gtk::Popover,
}

pub(super) fn image(icon: &str, fallback: &str) -> gtk::Image {
    gtk::Image::from_gicon(&gio::ThemedIcon::from_names(&[
        &format!("{icon}-symbolic"),
        &format!("{fallback}-symbolic"),
    ]))
}

impl Menu {
    pub fn new(
        commands: Commands,
        send: SendEvent,
        load: impl Fn(Fill) + 'static,
        limit: i32,
        offset: i32,
    ) -> Self {
        let popover = gtk::Popover::builder()
            .has_arrow(false)
            .halign(Align::Start)
            .build();
        popover.add_css_class("terminal-menu");
        popover.set_offset(-offset, 0);
        let button = gtk::MenuButton::builder()
            .has_frame(false)
            .valign(Align::Center)
            .tooltip_text(commands.menu_label())
            .popover(&popover)
            .build();
        button.set_child(Some(&image("chevron-down", "pan-down")));
        button.add_css_class("arrow");
        button.update_property(&[gtk::accessible::Property::Label("New tab options")]);
        let escape = gtk::EventControllerKey::new();
        escape.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = popover.downgrade();
        escape.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape
                && let Some(popup) = weak.upgrade()
            {
                popup.popdown();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        popover.add_controller(escape);
        popover.connect_show(move |popup| {
            let weak = popup.downgrade();
            let send = send.clone();
            let choose: SendEvent = Rc::new(move |event| {
                if let Some(popup) = weak.upgrade()
                    && popup.is_visible()
                {
                    send(event);
                    popup.popdown();
                }
            });
            let (page, fill) = content(commands.clone(), choose, limit);
            popup.set_child(Some(&page));
            load(fill);
        });
        Self { button, popover }
    }
}

fn content(commands: Commands, choose: SendEvent, limit: i32) -> (gtk::Box, Fill) {
    let content = gtk::Box::new(Vertical, 0);
    let search = gtk::SearchEntry::builder()
        .placeholder_text("Open a tab in…")
        .build();
    search.update_property(&[gtk::accessible::Property::Label("Open a tab in…")]);
    // GtkMenuButton also moves focus as it maps the popover. Wait until
    // it finishes, including after replacing the previous menu contents.
    let entry = search.downgrade();
    glib::idle_add_local_once(move || {
        if let Some(entry) = entry.upgrade()
            && entry.is_mapped()
        {
            entry.grab_focus();
        }
    });
    content.append(&search);
    let caption = gtk::Label::new(Some("GROVES"));
    caption.set_halign(Align::Start);
    caption.add_css_class("group");
    content.append(&caption);
    let list = gtk::Box::new(Vertical, 0);
    let empty = gtk::Label::new(None);
    empty.add_css_class("detail");
    empty.set_visible(false);
    list.append(&empty);
    let scroll = gtk::ScrolledWindow::builder()
        .child(&list)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .max_content_height(limit)
        .build();
    content.append(&scroll);
    let more = line();
    more.append(&image("plus", "list-add"));
    let title = label("New grove…", "name");
    title.set_hexpand(true);
    more.append(&title);
    more.append(&label("Opens Groves", "detail"));
    let new = action(&more, "New grove… Opens Groves", Event::OpenGroves, &choose);
    new.add_css_class("new-grove");
    content.append(&new);
    content.append(&gtk::Separator::new(Horizontal));
    content.append(&host(&commands, &choose));
    // Fill only the grove section; don't replace the search field or its focus.
    let fill = Box::new(move |rows: Vec<MenuGrove>| {
        let mut items = Vec::new();
        empty.set_text(if rows.is_empty() {
            "No groves available"
        } else {
            "No matching groves"
        });
        for row in rows {
            let item = grove(row, &commands, &choose);
            list.append(&item.container);
            items.push(item);
        }
        wire_filter(&search, items, empty, new);
    });
    (content, fill)
}

fn wire_filter(
    search: &gtk::SearchEntry,
    items: Vec<GroveRow>,
    empty: gtk::Label,
    new: gtk::Button,
) {
    let items = Rc::new(items);
    let filter = items.clone();
    let apply = move |entry: &gtk::SearchEntry| {
        let text = entry.text();
        for item in filter.iter() {
            item.container.set_visible(item.row.matches(&text));
        }
        empty.set_visible(!filter.iter().any(|item| item.container.is_visible()));
    };
    apply(search);
    search.connect_changed(apply);
    let next = items.clone();
    search.connect_activate(move |_| {
        if let Some(item) = items.iter().find(|item| item.container.is_visible()) {
            item.open.emit_clicked();
        }
    });
    // Skip the scroller itself, especially when it has no matches.
    let down = gtk::EventControllerKey::new();
    down.set_propagation_phase(gtk::PropagationPhase::Capture);
    down.connect_key_pressed(move |_, key, _, mods| {
        if matches!(key, gdk::Key::Down | gdk::Key::Tab)
            && (mods & !gdk::ModifierType::LOCK_MASK).is_empty()
        {
            let first = next
                .iter()
                .find(|item| item.container.is_visible())
                .map_or(&new, |item| &item.open);
            first.grab_focus();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    search.add_controller(down);
}

fn line() -> gtk::Box {
    let line = gtk::Box::new(Horizontal, 0);
    line.add_css_class("line");
    line
}

fn label(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class(class);
    label.set_xalign(0.0);
    label
}

fn action(content: &gtk::Box, name: &str, event: Event, choose: &SendEvent) -> gtk::Button {
    let button = gtk::Button::builder()
        .has_frame(false)
        .child(content)
        .build();
    button.add_css_class("choice");
    button.update_property(&[gtk::accessible::Property::Label(name)]);
    let send = choose.clone();
    button.connect_clicked(move |_| send(event.clone()));
    button
}

fn keys(line: &gtk::Box, commands: &Commands, key: Option<MenuKey>) {
    if let Some(chord) = key.and_then(|key| commands.chord(key))
        && let Ok(caps) = chord.keycaps()
    {
        line.append(&widgets::keycaps(&caps));
    }
}

struct GroveRow {
    row: MenuGrove,
    container: gtk::Box,
    open: gtk::Button,
}

fn grove(row: MenuGrove, commands: &Commands, choose: &SendEvent) -> GroveRow {
    let line = line();
    if let Target::Grove { monogram, dye, .. } = row.target {
        line.append(&widgets::monogram(
            monogram,
            dye,
            widgets::MonogramSize::Small,
        ));
    }
    let words = gtk::Box::new(Vertical, 0);
    words.set_hexpand(true);
    words.set_valign(Align::Center);
    let head = gtk::Box::new(Horizontal, 0);
    head.add_css_class("head");
    let title = label(row.info.name.as_str(), "name");
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    title.set_tooltip_text(Some(row.info.name.as_str()));
    head.append(&title);
    if row.info.is_default {
        let tag = gtk::Box::new(Horizontal, 0);
        tag.add_css_class("alder-tag");
        tag.append(&image("star", "starred"));
        tag.append(&gtk::Label::new(Some("Default")));
        head.append(&tag);
    }
    words.append(&head);
    let detail = gtk::Box::new(Horizontal, 0);
    detail.add_css_class("head");
    if let Some(distro) = &row.distribution {
        detail.append(&label(distro.as_str(), "detail"));
    }
    let (tone, status) = row.status();
    detail.append(&widgets::status_pill(tone, &status));
    words.append(&detail);
    line.append(&words);

    let name = format!(
        "{}{}, {}",
        row.info.name,
        if row.info.is_default { ", default" } else { "" },
        status.as_str()
    );
    let button = action(
        &line,
        &name,
        Event::ChooseGrove(row.info.name.clone()),
        choose,
    );
    let container = gtk::Box::new(Horizontal, 0);
    container.add_css_class("grove-row");
    if let Target::Grove { dye, .. } = row.target {
        container.add_css_class(dye.token());
    }
    button.set_hexpand(true);
    container.append(&button);
    for (axis, direction) in [(Axis::Horizontal, "right"), (Axis::Vertical, "down")] {
        let label = format!("Split {direction} in {}", row.info.name);
        let icon = image("columns-2", "view-dual");
        if axis == Axis::Vertical {
            icon.add_css_class("down");
        }
        let split = gtk::Button::builder()
            .child(&icon)
            .valign(Align::Center)
            .tooltip_text(&label)
            .build();
        split.add_css_class("split");
        split.update_property(&[gtk::accessible::Property::Label(&label)]);
        let send = choose.clone();
        let target = row.info.name.clone();
        split.connect_clicked(move |_| send(Event::SplitGrove(target.clone(), axis)));
        container.append(&split);
    }
    if row.key.is_some() {
        let tail = gtk::Box::new(Horizontal, 0);
        tail.add_css_class("tail");
        keys(&tail, commands, row.key);
        let click = gtk::GestureClick::new();
        let open = button.clone();
        click.connect_released(move |_, _, _, _| open.emit_clicked());
        tail.add_controller(click);
        container.append(&tail);
    }
    GroveRow {
        row,
        container,
        open: button,
    }
}

fn host(commands: &Commands, choose: &SendEvent) -> gtk::Button {
    let line = line();
    let mark = image("alder", "computer");
    mark.add_css_class("host-mark");
    mark.set_valign(Align::Center);
    line.append(&mark);
    let words = gtk::Box::new(Vertical, 0);
    words.set_hexpand(true);
    words.set_valign(Align::Center);
    let head = gtk::Box::new(Horizontal, 0);
    head.add_css_class("head");
    head.append(&label("Alder (system)", "name"));
    head.append(&image("lock", "system-lock-screen"));
    words.append(&head);
    words.append(&label(
        "The read-only host, for bootc and updates",
        "detail",
    ));
    line.append(&words);
    keys(&line, commands, Some(MenuKey::Host));
    let host = action(
        &line,
        "Alder (system), the read-only host, for bootc and updates",
        Event::ChooseHost,
        choose,
    );
    host.add_css_class("host");
    host
}

pub fn style(tokens: &Tokens) -> Result<String, String> {
    let metric = |name| {
        tokens
            .app(name)
            .ok_or_else(|| format!("no app.{name} token"))
    };
    let stroke = metric("stack-stroke")?;
    let mut css = format!("
.terminal-header menubutton.arrow > button {{ min-width: {arrow}px; min-height: {tool}px; padding: 0; background: transparent; color: @alder-ink-2; }}
.terminal-header menubutton.arrow {{ margin-right:{gap}px; }}
.terminal-header menubutton.arrow > button:hover, .terminal-header menubutton.arrow > button:checked {{ background: @alder-fill-2; }}
.terminal-header menubutton.arrow > button image {{ -gtk-icon-size:{icon}px; }}
popover.terminal-menu > contents {{ background: @alder-paper-raised; padding: {pad}px; min-width:{width}px; color:@alder-ink; }}
.terminal-menu .group {{ color:@alder-ink-3; font-size:{caption}px; padding:{row_pad}px {row_pad}px {pad}px; }}
.terminal-menu entry {{ min-height:{field}px; }}
.terminal-menu .line {{ border-spacing:{row_pad}px; }}
.terminal-menu .head {{ border-spacing:{pad}px; }}
.terminal-menu button.choice {{ min-height:{height}px; padding:0 {row_pad}px; border-radius:{radius}px; background: transparent; box-shadow:none; color:@alder-ink; }}
.terminal-menu button.choice:hover, .terminal-menu button.choice:focus-visible {{ background: @alder-fill-2; }}
.terminal-menu .grove-row {{ border-radius:{radius}px; padding-right:{row_pad}px; }}
.terminal-menu .grove-row:hover, .terminal-menu .grove-row:focus-within {{ background:@alder-fill-2; }}
.terminal-menu .grove-row button.choice {{ background:transparent; }}
.terminal-menu .grove-row .tail {{ margin-left:{row_pad}px; }}
.terminal-menu button.split {{ padding:0; min-width:{split}px; min-height:{split}px; border-radius:{radius}px; opacity:0; margin-left:{stroke}px; background:@alder-paper-raised; color:@alder-ink-2; }}
.terminal-menu .grove-row:hover button.split, .terminal-menu .grove-row:focus-within button.split {{ opacity:1; }}
.terminal-menu button.split:hover {{ color:@alder-ink; background:@alder-fill-3; }}
.terminal-menu button.split image.down {{ -gtk-icon-transform:rotate(90deg); }}
.terminal-menu .detail {{ color:@alder-ink-2; font-size:{small}px; font-weight:normal; }}
.terminal-menu .name {{ font-weight:bold; }}
.terminal-menu .alder-tag image {{ -gtk-icon-size:{caption}px; }}
.terminal-menu button.new-grove {{ min-height:{more}px; color:@alder-ink-2; }}
.terminal-menu .host-mark {{ background:@alder-fill-2; padding:{pad}px; border-radius:{radius}px; }}
.terminal-menu button.host {{ min-height:{host}px; color:@alder-ink-2; }}
.terminal-menu separator {{ background:@alder-hairline; margin:{pad}px 0; }}",
        split = metric("empty-icon")?,
        arrow = tokens.space("5").ok_or("no arrow spacing")?, tool = metric("tool")?,
        gap = metric("header-gap")?, icon = metric("icon-sm")?, pad = metric("pal-pad")?,
        row_pad = metric("row-pad")?, width = metric("dlg-width")? - metric("dlg-pad")?,
        caption = tokens.type_size("caption"), field = metric("pathbar-height")?,
        height = metric("dlg-head-height")?, radius = tokens.radius("control"),
        small = tokens.type_size("small"), more = metric("pal-foot-height")?, host = metric("pal-field-height")?,
    );
    for dye in alder_view::Dye::ALL {
        let name = dye.token();
        css.push_str(&format!("\n.terminal-menu .grove-row.{name}:hover, .terminal-menu .grove-row.{name}:focus-within {{ box-shadow:inset {stroke}px 0 @alder-grove-{name}; }}"));
    }
    Ok(css)
}
