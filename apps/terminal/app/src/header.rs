//! One draggable header, with the tab strip in place of a window title.
use alder_terminal_model::{Activity, Event, TabView};
use alder_tokens::Tokens;
use alder_ui::widgets;
use alder_view::{Chip, Dye, IconName};
use libadwaita::gtk::{self, Align, Orientation::Horizontal, pango, prelude::*};
use std::rc::Rc;

pub type SendEvent = Rc<dyn Fn(Event)>;

pub struct Header {
    pub handle: gtk::WindowHandle,
    pub menu: crate::menu::Menu,
    pub search: gtk::Button,
    /// The quick terminal's "keep it open" and "fill the screen" toggles; `None` in a window.
    pub pin: Option<gtk::ToggleButton>,
    pub expand: Option<gtk::ToggleButton>,
    viewport: gtk::Viewport,
    strip: gtk::Box,
    shown: Vec<TabView>,
    send: SendEvent,
}

pub(super) fn button(icon: &str, fallback: &str, name: &str, class: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .child(&crate::menu::image(icon, fallback))
        .has_frame(false)
        .valign(Align::Center)
        .tooltip_text(name)
        .build();
    button.add_css_class(class);
    button.update_property(&[gtk::accessible::Property::Label(name)]);
    button
}

impl Header {
    pub fn new(send: SendEvent, menu: crate::menu::Menu, quick: bool) -> Self {
        let handle = gtk::WindowHandle::new();
        let bar = gtk::Box::new(Horizontal, 0);
        bar.add_css_class("alder-header");
        bar.add_css_class("terminal-header");
        handle.set_child(Some(&bar));
        let add = button("plus", "list-add", "New tab", "alder-tool");
        let new = send.clone();
        add.connect_clicked(move |_| new(Event::NewDefaultTab));
        bar.append(&add);
        bar.append(&menu.button);
        let strip = gtk::Box::new(Horizontal, 0);
        strip.add_css_class("terminal-strip");
        strip.set_accessible_role(gtk::AccessibleRole::TabList);
        let viewport = gtk::Viewport::builder().child(&strip).build();
        bar.append(
            &gtk::ScrolledWindow::builder()
                .child(&viewport)
                .hexpand(true)
                .vscrollbar_policy(gtk::PolicyType::Never)
                .build(),
        );
        let search = button(
            "search",
            "system-search",
            "Search in pane (Ctrl+Shift+F)",
            "alder-tool",
        );
        let (pin, expand) = if quick {
            // `16f`: the tabs, then "keep it open", "fill the screen" and the menu; no window
            // controls, since F12 is what closes it.
            let toggle = |icon, fallback, name| {
                let toggle = gtk::ToggleButton::builder()
                    .child(&crate::menu::image(icon, fallback))
                    .has_frame(false)
                    .valign(Align::Center)
                    .tooltip_text(name)
                    .build();
                toggle.add_css_class("alder-tool");
                toggle.update_property(&[gtk::accessible::Property::Label(name)]);
                toggle
            };
            let pin = toggle("pin", "view-pin", "Keep it open");
            let expand = toggle("maximize-2", "view-fullscreen", "Fill the screen");
            bar.append(&pin);
            bar.append(&expand);
            let main_menu = button("menu", "open-menu", "Main menu", "alder-tool");
            main_menu.set_sensitive(false);
            bar.append(&main_menu);
            (Some(pin), Some(expand))
        } else {
            bar.append(&search);
            let main_menu = button("menu", "open-menu", "Main menu", "alder-tool");
            main_menu.set_sensitive(false);
            bar.append(&main_menu);
            let rule = gtk::Box::new(Horizontal, 0);
            rule.add_css_class("alder-rule");
            rule.set_valign(Align::Center);
            bar.append(&rule);
            for (glyph, fallback, name, action) in [
                ("minus", "window-minimize", "Minimise", "window.minimize"),
                (
                    "square",
                    "window-maximize",
                    "Maximise or restore",
                    "window.toggle-maximized",
                ),
                ("x", "window-close", "Close window", "window.close"),
            ] {
                let control = button(glyph, fallback, name, "alder-wc");
                control.set_action_name(Some(action));
                bar.append(&control);
            }
            (None, None)
        };
        Self {
            handle,
            search,
            pin,
            expand,
            menu,
            viewport,
            strip,
            shown: Vec::new(),
            send,
        }
    }

    pub fn show(&mut self, tabs: Vec<TabView>) {
        if tabs == self.shown {
            return;
        }
        while let Some(child) = self.strip.first_child() {
            self.strip.remove(&child);
        }
        for tab in &tabs {
            let item = tab_button(tab, &self.send);
            self.strip.append(&item);
            if tab.current {
                // The new item has no bounds until GTK lays out this strip.
                let viewport = self.viewport.downgrade();
                item.add_tick_callback(move |item, _| {
                    if item.width() == 0 {
                        return gtk::glib::ControlFlow::Continue;
                    }
                    if let Some(viewport) = viewport.upgrade() {
                        viewport.scroll_to(item, None);
                    }
                    gtk::glib::ControlFlow::Break
                });
            }
        }
        self.shown = tabs;
    }
}

pub(super) fn target_chip(chip: &Chip, widget: &gtk::Widget) -> gtk::Widget {
    // The kit draws a grove's monogram inside its chip. Adwaita spells the host
    // lock differently from the design icon set.
    let mut target = chip.clone();
    if let Chip::Tag {
        icon: Some(icon), ..
    } = &mut target
        && icon.as_str() == "lock"
        && !gtk::IconTheme::for_display(&widget.display()).has_icon("lock-symbolic")
        && let Ok(lock) = IconName::new("system-lock-screen")
    {
        *icon = lock;
    }
    widgets::chip(&target)
}

fn tab_button(tab: &TabView, send: &SendEvent) -> gtk::Overlay {
    let item = gtk::Overlay::new();
    item.set_hexpand(false);
    item.set_valign(Align::Center);
    item.add_css_class("terminal-tab");
    let row = gtk::Box::new(Horizontal, 0);
    item.set_child(Some(&row));
    let select = gtk::Button::new();
    select.set_has_frame(false);
    select.add_css_class("alder-tool");
    select.set_hexpand(true);
    select.set_accessible_role(gtk::AccessibleRole::Tab);
    select.update_state(&[gtk::accessible::State::Selected(Some(tab.current))]);
    let id = tab.id;
    let focus = send.clone();
    select.connect_clicked(move |_| focus(Event::FocusTab(id)));
    let content = gtk::Box::new(Horizontal, 0);
    content.append(&target_chip(&tab.target, item.upcast_ref()));
    let title = gtk::Label::builder()
        .label(tab.title.as_str())
        .single_line_mode(true)
        .ellipsize(pango::EllipsizeMode::End)
        .max_width_chars(0)
        .xalign(0.0)
        .hexpand(true)
        .build();
    title.add_css_class("session-title");
    content.append(&title);
    if tab.activity == Activity::Finished {
        let check = crate::menu::image("check", "object-select");
        check.add_css_class("finished");
        check.set_valign(Align::Center);
        check.set_tooltip_text(Some("Command finished"));
        content.append(&check);
    } else if tab.panes.len() > 1 && (tab.current || tab.activity == Activity::Quiet) {
        let count = gtk::Box::new(Horizontal, 0);
        count.add_css_class("pane-count");
        count.append(&crate::menu::image("columns-2", "view-dual"));
        count.append(&gtk::Label::new(Some(&tab.panes.len().to_string())));
        content.append(&count);
    } else if tab.activity != Activity::Quiet {
        let dot = gtk::Box::new(Horizontal, 0);
        dot.set_valign(Align::Center);
        dot.add_css_class("activity");
        content.append(&dot);
    }
    select.set_child(Some(&content));
    row.append(&select);
    if tab.current {
        item.add_css_class("current");
        let line = gtk::Box::new(Horizontal, 0);
        line.add_css_class("underline");
        if let Chip::Grove { dye, .. } = &tab.target {
            line.add_css_class(dye.token());
        }
        line.set_valign(Align::End);
        line.set_can_target(false);
        item.add_overlay(&line);
        let close = button("x", "window-close", "Close tab", "alder-tool");
        close.add_css_class("close-tab");
        let send = send.clone();
        close.connect_clicked(move |_| send(Event::CloseTab(id)));
        row.append(&close);
    }
    item
}

pub fn install_style(display: &gtk::gdk::Display, tokens: &Tokens) -> Result<(), String> {
    let metric = |name| {
        tokens
            .app(name)
            .ok_or_else(|| format!("no app.{name} token"))
    };
    let space = |name| {
        tokens
            .space(name)
            .ok_or_else(|| format!("no space.{name} token"))
    };
    let mut css = format!("
.terminal-header {{ background: @alder-paper-side; padding-left: {pad}px; box-shadow: inset 0 -{hair}px @alder-hairline; }}
.terminal-header button.alder-tool:disabled {{ opacity: 1; color: @alder-ink-3; }}
.terminal-header button.alder-tool:disabled image {{ opacity: 1; color: @alder-ink-2; }}
.terminal-header button.alder-wc image, button.close-tab image {{ -gtk-icon-size: {small}px; }}
.terminal-strip {{ border-spacing: {gap}px; }}
.terminal-tab {{ min-width: {width}px; min-height: {height}px; padding: 0 {pad}px; border-radius: {radius}px; }}
.terminal-tab.current {{ background: @alder-paper-raised; box-shadow: 0 0 0 {hair}px @alder-hairline; }}
.terminal-tab .alder-chip {{ background: none; padding: 0; color: @alder-ink-2; font-weight: 500; }}
.terminal-tab .alder-chip .alder-mono {{ margin-right: {pad}px; }}
.terminal-tab .session-title {{ margin-left: {text_gap}px; color: @alder-ink; font-weight: 500; }}
.terminal-tab.current .session-title {{ font-weight: 600; }}
.terminal-tab .activity {{ background: @alder-accent; min-width: {dot}px; min-height: {dot}px; border-radius: {pill}px; margin-right: {gap}px; }}
.terminal-tab .underline {{ background: @alder-ink-3; min-height: {stroke}px; margin: 0 {gap}px; }}
.terminal-tab button.close-tab {{ color: @alder-ink-3; min-width: {close}px; min-height: {close}px; }}
.terminal-body {{ background: @alder-paper-raised; }}
.terminal-grid {{ padding: {inset}px {side}px 0; }}",
        pad = metric("header-gap")?, hair = metric("row-gap")?,
        small = metric("icon-sm")?, gap = space("1")?, width = metric("sidebar-width")?,
        height = metric("pathbar-height")?, radius = tokens.radius("control"), text_gap = metric("chip-gap")?,
        dot = metric("pill-dot")?, pill = tokens.radius("pill"), stroke = metric("stack-stroke")?,
        close = metric("app-icon")?, inset = space("3")?, side = space("6")?,
    );
    for dye in Dye::ALL {
        let name = dye.token();
        css.push_str(&format!(
            "\n.terminal-tab .underline.{name} {{ background: @alder-grove-{name}; }}"
        ));
    }
    css.push_str(&crate::window::quick::style(tokens)?);
    css.push_str(&crate::menu::style(tokens)?);
    css.push_str(&crate::panes::style(tokens)?);
    css.push_str(&crate::search::style(tokens)?);
    css.push_str(&crate::gutter::style(tokens)?);
    css.push_str(&crate::paths::style(tokens)?);
    let provider = gtk::CssProvider::new();
    provider.load_from_string(&css);
    gtk::style_context_add_provider_for_display(
        display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
    );
    Ok(())
}
