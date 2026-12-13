//! One draggable header, with the tab strip in place of a window title.
use alder_terminal_model::{Activity, Event, TabView, Target};
use alder_tokens::Tokens;
use alder_ui::widgets;
use alder_view::{Chip, Dye, IconName};
use libadwaita::gtk::{self, Align, Orientation::Horizontal, gio, pango, prelude::*};
use std::rc::Rc;

pub type SendEvent = Rc<dyn Fn(Event)>;

pub struct Header {
    pub handle: gtk::WindowHandle,
    viewport: gtk::Viewport,
    strip: gtk::Box,
    shown: Vec<TabView>,
    send: SendEvent,
}

fn button(icon: &str, fallback: &str, name: &str, class: &str) -> gtk::Button {
    let glyph = gio::ThemedIcon::from_names(&[
        &format!("{icon}-symbolic"),
        &format!("{fallback}-symbolic"),
    ]);
    let button = gtk::Button::builder()
        .child(&gtk::Image::from_gicon(&glyph))
        .has_frame(false)
        .valign(Align::Center)
        .tooltip_text(name)
        .build();
    button.add_css_class(class);
    button.update_property(&[gtk::accessible::Property::Label(name)]);
    button
}

impl Header {
    pub fn new(send: SendEvent) -> Self {
        let handle = gtk::WindowHandle::new();
        let bar = gtk::Box::new(Horizontal, 0);
        bar.add_css_class("alder-header");
        bar.add_css_class("terminal-header");
        handle.set_child(Some(&bar));
        let add = button("plus", "list-add", "New tab", "alder-tool");
        let new = send.clone();
        add.connect_clicked(move |_| new(Event::NewTab(Target::Host)));
        bar.append(&add);
        let arrow = button("chevron-down", "pan-down", "New tab options", "alder-tool");
        arrow.add_css_class("arrow");
        arrow.set_sensitive(false);
        bar.append(&arrow);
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
        // These surfaces have their own issues. Don't offer a working-looking dead control.
        for (glyph, fallback, name) in [
            ("search", "system-search", "Search"),
            ("menu", "open-menu", "Main menu"),
        ] {
            let tool = button(glyph, fallback, name, "alder-tool");
            tool.set_sensitive(false);
            bar.append(&tool);
        }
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
        Self {
            handle,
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
    // The kit draws a grove's monogram inside its chip. Adwaita spells the host
    // lock differently from the design icon set.
    let mut target = tab.target.clone();
    if let Chip::Tag {
        icon: Some(icon), ..
    } = &mut target
        && icon.as_str() == "lock"
        && !gtk::IconTheme::for_display(&item.display()).has_icon("lock-symbolic")
        && let Ok(lock) = IconName::new("system-lock-screen")
    {
        *icon = lock;
    }
    content.append(&widgets::chip(&target));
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
    if tab.activity != Activity::Quiet {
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
        if let Chip::Grove { dye, .. } = &target {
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
.terminal-header button.arrow {{ min-width: {arrow}px; margin-right: {pad}px; }}
.terminal-header button.alder-tool:disabled {{ opacity: 1; color: @alder-ink-3; }}
.terminal-header button.alder-tool:disabled image {{ opacity: 1; color: @alder-ink-2; }}
.terminal-header button.arrow image, .terminal-header button.alder-wc image, button.close-tab image {{ -gtk-icon-size: {small}px; }}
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
        pad = metric("header-gap")?, hair = metric("row-gap")?, arrow = space("5")?,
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
    let provider = gtk::CssProvider::new();
    provider.load_from_string(&css);
    gtk::style_context_add_provider_for_display(
        display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
    );
    Ok(())
}
