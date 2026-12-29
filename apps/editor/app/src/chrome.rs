//! Editor-specific contents of the kit frame: sidebar switch, document tabs and strip.
use alder_editor_model::{Event, Pane, PaneView, SaveState, Strip, Tab};
use alder_tokens::Tokens;
use alder_ui::widgets::{self, WindowAction};
use alder_view::{
    Action, ActionId, EmptyState, Header, HeaderForm, IconName, Label, Text, Tool, ViewError,
};
use libadwaita::{
    self as adw,
    gtk::{
        self, Align,
        Orientation::{Horizontal, Vertical},
        glib, pango,
    },
    prelude::*,
};
use std::rc::Rc;

pub type SendEvent = Rc<dyn Fn(Event)>;

pub fn image(glyph: &str) -> gtk::Image {
    gtk::Image::from_icon_name(&format!("{glyph}-symbolic"))
}

pub fn button(glyph: &str, name: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .child(&image(glyph))
        .tooltip_text(name)
        .has_frame(false)
        .valign(Align::Center)
        .build();
    button.add_css_class("alder-tool");
    button.update_property(&[gtk::accessible::Property::Label(name)]);
    button
}

pub fn sidebar(outline: &gtk::Box, folder: &gtk::Box) -> (gtk::Box, gtk::Button) {
    let side = gtk::Box::new(Vertical, 0);
    side.add_css_class("editor-side");
    side.set_hexpand(false);
    let head = gtk::Box::new(Horizontal, 0);
    head.add_css_class("alder-header");
    let hide = button("panel-left", "Hide sidebar");
    hide.add_css_class("on");
    let show = button("panel-left", "Show sidebar");
    side.bind_property("visible", &show, "visible")
        .invert_boolean()
        .sync_create()
        .build();
    let weak = side.downgrade();
    hide.connect_clicked(move |_| {
        if let Some(side) = weak.upgrade() {
            side.set_visible(false);
        }
    });
    let weak = side.downgrade();
    show.connect_clicked(move |_| {
        if let Some(side) = weak.upgrade() {
            side.set_visible(true);
        }
    });
    head.append(&hide);
    let pages = gtk::Stack::new();
    pages.set_vexpand(true);
    pages.add_titled(outline, Some("outline"), "Outline");
    pages.add_titled(folder, Some("folder"), "Folder");
    let switch = gtk::StackSwitcher::builder()
        .stack(&pages)
        .hexpand(true)
        .valign(Align::Center)
        .build();
    switch.add_css_class("editor-switch");
    head.append(&switch);
    side.append(&head);
    side.append(&pages);
    (side, show)
}

pub fn no_project() -> Result<gtk::Widget, ViewError> {
    let view = EmptyState {
        icon: IconName::new("folder")?,
        title: Text::new("No project open"),
        body: None,
        actions: Vec::new(),
    };
    let empty = widgets::empty_state(&view, |_| {});
    empty.set_vexpand(true);
    Ok(empty)
}

#[cfg(feature = "fixture")]
pub fn folder(
    root: &gtk::Box,
    project: &alder_editor_model::fixtures::Project,
    tabs: &[Tab],
    send: SendEvent,
) -> Result<(), ViewError> {
    clear(root);
    if let Some(view) = project.sidebar(tabs)? {
        let project = project.clone();
        let list = widgets::sidebar(
            &view,
            move |row| {
                if let Some(id) = project.document(row) {
                    send(Event::Select(id));
                }
            },
            |_| {},
        );
        list.set_vexpand(true);
        root.append(&list);
        root.append(
            &gtk::Button::builder()
                .label("Show in Files")
                .sensitive(false)
                .tooltip_text("Not available in a fixture")
                .build(),
        );
    } else {
        root.append(&no_project()?);
    }
    Ok(())
}

pub fn tools(
    window: &adw::ApplicationWindow,
    menu_visible: bool,
) -> Result<gtk::Widget, ViewError> {
    let menu = Action::new(
        ActionId::new("menu")?,
        Text::new("Main menu"),
        Label::new("Main menu")?,
    )
    .with_icon(IconName::new("menu")?)
    .disabled();
    let trailing = Vec::from_iter(menu_visible.then_some(Tool {
        action: menu,
        active: false,
    }));
    let header = Header {
        leading: Vec::new(),
        form: HeaderForm::Title(Text::new("")),
        trailing,
    };
    let weak = window.downgrade();
    let tools = widgets::header(
        &header,
        |_| {},
        |_| {},
        move |action| {
            let Some(window) = weak.upgrade() else { return };
            match action {
                WindowAction::Close => window.close(),
                WindowAction::Minimize => window.minimize(),
                WindowAction::Maximize if window.is_maximized() => window.unmaximize(),
                WindowAction::Maximize => window.maximize(),
            }
        },
    );
    tools.set_hexpand(false);
    Ok(tools)
}

pub struct Tabs {
    pub handle: gtk::WindowHandle,
    viewport: gtk::Viewport,
    row: gtk::Box,
    pub add: gtk::Button,
}

impl Tabs {
    pub fn new(
        window: &adw::ApplicationWindow,
        show: &gtk::Button,
        preview: &gtk::ToggleButton,
        split: &gtk::ToggleButton,
        find: &gtk::ToggleButton,
    ) -> Result<Self, ViewError> {
        let handle = gtk::WindowHandle::new();
        let bar = gtk::Box::new(Horizontal, 0);
        bar.add_css_class("editor-bar");
        bar.append(show);
        let row = gtk::Box::new(Horizontal, 0);
        row.add_css_class("editor-tabs");
        row.set_accessible_role(gtk::AccessibleRole::TabList);
        let add = button("plus", "New document (Ctrl+N)");
        let viewport = gtk::Viewport::builder().child(&row).build();
        bar.append(
            &gtk::ScrolledWindow::builder()
                .child(&viewport)
                .propagate_natural_width(true)
                .vscrollbar_policy(gtk::PolicyType::Never)
                .build(),
        );
        bar.append(&add);
        let space = gtk::Box::new(Horizontal, 0);
        space.set_hexpand(true);
        bar.append(&space);
        bar.append(preview);
        bar.append(split);
        bar.append(find);
        bar.append(&tools(window, true)?);
        handle.set_child(Some(&bar));
        Ok(Self {
            handle,
            viewport,
            row,
            add,
        })
    }

    pub fn show(&self, tabs: &[Tab], dispatch: &SendEvent) {
        clear(&self.row);
        for tab in tabs {
            let item = gtk::Box::new(Horizontal, 0);
            item.set_valign(Align::Center);
            item.add_css_class("editor-tab");
            let select = gtk::Button::new();
            select.add_css_class("alder-tool");
            select.set_accessible_role(gtk::AccessibleRole::Tab);
            select.update_state(&[gtk::accessible::State::Selected(Some(tab.current))]);
            let label = tab.name.as_str();
            select.update_property(&[gtk::accessible::Property::Label(label)]);
            let content = gtk::Box::new(Horizontal, 0);
            content.add_css_class("tab-label");
            if let Some(grove) = &tab.grove {
                content.append(&widgets::chip(grove));
            } else if !tab.failed {
                content.append(&image("file-text"));
            }
            if tab.failed {
                content.prepend(&image("triangle-alert"));
            }
            content.append(&gtk::Label::new(Some(label)));
            if tab.status != SaveState::Saved {
                let dot = gtk::Box::new(Horizontal, 0);
                dot.set_valign(Align::Center);
                dot.add_css_class("unsaved");
                content.append(&dot);
                select.update_property(&[gtk::accessible::Property::Description(if tab.failed {
                    "Could not be saved"
                } else {
                    "Unsaved changes"
                })]);
            }
            select.set_child(Some(&content));
            let send = dispatch.clone();
            let id = tab.id;
            select.connect_clicked(move |_| send(Event::Select(id)));
            item.append(&select);
            let close = button("x", &format!("Close {label}"));
            close.add_css_class("close-tab");
            let send = dispatch.clone();
            close.connect_clicked(move |_| send(Event::Close(id)));
            item.append(&close);
            if tab.current {
                item.add_css_class("current");
                let viewport = self.viewport.downgrade();
                item.add_tick_callback(move |item, _| {
                    if item.width() == 0 {
                        return glib::ControlFlow::Continue;
                    }
                    if let Some(viewport) = viewport.upgrade() {
                        viewport.scroll_to(item, None);
                    }
                    glib::ControlFlow::Break
                });
            }
            self.row.append(&item);
        }
    }
}

fn clear(row: &gtk::Box) {
    while let Some(child) = row.first_child() {
        row.remove(&child);
    }
}

/// Header bar for one pane in two-pane split view (`17o`).
pub struct PaneHeader {
    pub root: gtk::Box,
    name: gtk::Label,
    position: gtk::Label,
    unsaved: gtk::Box,
    pub close: gtk::Button,
}

impl PaneHeader {
    pub fn new() -> Self {
        let root = gtk::Box::builder()
            .orientation(Horizontal)
            .visible(false)
            .build();
        root.add_css_class("pane-head");
        root.append(&image("file-text"));
        let name = gtk::Label::builder()
            .xalign(0.0)
            .ellipsize(pango::EllipsizeMode::End)
            .build();
        name.add_css_class("pane-name");
        root.append(&name);
        let position = gtk::Label::builder().xalign(0.0).build();
        position.add_css_class("pane-position");
        root.append(&position);
        let unsaved = gtk::Box::builder()
            .valign(Align::Center)
            .visible(false)
            .build();
        unsaved.add_css_class("unsaved");
        root.append(&unsaved);
        let spacer = gtk::Box::new(Horizontal, 0);
        spacer.set_hexpand(true);
        root.append(&spacer);
        let close = button("x", "Close pane");
        close.add_css_class("pane-close");
        close.set_focus_on_click(false);
        root.append(&close);
        Self {
            root,
            name,
            position,
            unsaved,
            close,
        }
    }

    pub fn connect(&self, pane: Pane, dispatch: SendEvent) {
        let send_close = dispatch.clone();
        self.close
            .connect_clicked(move |_| send_close(Event::ClosePane(pane)));
        let click = gtk::GestureClick::new();
        let close_weak = self.close.downgrade();
        let root_weak = self.root.downgrade();
        click.connect_pressed(move |_, _, x, y| {
            if let (Some(close), Some(root)) = (close_weak.upgrade(), root_weak.upgrade())
                && let Some(bounds) = close.compute_bounds(&root)
                && bounds.contains_point(&gtk::graphene::Point::new(x as f32, y as f32))
            {
                return;
            }
            dispatch(Event::FocusPane(pane));
        });
        self.root.add_controller(click);
    }

    pub fn update(&self, pane: &PaneView) {
        let label = pane.name.as_str();
        self.name.set_label(label);
        self.position.set_label(&format!(
            "Ln {}, Col {}",
            pane.caret.line, pane.caret.column
        ));
        self.unsaved.set_visible(pane.status != SaveState::Saved);
        let tip = format!("Close {label} pane");
        self.close.set_tooltip_text(Some(&tip));
        self.close
            .update_property(&[gtk::accessible::Property::Label(&tip)]);
    }
}

pub fn split_button() -> gtk::ToggleButton {
    let toggle = gtk::ToggleButton::builder()
        .has_frame(false)
        .valign(Align::Center)
        .focus_on_click(false)
        .child(&image("panel-right"))
        .tooltip_text("Split view (Ctrl+\\)")
        .sensitive(false)
        .build();
    toggle.add_css_class("alder-tool");
    toggle.update_property(&[gtk::accessible::Property::Label("Split view")]);
    toggle
}

pub fn strip(
    row: &gtk::Box,
    strip: &Strip,
    position: &gtk::Label,
    folder: Option<&alder_editor_model::GroveFolder>,
    language_label: Option<&str>,
    split: bool,
) {
    clear(row);
    if let Some(chip) = &strip.location {
        row.append(&widgets::chip(chip));
    }
    let path = folder.map(|f| f.breadcrumb()).filter(|p| !p.is_empty());
    if let Some(path) = &path {
        let crumbs = gtk::Label::builder()
            .label(format!("{path} /"))
            .xalign(0.0)
            .ellipsize(pango::EllipsizeMode::Start)
            .build();
        row.append(&crumbs);
    }
    let name = gtk::Label::builder()
        .label(strip.name.as_str())
        .hexpand(true)
        .xalign(0.0)
        .ellipsize(pango::EllipsizeMode::End)
        .build();
    name.add_css_class("filename");
    row.append(&name);
    if split {
        row.append(&gtk::Label::new(Some("Two files side by side")));
    }
    let fallback = strip.language.label();
    row.append(&gtk::Label::new(Some(
        language_label.unwrap_or(fallback.as_str()),
    )));
    row.append(position);
    if matches!(
        strip.language,
        alder_editor_model::Language::Rust | alder_editor_model::Language::Toml
    ) {
        row.append(&gtk::Label::new(Some(&format!(
            "Spaces: {}",
            crate::guides::WIDTH
        ))));
    }
    if strip.status == SaveState::Saved && !strip.untitled {
        let check = image("check");
        check.add_css_class("saved");
        row.append(&check);
    }
    let state = gtk::Label::new(Some(save_status(strip)));
    state.add_css_class("save-state");
    if strip.failed {
        let warning = image("circle-alert");
        warning.add_css_class("save-failed");
        row.append(&warning);
        state.add_css_class("save-failed");
    }
    row.append(&state);
}

pub fn save_status(strip: &Strip) -> &'static str {
    if strip.failed {
        return "Not saved";
    }
    match strip.status {
        SaveState::Saved if strip.untitled => "New",
        SaveState::Saved => "Saved",
        SaveState::Edited => "Not saved",
        SaveState::Saving => "Saving…",
        SaveState::Conflicted => "Changed on disk",
    }
}

pub fn code_button() -> gtk::Button {
    let content = gtk::Box::new(Horizontal, 0);
    content.add_css_class("tab-label");
    content.append(&image("file-code"));
    let name = "Open folder in VS Code";
    content.append(&gtk::Label::new(Some(name)));
    let button = gtk::Button::builder()
        .child(&content)
        .valign(Align::Center)
        .focus_on_click(false)
        .build();
    button.add_css_class("code-folder");
    button.update_property(&[gtk::accessible::Property::Label(name)]);
    button
}

pub fn install_style(display: &gtk::gdk::Display, tokens: &Tokens) -> Result<(), String> {
    let app = |name| {
        tokens
            .app(name)
            .ok_or_else(|| format!("missing app.{name}"))
    };
    let css = format!(
        r#"
.editor-quick.alder-pal {{ margin-top: {quick_top}px; box-shadow: 0 0 0 {hair}px @alder-hairline-strong, 0 {indent}px {height}px @alder-hairline-strong; }}
.editor-quick.alder-pal entry.alder-pal-field {{ padding-right: {sidebar}px; font-size: {title}px; }}
.editor-quick .prefixes {{ margin-right: {indent}px; border-spacing: {gap}px; color: @alder-ink-3; font-size: {small_text}px; }}
.editor-quick.alder-pal .alder-pi:not(.on) .alder-ptitle label.alder-mark {{ color: @alder-ink; }}
.editor-quick.alder-pal .alder-pi {{ min-height: {height}px; }}
.editor-find {{ min-width: {find_width}px; margin: {pad}px {inset}px; padding: {space}px; border-spacing: {gap}px; border-radius: {card}px; background: @alder-paper-raised; color: @alder-ink; box-shadow: 0 0 0 {hair}px @alder-hairline-strong, 0 {pad}px {height}px @alder-hairline-strong; }}
.editor-find > box {{ border-spacing: {gap}px; }}
.editor-find button {{ min-height: {tool}px; border-radius: {radius}px; min-width: 0; padding: 0 {pad}px; font-size: {size}px; }}
.editor-find button.alder-tool {{ min-width: {tool}px; padding: 0; }}
.find-field {{ min-height: {field}px; background: @alder-fill-1; box-shadow: inset 0 0 0 {hair}px @alder-hairline-strong; border-radius: {radius}px; padding: 0 {gap}px 0 {pad}px; border-spacing: {small_gap}px; }}
.find-field:focus-within {{ box-shadow: inset 0 0 0 {thin}px @alder-accent; }}
.find-field entry, .find-field entry:focus-within {{ color: @alder-ink; font-size: {size}px; padding: 0; min-height: 0; min-width: 0; border: none; outline: none; background: transparent; box-shadow: none; }}
.find-field .find-count {{ color: @alder-ink-2; font-size: {small_text}px; font-variant-numeric: tabular-nums; }}
.editor-find .find-field button {{ min-width: {inner}px; min-height: {option}px; padding: 0; border-radius: {tick_radius}px; font-family: var(--editor-font-mono); font-size: {caption}px; font-weight: bold; color: @alder-ink-2; }}
.editor-find .find-field button:checked {{ background: @alder-fill-3; color: @alder-ink; }}
.editor-preview {{ background: @alder-paper; border-left: {hair}px solid @alder-hairline-strong; }}
.preview-paper {{ --preview-ui: "{ui}", sans-serif; padding: {top}px {outer}px {top}px {inner}px; color: @alder-ink; font-size: {prose}px; }}
.preview-section + .preview-section {{ margin-top: {inset}px; }}
.preview-marker {{ min-width: {stroke}px; min-height: {close}px; margin: {thin}px {indent}px 0 0; border-radius: {pill}px; }}
.preview-marker.on {{ background: @alder-accent; }}
.preview-title {{ font-family: var(--preview-ui); font-size: {display}px; font-weight: bold; margin-bottom: {pad}px; }}
.preview-heading {{ font-size: {title}px; font-weight: bold; margin-bottom: {gap}px; }}
.preview-item label, .preview-paragraph, .preview-quote {{ font-size: {prose}px; line-height: {leading}; }}
.preview-title + .preview-paragraph {{ font-size: {title}px; color: @alder-ink-2; }}
.preview-paragraph + .preview-paragraph {{ margin-top: {gap}px; }}
.preview-item {{ border-spacing: {space}px; padding: {thin}px 0; }}
.preview-item > label:first-child, .preview-done {{ color: @alder-ink-3; }}
.preview-item checkbutton {{ min-height: {icon}px; padding: 0; margin: 0; opacity: 1; }}
.preview-item checkbutton check {{ opacity: 1; min-width: {icon}px; min-height: {icon}px; padding: 0; margin: 0; border-radius: {tick_radius}px; box-shadow: inset 0 0 0 {hair}px @alder-ink-3; }}
.preview-item checkbutton check:checked {{ background: @alder-ok; color: @alder-paper-raised; box-shadow: none; }}
.preview-done {{ text-decoration-line: line-through; }}
.preview-code {{ margin-top: {gap}px; padding: {pad}px {end}px; background: @alder-fill-1; border-radius: {radius}px; box-shadow: inset 0 0 0 {hair}px @alder-hairline; border-spacing: {small_gap}px; }}
.preview-code-lang {{ font-family: var(--editor-font-mono); font-size: {caption}px; font-weight: bold; color: @alder-ink-3; }}
.preview-code-body {{ font-family: var(--editor-font-mono); font-size: {size}px; color: @alder-ink; }}
.preview-rule {{ margin: {inset}px 0; background: @alder-hairline-strong; min-height: {hair}px; }}
.preview-image {{ margin-top: {gap}px; padding: {pad}px {end}px; border-spacing: {space}px; background: @alder-fill-1; border-radius: {radius}px; box-shadow: inset 0 0 0 {hair}px @alder-hairline; color: @alder-ink-2; }}
.preview-image-alt {{ font-size: {size}px; font-weight: bold; color: @alder-ink; }}
.preview-image-src {{ font-family: var(--editor-font-mono); font-size: {small_text}px; color: @alder-ink-3; }}
.preview-table {{ font-size: {size}px; margin-top: {small_gap}px; }}
.preview-table label {{ border-bottom: {hair}px solid @alder-hairline; padding: {cell}px {pad}px {cell}px 0; }}
.preview-table label.preview-last {{ padding-right: 0; }}
.preview-table label.preview-column {{ font-size: {caption}px; font-weight: bold; text-transform: uppercase; color: @alder-ink-3; border-color: @alder-hairline-strong; }}
.preview-quote {{ margin-top: {end}px; padding: {pad}px {end}px; color: @alder-ink-2; background: @alder-fill-1; border-radius: {radius}px; box-shadow: inset {stroke}px 0 0 {keyword}; }}
.preview-paper.dark .preview-quote {{ box-shadow: inset {stroke}px 0 0 {keyword_dark}; }}
.outline-caption {{ padding: {inset}px {inset}px 0; color: @alder-ink-3; font-size: {small_text}px; }}
.outline-caption label:first-child {{ font-weight: bold; font-size: {caption}px; }}
.outline-title {{ font-weight: bold; }}
.outline-marker {{ min-width: {close}px; font-family: var(--editor-font-mono); font-size: {caption}px; font-weight: bold; color: @alder-ink-3; }}
.editor-side .outline-marker.symbol {{ background: @alder-fill-1; border-radius: {tick_radius}px; min-width: {symbol}px; min-height: {icon}px; color: {keyword}; }}
.editor-side .outline-marker.symbol-type {{ color: {kind}; }}
.editor-side .outline-marker.symbol-test {{ color: {test}; }}
.editor-side .dark .outline-marker.symbol {{ color: {keyword_dark}; }}
.editor-side .dark .outline-marker.symbol-type {{ color: {kind_dark}; }}
.editor-side .dark .outline-marker.symbol-test {{ color: {test_dark}; }}
.editor-strip .code-folder {{ padding: 0 {pad}px; min-height: {switch}px; border-radius: {chip}px; background: @alder-fill-2; color: @alder-ink-2; }}
.editor-strip .code-folder:hover {{ background: @alder-fill-1; color: @alder-ink; }}
.outline-footer {{ padding: {foot}px {inset}px; border-top: {hair}px solid @alder-hairline; color: @alder-ink-2; font-size: {small_text}px; }}
.editor-bar {{ background: @alder-paper; box-shadow: inset 0 -{hair}px @alder-hairline; padding-left: {pad}px; }}
.editor-side {{ min-width: {sidebar}px; background: @alder-paper-side; border-right: {hair}px solid @alder-hairline; }}
.editor-side .alder-side {{ border: none; }}
.editor-side .alder-header {{ padding: 0 {gap}px; border-spacing: {gap}px; }}
.editor-switch {{ background: @alder-fill-2; border-radius: {radius}px; padding: {hair}px; }}
.editor-switch button {{ min-width: 0; background: transparent; color: @alder-ink-2; border: none; box-shadow: none; min-height: {switch}px; padding: 0 {pad}px; border-radius: {chip}px; }}
.editor-switch button:checked label {{ font-weight: bold; }}
.editor-switch button:checked {{ background: @alder-paper-raised; color: @alder-ink; box-shadow: 0 0 0 {hair}px @alder-hairline; }}
.editor-tabs {{ border-spacing: {small_gap}px; padding: 0 {hair}px; }}
.editor-tab {{ min-height: {height}px; padding: 0 {gap}px 0 {pad}px; border-radius: {radius}px; }}
.editor-tab label, .editor-switch label {{ font-weight: normal; }}
.editor-tab .close-tab {{ margin-left: {space}px; }}
.editor-tab.current {{ background: @alder-paper-raised; box-shadow: 0 0 0 {hair}px @alder-hairline; }}
.editor-tab.current label, .editor-strip .filename {{ font-weight: bold; color: @alder-ink; }}
.editor-tab image, .editor-strip {{ color: @alder-ink-3; }}
.tab-label {{ border-spacing: {space}px; }}
.editor-tab button.close-tab {{ min-width: {close}px; min-height: {close}px; }}
.editor-tab button.close-tab image {{ -gtk-icon-size: {small}px; }}
.editor-tab .unsaved {{ background: @alder-ink-2; min-width: {dot}px; min-height: {dot}px; border-radius: {pill}px; }}
.editor-strip {{ min-height: {height}px; padding: 0 {inset}px; background: @alder-paper-raised; box-shadow: inset 0 -{hair}px @alder-hairline; border-spacing: {gap}px; }}
.editor-strip .position {{ margin: 0 {space}px; }}
.editor-strip .saved {{ color: @alder-ok; }}
.editor-strip .save-state {{ color: @alder-ink-2; }}
.editor-strip .save-failed {{ color: @alder-danger-text; font-weight: bold; }}
.editor-paned > separator {{ min-width: {hair}px; background: @alder-hairline-strong; }}
.editor-pane .pane-head {{ min-height: {height}px; padding: 0 {space}px 0 {inset}px; border-spacing: {space}px; font-size: {small_text}px; color: @alder-ink-3; background: @alder-paper-raised; box-shadow: inset 0 -{hair}px @alder-hairline; }}
.editor-pane .pane-head .pane-name {{ color: @alder-ink-2; font-weight: 500; }}
.editor-pane .pane-head .pane-position {{ font-variant-numeric: tabular-nums; color: @alder-ink-3; }}
.editor-pane .pane-head .unsaved {{ background: @alder-ink-2; min-width: {dot}px; min-height: {dot}px; border-radius: {pill}px; }}
.editor-pane .pane-head button.pane-close {{ min-width: {switch}px; min-height: {switch}px; }}
.editor-pane .pane-head button.pane-close image {{ -gtk-icon-size: {small}px; }}
.editor-pane.on .pane-head {{ box-shadow: inset 0 -{thin}px 0 @alder-accent; }}
.editor-pane.on .pane-head .pane-name {{ color: @alder-ink; font-weight: bold; }}
.editor-pane:not(.on) .editor-source {{ opacity: 0.82; }}
.editor-source, .editor-side, .editor-find, .preview-paper {{ --editor-font-mono: "{mono}", monospace; }}
.editor-source, .editor-source * {{ font-family: var(--editor-font-mono); font-size: {size}px; }}
.editor-focus, .editor-focus .alder-header {{ background: {paper}; }}
.editor-focus.dark, .editor-focus.dark .alder-header {{ background: {paper_dark}; }}
.editor-focus .alder-header {{ box-shadow: none; border: none; }}
.editor-focus .alder-rule {{ opacity: 0; }}
.editor-focus .alder-wcs:not(:hover):not(:focus-within) {{ opacity: {quiet}; }}
.editor-focus .focus-exit {{ padding: {foot}px; }}
.editor-focus .focus-exit:hover button {{ background: @alder-fill-3; color: @alder-ink; }}
.editor-focus {{ --focus-font-ui: "{ui}", sans-serif; }}
.editor-focus .editor-source, .editor-focus .editor-source * {{ font-family: var(--focus-font-ui); font-size: {title}px; }}
.focus-pill {{ background: @alder-fill-1; color: @alder-ink-3; border-radius: {pill}px; padding: 0 {end}px; margin: {foot}px 0 {option}px; min-height: {tool}px; border-spacing: {space}px; font-size: {small_text}px; font-variant-numeric: tabular-nums; }}
.focus-pill > label:first-child {{ color: @alder-ink-2; font-weight: bold; }}
"#,
        ui = tokens.font("ui").ok_or("missing UI family")?,
        quiet = app("chart-dashed-opacity")?,
        paper = alder_theme_bridges::css(tokens.syntax.palette(false).get("background")),
        paper_dark = alder_theme_bridges::css(tokens.syntax.palette(true).get("background")),
        quick_top = app("header-height")? + app("pathbar-height")? + app("row-pad")?,
        find_width = app("empty-text-max")?,
        card = tokens.radius("card"),
        tool = app("banner-icon")?,
        field = app("button-height")?,
        option = app("app-icon")?,
        top = app("pathbar-crumb-height")?,
        outer = tokens.space("10").ok_or("missing page margin")?,
        inner = app("mono-md")?,
        indent = app("pal-foot-gap")?,
        thin = app("seg-gap")?,
        stroke = app("ring-stroke")?,
        icon = app("icon")?,
        tick_radius = app("key-radius")?,
        cell = app("caption-pad-bottom")?,
        end = app("banner-pad-end")?,
        display = tokens.type_size("display"),
        title = tokens.type_size("title"),
        prose = tokens.type_size("body-lg"),
        leading = tokens.type_size("heading") / tokens.type_size("title"),
        kind = alder_theme_bridges::css(tokens.syntax.palette(false).get("type")),
        kind_dark = alder_theme_bridges::css(tokens.syntax.palette(true).get("type")),
        test = alder_theme_bridges::css(tokens.syntax.palette(false).get("macro")),
        test_dark = alder_theme_bridges::css(tokens.syntax.palette(true).get("macro")),
        keyword = alder_theme_bridges::css(tokens.syntax.palette(false).get("keyword")),
        keyword_dark = alder_theme_bridges::css(tokens.syntax.palette(true).get("keyword")),
        sidebar = app("sidebar-width")? + app("tool")? + app("header-gap")?,
        hair = app("row-gap")?,
        gap = app("crumb-gap")?,
        pad = app("row-pad")?,
        space = app("header-gap")?,
        small_gap = app("tag-gap")?,
        inset = app("banner-pad-start")?,
        radius = tokens.radius("control"),
        chip = tokens.radius("chip"),
        pill = tokens.radius("pill"),
        height = app("pathbar-height")?,
        symbol = app("header-height")?,
        switch = app("pathbar-crumb-height")?,
        dot = app("pill-dot")?,
        close = app("chip-height")?,
        small = app("icon-sm")?,
        size = tokens.type_size("body"),
        small_text = tokens.type_size("small"),
        caption = tokens.type_size("caption"),
        foot = app("caption-pad-top")?,
        mono = tokens.font("mono").ok_or("missing mono family")?,
    );
    let provider = gtk::CssProvider::new();
    provider.load_from_string(&css);
    gtk::style_context_add_provider_for_display(
        display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
    );
    Ok(())
}
