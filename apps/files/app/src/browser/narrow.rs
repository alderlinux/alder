//! Responsive narrow layout (`15t-files-narrow`, #830): one page at a time below 640 logical px.
//!
//! Uses `adw::Breakpoint` from `alder_tokens::NarrowBreakpoint` and `adw::NavigationView` so
//! Folder, Places, and Details each take the full width with native Back, Escape, and edge swipe.
//! Every decision lives in `alder_files_model::narrow`.

use std::rc::Rc;

use alder_command::CommandId;
use alder_fileops::EntryKind;
use alder_files_model::{
    self as model, BrowserView, EntryView, Event, LayoutMode, NarrowPage, Presentation, SortField,
    ViewMode,
    controls::Controls,
    jobs::{Intent, Make},
    narrow::{self, NarrowFooter, NarrowPrimaryAction},
    trash::{self, TrashPage},
};
use alder_ui::widgets;
use alder_view::{ActionId, AppIconName, Emphasis, IconName, Label, Sidebar, Text};
use libadwaita::{
    self as adw, gio, glib,
    gtk::{self, gdk},
    prelude::*,
};

use super::{Browser, Viewport, chord, explain_disabled, perform_window_action};
use crate::listing::{Anchor, Listing, Rows};

const TAG_FOLDER: &str = "folder";
const TAG_PLACES: &str = "places";
const TAG_DETAILS: &str = "details";

/// Live narrow-footer widgets updated in place on selection and job changes.
pub(super) struct NarrowFootWidgets {
    summary: gtk::Label,
    action_slot: gtk::Box,
}

struct NarrowFolderBody {
    widget: gtk::Widget,
    listing: Listing,
    scroll: gtk::ScrolledWindow,
    selection: gtk::SingleSelection,
    rows: Rows,
    menu: Option<crate::grove_row::FolderMenu>,
}

impl NarrowFootWidgets {
    fn sync(&self, browser: &Rc<Browser>, foot: &NarrowFooter) {
        self.summary.set_label(foot.summary.as_str());
        while let Some(child) = self.action_slot.first_child() {
            self.action_slot.remove(&child);
        }
        let Some(primary) = &foot.primary else {
            return;
        };
        let (id_str, label_text, a11y) = match primary {
            NarrowPrimaryAction::Jobs { label, .. } => {
                ("narrow-jobs", label.as_str(), "Open file operations")
            }
            NarrowPrimaryAction::Open => ("narrow-open", "Open", "Open selected item"),
            NarrowPrimaryAction::Paste => ("narrow-paste", "Paste", "Paste items here"),
        };
        let (Ok(id), Ok(label)) = (ActionId::new(id_str), Label::new(a11y)) else {
            return;
        };
        let mut action = alder_view::Action::new(id, Text::new(label_text), label);
        action.emphasis = Emphasis::Primary;
        let weak = Rc::downgrade(browser);
        let on_action: Rc<dyn Fn(&ActionId)> = Rc::new(move |pressed| {
            let Some(this) = weak.upgrade() else { return };
            match pressed.as_str() {
                "narrow-jobs" => this.jobs_ui.popup(),
                "narrow-open" => {
                    let key = this.state.borrow().selection().first().cloned();
                    if let Some(key) = key {
                        this.dispatch(Event::Activate(key));
                    }
                }
                "narrow-paste" => this.file_op(Intent::Paste),
                _ => (),
            }
        });
        let button = widgets::button(&action, true, &on_action);
        self.action_slot.append(&button);
    }
}

fn tool_button(icon_name: &str, label: &str, enabled: bool) -> gtk::Button {
    let button = gtk::Button::new();
    button.set_has_frame(false);
    button.add_css_class("alder-tool");
    button.set_valign(gtk::Align::Center);
    if let Ok(icon) = IconName::new(icon_name) {
        button.set_child(Some(&widgets::icon(&icon)));
    }
    button.set_sensitive(enabled);
    button.set_tooltip_text(Some(label));
    button.update_property(&[gtk::accessible::Property::Label(label)]);
    button
}

fn header_rule() -> gtk::Box {
    let rule = gtk::Box::new(gtk::Orientation::Vertical, 0);
    rule.add_css_class("alder-rule");
    rule.set_valign(gtk::Align::Center);
    rule
}

fn menu_heading(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(&text.to_uppercase()));
    label.add_css_class("files-narrow-menu-heading");
    label.set_xalign(0.0);
    label
}

fn menu_item(
    text: &str,
    enabled: bool,
    active: bool,
    on_click: impl Fn() + 'static,
) -> gtk::Button {
    let button = gtk::Button::with_label(text);
    button.set_has_frame(false);
    button.add_css_class("files-narrow-menu-item");
    if active {
        button.add_css_class("active");
    }
    button.set_sensitive(enabled);
    if let Some(label) = button.child().and_downcast::<gtk::Label>() {
        label.set_xalign(0.0);
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    }
    button.connect_clicked(move |_| on_click());
    button
}

fn narrow_row_widget(entry: &EntryView, icon_size: i32) -> gtk::Widget {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.set_valign(gtk::Align::Center);
    let icon_slot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    icon_slot.add_css_class("files-narrow-row-icon");
    icon_slot.set_halign(gtk::Align::Center);
    icon_slot.set_valign(gtk::Align::Center);
    if entry.kind == EntryKind::Folder {
        let art = crate::grid::art(entry, icon_size, false);
        art.set_halign(gtk::Align::Center);
        art.set_valign(gtk::Align::Center);
        icon_slot.append(&art);
    } else {
        let art = crate::file_art::row(entry.key.name.as_str());
        art.set_halign(gtk::Align::Center);
        art.set_valign(gtk::Align::Center);
        icon_slot.append(&art);
    }
    row.append(&icon_slot);
    let text = gtk::Box::new(gtk::Orientation::Vertical, 0);
    text.add_css_class("files-narrow-row-text");
    text.set_hexpand(true);
    text.set_valign(gtk::Align::Center);

    let name = gtk::Label::new(Some(entry.key.name.as_str()));
    name.add_css_class("files-narrow-name");
    name.set_xalign(0.0);
    name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    text.append(&name);

    let sub_text = narrow::row_subtitle(entry);
    let sub = gtk::Label::new(Some(sub_text.as_str()));
    sub.add_css_class("files-narrow-sub");
    sub.set_xalign(0.0);
    sub.set_ellipsize(gtk::pango::EllipsizeMode::End);
    text.append(&sub);

    row.append(&text);
    crate::project_row::dim(&row, entry.git);
    if entry.git.is_some() {
        let badge = crate::project_row::badge(entry.git);
        badge.set_valign(gtk::Align::Center);
        row.append(&badge);
    }
    let accessible = format!("{}, {}", entry.label.as_str(), sub_text.as_str());
    row.update_property(&[gtk::accessible::Property::Label(&accessible)]);
    row.upcast()
}

impl Browser {
    /// Attach the token-driven `adw::Breakpoint` (`max-width: 639px` = strictly `< 640px`)
    /// to Files' `adw::ApplicationWindow`.
    pub fn attach_breakpoint(
        self: &Rc<Self>,
        window: &adw::ApplicationWindow,
        bp: alder_tokens::NarrowBreakpoint,
    ) {
        let breakpoint = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            f64::from(bp.max_width_px()),
            adw::LengthUnit::Px,
        ));
        let enter_narrow = Rc::downgrade(self);
        breakpoint.connect_apply(move |_| {
            if let Some(this) = enter_narrow.upgrade() {
                this.on_breakpoint_changed(LayoutMode::Narrow);
            }
        });
        let enter_wide = Rc::downgrade(self);
        breakpoint.connect_unapply(move |_| {
            if let Some(this) = enter_wide.upgrade() {
                this.on_breakpoint_changed(LayoutMode::Wide);
            }
        });
        window.add_breakpoint(breakpoint);
    }

    fn on_breakpoint_changed(self: &Rc<Self>, mode: LayoutMode) {
        if self.state.borrow().layout() == mode {
            return;
        }
        let anchor = self.anchor();
        let state = self.state.take();
        let saved = anchor.and_then(|a| a.remember(&state));
        let state = model::step(state, Event::Scrolled(saved)).0;
        let state = model::step(state, Event::LayoutChanged(mode)).0;
        self.state.replace(state);

        let seq = self.layout_seq.get().wrapping_add(1);
        self.layout_seq.set(seq);
        let weak = Rc::downgrade(self);
        // Defer widget replacement out of GTK's size_allocate pass and coalesce rapid drags.
        glib::idle_add_local_once(move || {
            let Some(this) = weak.upgrade() else { return };
            if this.layout_seq.get() != seq {
                return;
            }
            let resume = Anchor::resume(&this.state.borrow());
            this.update(resume);
        });
    }

    /// Pop the active narrow subpage (Back button, Escape, or edge swipe).
    pub(super) fn narrow_pop(self: &Rc<Self>) {
        let nav = self
            .narrow_nav
            .borrow()
            .as_ref()
            .and_then(glib::WeakRef::upgrade);
        if let Some(nav) = nav
            && nav.navigation_stack().n_items() > 1
        {
            nav.pop();
            return;
        }
        self.redraw(Event::NarrowBack, self.anchor());
    }

    /// Push or reveal a narrow subpage (`Places` or `Details`).
    pub(super) fn narrow_open_page(self: &Rc<Self>, page: NarrowPage) {
        let already_narrow = self.state.borrow().layout().is_narrow();
        if !already_narrow {
            return;
        }
        self.dispatch(Event::NarrowNavigate(page));
        let nav = self
            .narrow_nav
            .borrow()
            .as_ref()
            .and_then(glib::WeakRef::upgrade);
        let Some(nav) = nav else {
            self.update(self.anchor());
            return;
        };
        if page == NarrowPage::Folder {
            nav.pop_to_tag(TAG_FOLDER);
            return;
        }
        let tag = match page {
            NarrowPage::Places => TAG_PLACES,
            NarrowPage::Details => TAG_DETAILS,
            NarrowPage::Folder => TAG_FOLDER,
        };
        if nav.find_page(tag).is_some() {
            nav.pop_to_tag(tag);
            return;
        }
        let Ok(view) = self.view() else { return };
        let Ok(controls) = Controls::new(&self.state.borrow(), &view) else {
            return;
        };
        let controls = if self.in_trash() {
            match controls.showing_trash() {
                Ok(c) => Rc::new(c),
                Err(_) => return,
            }
        } else {
            Rc::new(controls)
        };
        let built = match page {
            NarrowPage::Places => self.narrow_places_nav_page(&controls, &view),
            NarrowPage::Details => self.narrow_details_nav_page(&controls, &view),
            NarrowPage::Folder => return,
        };
        if let Ok(nav_page) = built {
            nav.push(&nav_page);
        }
    }

    /// Refresh the narrow footer in place when selection or background jobs change.
    pub(super) fn sync_narrow_footer(self: &Rc<Self>) {
        let foot_widgets = self.narrow_foot.borrow().clone();
        let Some(foot_widgets) = foot_widgets else {
            return;
        };
        if self.in_trash() {
            return;
        }
        let Ok(view) = self.view() else { return };
        let can_paste = self.host.jobs().clipboard().is_some();
        let jobs = self.host.view().ok();
        let foot = narrow::footer(&view, can_paste, jobs.as_ref());
        foot_widgets.sync(self, &foot);
    }

    /// Render the narrow layout (`< 640px`) for a folder inside `adw::NavigationView`.
    pub(super) fn render_narrow(
        self: &Rc<Self>,
        window: &adw::ApplicationWindow,
        view: &BrowserView,
        controls: &Rc<Controls>,
        anchor: Option<Anchor>,
    ) -> Result<(), String> {
        let NarrowFolderBody {
            widget: folder_widget,
            listing,
            scroll,
            selection,
            rows,
            menu,
        } = self.narrow_folder_body(view, controls)?;
        let folder_page = adw::NavigationPage::builder()
            .tag(TAG_FOLDER)
            .title(view.title.as_str())
            .child(&folder_widget)
            .build();

        let stack = self.state.borrow().narrow_stack().to_vec();
        let mut pages = vec![folder_page];
        for page in stack.into_iter().skip(1) {
            match page {
                NarrowPage::Places => {
                    pages.push(self.narrow_places_nav_page(controls, view)?);
                }
                NarrowPage::Details => {
                    pages.push(self.narrow_details_nav_page(controls, view)?);
                }
                NarrowPage::Folder => (),
            }
        }

        let nav = adw::NavigationView::new();
        nav.set_pop_on_escape(true);
        nav.replace(&pages);

        let weak = Rc::downgrade(self);
        let focus_target = listing.clone();
        nav.connect_popped(move |nav, _| {
            let Some(this) = weak.upgrade() else { return };
            let state = this.state.take();
            let (next, _) = model::step(state, Event::NarrowBack);
            this.state.replace(next);
            if nav
                .visible_page()
                .and_then(|p| p.tag())
                .is_some_and(|t| t.as_str() == TAG_FOLDER)
                && focus_target.widget().root().is_some()
            {
                focus_target.widget().grab_focus();
            }
        });
        self.narrow_nav.replace(Some(nav.downgrade()));

        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.add_css_class("alder-app");
        root.add_css_class("files");
        root.set_overflow(gtk::Overflow::Hidden);
        nav.set_vexpand(true);
        nav.set_hexpand(true);
        root.append(&nav);

        self.attach_narrow_keys(&root, controls, &listing, &selection, menu);

        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&root));
        window.set_content(Some(&overlay));

        if listing.widget().root().is_some() {
            self.viewport.replace(Some(Viewport {
                rows,
                adjustment: scroll.vadjustment().downgrade(),
                prior: anchor,
            }));
            if self.state.borrow().narrow_page() == NarrowPage::Folder {
                listing.widget().grab_focus();
            }
            if let Some(anchor) = anchor {
                rows.restore(&scroll, anchor);
            }
        } else {
            self.viewport.take();
            root.set_focusable(true);
            root.grab_focus();
        }
        let shown = self.shown.borrow().clone();
        if let Some(message) = shown {
            self.show_toast(&message);
        }
        self.sync_jobs();
        if self.host.is_sample() {
            self.jobs_ui.open_once();
        }
        Ok(())
    }

    fn attach_narrow_keys(
        self: &Rc<Self>,
        root: &gtk::Box,
        controls: &Rc<Controls>,
        listing: &Listing,
        selection: &gtk::SingleSelection,
        menu: Option<crate::grove_row::FolderMenu>,
    ) {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let this = self.clone();
        let controls = controls.clone();
        let items = listing.clone();
        let selection = selection.clone();
        keys.connect_key_pressed(move |_, key, _, mods| {
            if let Some(menu) = &menu {
                if items
                    .widget()
                    .root()
                    .and_then(|r| r.focus())
                    .is_some_and(|w| w.ancestor(gtk::Popover::static_type()).is_some())
                {
                    return glib::Propagation::Proceed;
                }
                if (key == gdk::Key::Menu
                    || (key == gdk::Key::F10 && mods.contains(gdk::ModifierType::SHIFT_MASK)))
                    && items.focused()
                    && let Some(key) = this.key_at(selection.selected())
                {
                    let focus = items.widget().focus_child();
                    menu(focus.as_ref().unwrap_or(items.widget()), &key);
                    return glib::Propagation::Stop;
                }
            }
            let Some(chord) = chord(key, mods) else {
                return glib::Propagation::Proceed;
            };
            let Some(id) = controls.resolve(&chord, items.focused()) else {
                return glib::Propagation::Proceed;
            };
            let event = controls.event_in_columns(
                &this.state.borrow(),
                id,
                items.columns(this.icons.layout),
            );
            match event {
                Some(Event::Select(keys)) => {
                    let pos = keys
                        .first()
                        .and_then(|key| this.state.borrow().position(key));
                    if let Some(pos) = pos.and_then(|p| u32::try_from(p).ok()) {
                        selection.set_selected(pos);
                        items.focus_item(pos);
                    }
                }
                Some(event) => this.dispatch(event),
                None if id.as_str() == model::controls::BOOKMARK_TOGGLE => this.toggle_bookmark(),
                None => {
                    let intent = controls.intent(&this.state.borrow(), id);
                    if let Some(intent) = intent {
                        this.file_op(intent);
                    }
                }
            }
            glib::Propagation::Stop
        });
        root.add_controller(keys);
    }

    fn narrow_folder_body(
        self: &Rc<Self>,
        view: &BrowserView,
        controls: &Rc<Controls>,
    ) -> Result<NarrowFolderBody, String> {
        let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
        page.add_css_class("alder-main");
        page.append(&self.narrow_folder_header(view, controls)?);

        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.set_vexpand(true);

        let selection = crate::listing::selection(&view.entries);
        let rows = Rows::new(Presentation::NarrowRows, selection.n_items());
        let menu = view
            .grove
            .as_ref()
            .map(|_| self.folder_menu(&content, &selection));
        let dnd = Some(self.dnd_hooks());
        let icon_size = self.icons.narrow;
        let row_menu = menu.clone();
        let factory = crate::listing::factory(move |entry| {
            let widget = narrow_row_widget(entry, icon_size);
            crate::grove_row::bind(&widget, entry, row_menu.as_ref());
            crate::dnd::bind(&widget, entry, dnd.as_ref());
            widget
        });
        let list_view = gtk::ListView::new(Some(selection.clone()), Some(factory));
        list_view.add_css_class("files-narrow-list");
        list_view.set_single_click_activate(false);
        list_view.update_property(&[gtk::accessible::Property::Label("Folder contents")]);
        let listing = Listing::Narrow(list_view.clone());

        if let (Some(chip), Some(doors)) = (&view.grove, &view.grove_home) {
            let offers = doors
                .open_in(&self.catalogue.borrow())
                .map_err(|e| e.to_string())?;
            let pick = self.door_handler(content.downgrade(), doors.clone());
            content.append(&crate::grove_row::banner(
                chip,
                doors,
                view.grove_notes.as_ref(),
                &offers,
                pick,
            ));
        }
        if let Some(project) = &view.project {
            let this = self.clone();
            let folder = view.path.clone();
            let request = self.state.borrow().request();
            let shown = project.apps.clone();
            let source = content.downgrade();
            let row =
                crate::project_row::row(view.title.as_str(), view.now, project, move |action| {
                    if source.upgrade().is_none_or(|widget| !widget.is_mapped())
                        || this.state.borrow().request() != request
                    {
                        return;
                    }
                    let Some(live) = this.source.live() else {
                        this.toast(
                            "Sample folders cannot be opened in another app.",
                            alder_view::Tone::Neutral,
                        );
                        return;
                    };
                    let Some(app) = shown.get(action) else { return };
                    let token = alder_ui::activation_token();
                    this.handoff(None, |cancelled| {
                        crate::projects::handoff(
                            live.home.clone(),
                            folder.clone(),
                            token,
                            crate::projects::Choice {
                                action: action.clone(),
                                app: app.clone(),
                                cancelled,
                            },
                        )
                    });
                });
            content.append(&row);
        }

        let scroll = gtk::ScrolledWindow::builder()
            .vexpand(true)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(listing.widget())
            .build();
        match &view.load {
            model::Load::Failed(error) => {
                let failure = alder_view::EmptyState {
                    icon: IconName::new("folder").map_err(|e| e.to_string())?,
                    title: Text::new("Cannot open this folder"),
                    body: Some(Text::new(error.to_string())),
                    actions: Vec::new(),
                };
                let reason = widgets::empty_state(&failure, |_| {});
                reason.set_vexpand(true);
                content.append(&reason);
            }
            model::Load::Loading(_) if view.entries.is_empty() => {
                let busy = gtk::Spinner::new();
                busy.set_vexpand(true);
                busy.set_valign(gtk::Align::Center);
                busy.start();
                content.append(&busy);
            }
            model::Load::IdExhausted => return Err("no listing request id available".into()),
            model::Load::Idle if view.empty.is_some() => {
                if let Some(empty) = &view.empty {
                    let this = self.clone();
                    let widget = widgets::empty_state(empty, move |id| {
                        if let Some(make) = Make::of_command(id.as_str()) {
                            this.file_op(Intent::New(make));
                        }
                    });
                    if let Some(reason) = &view.make_reason {
                        explain_disabled(&widget, reason.as_str());
                    }
                    widget.set_vexpand(true);
                    content.append(&widget);
                }
            }
            model::Load::Idle | model::Load::Loading(_) => {
                content.append(&scroll);
            }
        }
        self.background_menu(&content, view.make_reason.is_none());

        let (foot_bar, foot_widgets) = self.narrow_footer(view);
        self.narrow_foot.replace(Some(foot_widgets.clone()));
        self.status.take();

        let select = self.clone();
        let source = list_view.downgrade();
        selection.connect_selected_notify(move |s| {
            if source.upgrade().is_none_or(|widget| !widget.is_mapped()) {
                return;
            }
            let keys = select.key_at(s.selected()).into_iter().collect();
            select.dispatch(Event::Select(keys));
            select.sync_narrow_footer();
        });

        let activate = self.clone();
        list_view.connect_activate(move |list, pos| {
            if list.is_mapped()
                && let Some(key) = activate.key_at(pos)
            {
                activate.dispatch(Event::Activate(key));
            }
        });

        page.append(&content);
        page.append(&foot_bar);
        Ok(NarrowFolderBody {
            widget: page.upcast(),
            listing,
            scroll,
            selection,
            rows,
            menu,
        })
    }

    fn narrow_folder_header(
        self: &Rc<Self>,
        view: &BrowserView,
        controls: &Rc<Controls>,
    ) -> Result<gtk::Widget, String> {
        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        bar.add_css_class("files-narrow-head");

        // Leading: sidebar button opens the full-width Places page.
        let places_btn = tool_button("panel-left", "Show places", true);
        let open_places = self.clone();
        places_btn.connect_clicked(move |_| open_places.narrow_open_page(NarrowPage::Places));
        bar.append(&places_btn);

        // Center: collapsed current folder name with parent-folder menu.
        let crumbs = narrow::parent_crumbs(view).map_err(|e| e.to_string())?;
        let center = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        center.set_hexpand(true);
        center.set_halign(gtk::Align::Center);
        center.set_valign(gtk::Align::Center);

        if !crumbs.is_empty() || view.can_go_up {
            let menu_btn = gtk::MenuButton::new();
            menu_btn.set_has_frame(false);
            menu_btn.add_css_class("files-narrow-title");
            menu_btn.update_property(&[gtk::accessible::Property::Label(&format!(
                "{}, parent folders",
                view.title.as_str()
            ))]);
            let inner = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            inner.set_valign(gtk::Align::Center);
            if let Some(chip) = &view.grove {
                inner.append(&widgets::chip(chip));
            }
            let label = gtk::Label::new(Some(view.title.as_str()));
            label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            inner.append(&label);
            if let Ok(chev_name) = IconName::new("chevron-down") {
                let chev = widgets::icon(&chev_name);
                chev.add_css_class("files-narrow-title-chevron");
                inner.append(&chev);
            }
            menu_btn.set_child(Some(&inner));

            let popover = gtk::Popover::new();
            let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
            list.add_css_class("files-narrow-menu");
            list.append(&menu_heading("Parent folders"));
            if crumbs.is_empty() {
                let this = self.clone();
                let pop = popover.clone();
                list.append(&menu_item("Parent folder", true, false, move || {
                    pop.popdown();
                    this.dispatch(Event::Up);
                }));
            } else {
                for crumb in &crumbs {
                    let this = self.clone();
                    let pop = popover.clone();
                    let target = crumb.path.clone();
                    list.append(&menu_item(crumb.title.as_str(), true, false, move || {
                        pop.popdown();
                        this.dispatch(Event::GoTo(target.clone()));
                    }));
                }
            }
            popover.set_child(Some(&list));
            menu_btn.set_popover(Some(&popover));
            center.append(&menu_btn);
        } else {
            let label = gtk::Label::new(Some(view.title.as_str()));
            label.add_css_class("files-narrow-title");
            label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            center.append(&label);
        }
        bar.append(&center);

        // Trailing: live job ring, search, details, main menu, window controls.
        let ring = self.jobs_ui.widget();
        let was_open = self.jobs_ui.is_open();
        if ring.parent().is_some() {
            ring.unparent();
        }
        bar.append(ring);
        if was_open {
            ring.popup();
        }

        let search_btn = tool_button("search", "Search", false);
        bar.append(&search_btn);

        let details_btn = tool_button("panel-right", "Details", true);
        let open_details = self.clone();
        details_btn.connect_clicked(move |_| open_details.narrow_open_page(NarrowPage::Details));
        bar.append(&details_btn);

        bar.append(&self.narrow_menu_button(controls, view));
        bar.append(&header_rule());
        let window = self.window.clone();
        bar.append(&widgets::window_buttons(move |action| {
            perform_window_action(&window, action);
        }));

        let handle = gtk::WindowHandle::new();
        handle.set_child(Some(&bar));
        Ok(handle.upcast())
    }

    fn narrow_subpage_header(
        self: &Rc<Self>,
        title: &str,
        show_app_icon: bool,
        show_search: bool,
        controls: &Rc<Controls>,
        view: &BrowserView,
    ) -> gtk::Widget {
        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        bar.add_css_class("files-narrow-head");

        let back_btn = tool_button("chevron-left", "Back to folder", true);
        let pop = self.clone();
        back_btn.connect_clicked(move |_| pop.narrow_pop());
        bar.append(&back_btn);

        if show_app_icon && let Ok(name) = AppIconName::new("dev.alderlinux.Files") {
            let app_icon = widgets::app_icon(&name);
            app_icon.add_css_class("files-narrow-app-icon");
            bar.append(&app_icon);
        }

        let heading = gtk::Label::new(Some(title));
        heading.add_css_class("files-narrow-title");
        heading.set_hexpand(true);
        heading.set_halign(gtk::Align::Center);
        heading.set_ellipsize(gtk::pango::EllipsizeMode::End);
        bar.append(&heading);

        if show_search {
            bar.append(&tool_button("search", "Search", false));
        }
        bar.append(&self.narrow_menu_button(controls, view));
        bar.append(&header_rule());
        let window = self.window.clone();
        bar.append(&widgets::window_buttons(move |action| {
            perform_window_action(&window, action);
        }));

        let handle = gtk::WindowHandle::new();
        handle.set_child(Some(&bar));
        handle.upcast()
    }

    fn narrow_footer(self: &Rc<Self>, view: &BrowserView) -> (gtk::Box, Rc<NarrowFootWidgets>) {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        row.add_css_class("files-narrow-foot");

        let summary = gtk::Label::new(None);
        summary.set_xalign(0.0);
        summary.set_hexpand(true);
        summary.set_ellipsize(gtk::pango::EllipsizeMode::End);
        row.append(&summary);

        let action_slot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        action_slot.set_valign(gtk::Align::Center);
        row.append(&action_slot);

        let widgets = Rc::new(NarrowFootWidgets {
            summary,
            action_slot,
        });
        let can_paste = self.host.jobs().clipboard().is_some();
        let jobs = self.host.view().ok();
        let model_foot = narrow::footer(view, can_paste, jobs.as_ref());
        widgets.sync(self, &model_foot);
        (row, widgets)
    }

    fn narrow_places_nav_page(
        self: &Rc<Self>,
        controls: &Rc<Controls>,
        view: &BrowserView,
    ) -> Result<adw::NavigationPage, String> {
        let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
        page.add_css_class("alder-main");
        page.add_css_class("files-narrow-places");
        page.append(&self.narrow_subpage_header("Files", true, true, controls, view));

        // Rebuild places sidebar without the brand row ("Files" is in the page header).
        let unbranded = Sidebar::new(
            controls.places.label().clone(),
            None,
            controls.places.sections().to_vec(),
            controls.places.selected().cloned(),
        )
        .map_err(|e| e.to_string())?;

        let this = self.clone();
        let actions = controls.clone();
        let menu = self.clone();
        let (ejector, ejects) = (self.clone(), controls.clone());
        let places = widgets::sidebar_with_menu(
            &unbranded,
            move |id| {
                if let Some(event) = actions.place(id) {
                    let same_folder = matches!(&event, Event::GoTo(target) if this.state.borrow().current() == Some(target));
                    this.dispatch(event);
                    if same_folder {
                        this.narrow_pop();
                    }
                }
            },
            move |action| {
                if let Some(id) = ejects.eject(action) {
                    ejector.eject(id);
                }
            },
            move |id, anchor| menu.bookmark_menu(id, anchor),
        );
        places.set_hexpand(true);
        let scroll = gtk::ScrolledWindow::builder()
            .vexpand(true)
            .hexpand(true)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&places)
            .build();
        page.append(&scroll);

        let trash_this = self.clone();
        let trash_row = widgets::sidebar(
            &controls.foot,
            move |id| {
                if Controls::is_trash(id) {
                    if trash_this.in_trash() {
                        trash_this.narrow_pop();
                    } else {
                        trash_this.dispatch(Event::NarrowNavigate(NarrowPage::Folder));
                        trash_this.open_trash();
                    }
                }
            },
            |_| {},
        );
        trash_row.set_hexpand(true);
        page.append(&trash_row);

        Ok(adw::NavigationPage::builder()
            .tag(TAG_PLACES)
            .title("Files")
            .child(&page)
            .build())
    }

    fn narrow_details_nav_page(
        self: &Rc<Self>,
        controls: &Rc<Controls>,
        view: &BrowserView,
    ) -> Result<adw::NavigationPage, String> {
        let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
        page.add_css_class("alder-main");
        page.append(&self.narrow_subpage_header("Details", false, false, controls, view));

        let bookmarked = self.bookmarked_here();
        let info = {
            let state = self.state.borrow();
            narrow::details(&state, view, bookmarked).map_err(|e| e.to_string())?
        };

        let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
        body.add_css_class("files-narrow-details");

        // Identity header.
        let head = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        head.add_css_class("files-details-head");
        let icon = widgets::icon(&info.icon);
        icon.set_pixel_size(self.icons.narrow);
        icon.set_valign(gtk::Align::Center);
        head.append(&icon);

        let titles = gtk::Box::new(gtk::Orientation::Vertical, 0);
        titles.add_css_class("files-narrow-row-text");
        titles.set_hexpand(true);
        let title = gtk::Label::new(Some(info.title.as_str()));
        title.add_css_class("files-details-title");
        title.set_xalign(0.0);
        title.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        titles.append(&title);
        let sub = gtk::Label::new(Some(info.subtitle.as_str()));
        sub.add_css_class("files-details-sub");
        sub.set_xalign(0.0);
        sub.set_ellipsize(gtk::pango::EllipsizeMode::End);
        titles.append(&sub);
        head.append(&titles);
        body.append(&head);

        // Metadata facts card.
        let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
        card.add_css_class("files-details-card");
        for (idx, fact) in info.facts.iter().enumerate() {
            if idx > 0 {
                card.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
            }
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            row.add_css_class("files-details-row");
            let k = gtk::Label::new(Some(fact.label.as_str()));
            k.add_css_class("files-details-key");
            k.set_xalign(0.0);
            k.set_hexpand(true);
            row.append(&k);
            let v = gtk::Label::new(Some(fact.value.as_str()));
            v.add_css_class("files-details-val");
            v.set_xalign(1.0);
            v.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
            row.append(&v);
            card.append(&row);
        }
        body.append(&card);

        // Selection or folder actions reachable directly on the Details page.
        let actions = gtk::Box::new(gtk::Orientation::Vertical, 0);
        actions.add_css_class("files-details-card");
        actions.add_css_class("files-details-actions");

        if info.selection_count == 1 {
            let this = self.clone();
            actions.append(&menu_item("Open", true, true, move || {
                let key = this.state.borrow().selection().first().cloned();
                if let Some(key) = key {
                    this.dispatch(Event::Activate(key));
                }
            }));
            if info.selected_is_folder {
                let this = self.clone();
                let ctrl = controls.clone();
                actions.append(&menu_item("Open in new tab", true, false, move || {
                    if let Some(ev) = this.command(&ctrl, "tab.folder") {
                        this.dispatch(ev);
                    }
                }));
            }
        }
        if info.selection_count >= 1 {
            for (label, cmd_name) in [
                ("Copy", "copy"),
                ("Cut", "cut"),
                ("Rename…", "rename"),
                ("Move to Trash", "trash"),
                ("Delete permanently…", "delete"),
            ] {
                let enabled = info.selection_count == 1 || cmd_name != "rename";
                let this = self.clone();
                let ctrl = controls.clone();
                actions.append(&menu_item(label, enabled, false, move || {
                    if let Ok(id) = CommandId::new(cmd_name) {
                        let intent = ctrl.intent(&this.state.borrow(), &id);
                        if let Some(intent) = intent {
                            this.file_op(intent);
                        }
                    }
                }));
            }
        } else {
            let can_make = self.state.borrow().can_make_here();
            for make in [Make::Folder, Make::Document] {
                let this = self.clone();
                actions.append(&menu_item(make.title(), can_make, false, move || {
                    this.file_op(Intent::New(make));
                }));
            }
            let can_paste = self.host.jobs().clipboard().is_some();
            let this = self.clone();
            actions.append(&menu_item("Paste", can_paste, false, move || {
                this.file_op(Intent::Paste);
            }));
            let bm_label = if bookmarked {
                "Remove from Bookmarks"
            } else {
                "Add to Bookmarks"
            };
            let this = self.clone();
            actions.append(&menu_item(bm_label, true, false, move || {
                this.toggle_bookmark();
            }));
        }
        body.append(&actions);

        let scroll = gtk::ScrolledWindow::builder()
            .vexpand(true)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&body)
            .build();
        page.append(&scroll);

        Ok(adw::NavigationPage::builder()
            .tag(TAG_DETAILS)
            .title("Details")
            .child(&page)
            .build())
    }

    fn narrow_menu_button(
        self: &Rc<Self>,
        controls: &Rc<Controls>,
        view: &BrowserView,
    ) -> gtk::MenuButton {
        let button = gtk::MenuButton::new();
        button.set_has_frame(false);
        button.add_css_class("alder-tool");
        button.set_valign(gtk::Align::Center);
        if let Ok(icon) = IconName::new("menu") {
            button.set_child(Some(&widgets::icon(&icon)));
        }
        button.set_tooltip_text(Some("Main menu"));
        button.update_property(&[gtk::accessible::Property::Label("Main menu")]);

        let popover = gtk::Popover::new();
        let this = self.clone();
        let ctrl = controls.clone();
        let fallback_view = view.clone();
        popover.connect_show(move |pop| {
            let live_view = this.view().ok();
            let current_view = live_view.as_deref().unwrap_or(&fallback_view);
            let box_menu = this.build_narrow_menu(&ctrl, current_view, pop);
            let scroll = gtk::ScrolledWindow::builder()
                .hscrollbar_policy(gtk::PolicyType::Never)
                .propagate_natural_width(true)
                .propagate_natural_height(true)
                .child(&box_menu)
                .build();
            pop.set_child(Some(&scroll));
        });
        button.set_popover(Some(&popover));
        button
    }

    fn build_narrow_menu(
        self: &Rc<Self>,
        controls: &Rc<Controls>,
        view: &BrowserView,
        popover: &gtk::Popover,
    ) -> gtk::Box {
        let menu = gtk::Box::new(gtk::Orientation::Vertical, 0);
        menu.add_css_class("files-narrow-menu");

        // 1. Tabs switcher (every open tab + close button + New tab).
        let tabs = narrow::tab_switcher(view);
        menu.append(&menu_heading(&format!("Tabs ({})", tabs.len())));
        for tab in &tabs {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            let this = self.clone();
            let pop = popover.clone();
            let id = tab.id;
            let focus_btn = menu_item(tab.title.as_str(), true, tab.active, move || {
                pop.popdown();
                this.dispatch(Event::FocusTab(id));
            });
            focus_btn.set_hexpand(true);
            focus_btn.set_tooltip_text(Some(&tab.path.to_string()));
            row.append(&focus_btn);

            let close_btn = tool_button("x", &format!("Close tab {}", tab.title.as_str()), true);
            let close_this = self.clone();
            let close_pop = popover.clone();
            close_btn.connect_clicked(move |_| {
                close_pop.popdown();
                close_this.dispatch(Event::CloseTab(id));
            });
            row.append(&close_btn);
            menu.append(&row);
        }
        {
            let this = self.clone();
            let ctrl = controls.clone();
            let pop = popover.clone();
            menu.append(&menu_item("New tab", true, false, move || {
                pop.popdown();
                if let Some(ev) = this.command(&ctrl, "tab.new") {
                    this.dispatch(ev);
                }
            }));
        }

        menu.append(&gtk::Separator::new(gtk::Orientation::Horizontal));

        // 2. Navigation (Back, Forward, Parent folder, Places, Details).
        menu.append(&menu_heading("Navigate"));
        for (label, cmd_name, enabled) in [
            ("Back", "back", view.can_go_back),
            ("Forward", "forward", view.can_go_forward),
            ("Parent folder", "up", view.can_go_up),
        ] {
            let this = self.clone();
            let ctrl = controls.clone();
            let pop = popover.clone();
            menu.append(&menu_item(label, enabled, false, move || {
                pop.popdown();
                if let Some(ev) = this.command(&ctrl, cmd_name) {
                    this.dispatch(ev);
                }
            }));
        }
        {
            let this = self.clone();
            let pop = popover.clone();
            menu.append(&menu_item("Places", true, false, move || {
                pop.popdown();
                this.narrow_open_page(NarrowPage::Places);
            }));
        }
        {
            let this = self.clone();
            let pop = popover.clone();
            let in_trash = self.in_trash();
            menu.append(&menu_item("Details", !in_trash, false, move || {
                pop.popdown();
                this.narrow_open_page(NarrowPage::Details);
            }));
        }

        menu.append(&gtk::Separator::new(gtk::Orientation::Horizontal));

        // 3. Sort & remembered wide view preference.
        menu.append(&menu_heading("Sort & view"));
        for (label, cmd_name, field) in [
            ("Sort by Name", "sort.name", SortField::Name),
            ("Sort by Size", "sort.size", SortField::Size),
            ("Sort by Modified", "sort.modified", SortField::Modified),
        ] {
            let active = view.sort.field == field;
            let text = if active {
                let arrow = if view.sort.descending { "↓" } else { "↑" };
                format!("{label} {arrow}")
            } else {
                label.to_owned()
            };
            let this = self.clone();
            let ctrl = controls.clone();
            let pop = popover.clone();
            menu.append(&menu_item(&text, !self.in_trash(), active, move || {
                pop.popdown();
                if let Some(ev) = this.command(&ctrl, cmd_name) {
                    this.redraw(ev, None);
                }
            }));
        }
        for (label, mode) in [
            ("Wide view: Grid", ViewMode::Grid),
            ("Wide view: List", ViewMode::List),
        ] {
            let active = view.mode == mode;
            let this = self.clone();
            let pop = popover.clone();
            menu.append(&menu_item(label, !self.in_trash(), active, move || {
                pop.popdown();
                this.redraw(Event::ViewChanged(mode), this.anchor());
            }));
        }

        menu.append(&gtk::Separator::new(gtk::Orientation::Horizontal));

        // 4. Folder & selection actions (every wide-mode action stays reachable).
        menu.append(&menu_heading("Actions"));
        if self.in_trash() {
            let has_selection = self
                .trash
                .borrow()
                .as_ref()
                .is_some_and(|p| !p.selection().is_empty());
            let empty_trash = self.trash.borrow().as_ref().is_none_or(TrashPage::is_empty);
            let this = self.clone();
            let pop = popover.clone();
            menu.append(&menu_item("Restore", has_selection, false, move || {
                pop.popdown();
                this.restore_selected();
            }));
            let this = self.clone();
            let pop = popover.clone();
            menu.append(&menu_item(
                "Delete permanently…",
                has_selection,
                false,
                move || {
                    pop.popdown();
                    let ask = this.trash.borrow().as_ref().and_then(TrashPage::ask_purge);
                    if let Some(ask) = ask {
                        this.ask_purge(ask);
                    }
                },
            ));
            let this = self.clone();
            let pop = popover.clone();
            menu.append(&menu_item(
                "Empty Trash…",
                !empty_trash,
                false,
                move || {
                    pop.popdown();
                    let ask = this.trash.borrow().as_ref().and_then(TrashPage::ask_empty);
                    if let Some(ask) = ask {
                        this.ask_purge(ask);
                    }
                },
            ));
            return menu;
        }

        let can_make = self.state.borrow().can_make_here();
        for make in [Make::Folder, Make::Document] {
            let this = self.clone();
            let pop = popover.clone();
            let btn = menu_item(make.title(), can_make, false, move || {
                pop.popdown();
                this.file_op(Intent::New(make));
            });
            if !can_make && let Some(reason) = &view.make_reason {
                btn.set_tooltip_text(Some(reason.as_str()));
            }
            menu.append(&btn);
        }

        let can_paste = self.host.jobs().clipboard().is_some();
        let selection_len = self.state.borrow().selection().len();
        {
            let this = self.clone();
            let pop = popover.clone();
            menu.append(&menu_item("Paste", can_paste, false, move || {
                pop.popdown();
                this.file_op(Intent::Paste);
            }));
        }
        for (label, cmd_name, enabled) in [
            ("Copy", "copy", selection_len >= 1),
            ("Cut", "cut", selection_len >= 1),
            ("Rename…", "rename", selection_len == 1),
            ("Move to Trash", "trash", selection_len >= 1),
            ("Delete permanently…", "delete", selection_len >= 1),
        ] {
            let this = self.clone();
            let ctrl = controls.clone();
            let pop = popover.clone();
            menu.append(&menu_item(label, enabled, false, move || {
                pop.popdown();
                if let Ok(id) = CommandId::new(cmd_name) {
                    let intent = ctrl.intent(&this.state.borrow(), &id);
                    if let Some(intent) = intent {
                        this.file_op(intent);
                    }
                }
            }));
        }
        {
            let marked = self.bookmarked_here();
            let label = if marked {
                "Remove from Bookmarks"
            } else {
                "Add to Bookmarks"
            };
            let this = self.clone();
            let pop = popover.clone();
            menu.append(&menu_item(label, true, false, move || {
                pop.popdown();
                this.toggle_bookmark();
            }));
        }
        menu
    }

    /// Narrow rendering of the Trash page inside `adw::NavigationView`.
    pub(super) fn render_narrow_trash(
        self: &Rc<Self>,
        window: &adw::ApplicationWindow,
        controls: &Rc<Controls>,
    ) -> Result<(), String> {
        let trash_page = self.trash.borrow().clone().ok_or("no Trash page")?;
        let trash_view = trash_page.view().map_err(|e| e.to_string())?;
        let browser_view = self.view()?;

        let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
        page.add_css_class("alder-main");

        // Header: Places button on left, Trash title centered, menu + window controls on right.
        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        bar.add_css_class("files-narrow-head");
        let places_btn = tool_button("panel-left", "Show places", true);
        let open_places = self.clone();
        places_btn.connect_clicked(move |_| open_places.narrow_open_page(NarrowPage::Places));
        bar.append(&places_btn);
        let heading = gtk::Label::new(Some("Trash"));
        heading.add_css_class("files-narrow-title");
        heading.set_hexpand(true);
        heading.set_halign(gtk::Align::Center);
        bar.append(&heading);
        bar.append(&self.narrow_menu_button(controls, &browser_view));
        bar.append(&header_rule());
        let win_ref = self.window.clone();
        bar.append(&widgets::window_buttons(move |action| {
            perform_window_action(&win_ref, action);
        }));
        let handle = gtk::WindowHandle::new();
        handle.set_child(Some(&bar));
        page.append(&handle);

        let this = self.clone();
        let band = widgets::banner(&trash_view.band, move |id| {
            if id.as_str() == trash::EMPTY {
                let ask = this.trash.borrow().as_ref().and_then(TrashPage::ask_empty);
                if let Some(ask) = ask {
                    this.ask_purge(ask);
                }
            }
        });
        band.add_css_class("files-trash-band");
        band.set_vexpand(false);
        page.append(&band);

        // Two-line Trash list.
        let store = gio::ListStore::new::<glib::BoxedAnyObject>();
        for row in &trash_view.rows {
            store.append(&glib::BoxedAnyObject::new(row.clone()));
        }
        let selection = gtk::MultiSelection::new(Some(store));
        for (pos, row) in trash_view.rows.iter().enumerate() {
            if row.selected
                && let Ok(pos) = u32::try_from(pos)
            {
                selection.select_item(pos, false);
            }
        }
        let icon_size = self.icons.narrow;
        let factory = gtk::SignalListItemFactory::new();
        factory.connect_bind(move |_, obj| {
            let Some(item) = obj.downcast_ref::<gtk::ListItem>() else {
                return;
            };
            let Some(value) = item.item().and_downcast::<glib::BoxedAnyObject>() else {
                return;
            };
            let Ok(row) = value.try_borrow::<trash::RowView>() else {
                return;
            };
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            line.set_valign(gtk::Align::Center);
            let icon = match row.kind {
                EntryKind::Folder => {
                    let img = gtk::Image::from_icon_name("folder");
                    img.set_pixel_size(icon_size);
                    img
                }
                EntryKind::File | EntryKind::Link => crate::file_art::row(row.name.as_str()),
            };
            icon.set_valign(gtk::Align::Center);
            line.append(&icon);
            let text = gtk::Box::new(gtk::Orientation::Vertical, 0);
            text.add_css_class("files-narrow-row-text");
            text.set_hexpand(true);
            let name = gtk::Label::new(Some(row.name.as_str()));
            name.add_css_class("files-narrow-name");
            name.set_xalign(0.0);
            name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
            text.append(&name);
            let sub_text = format!("{} · {} · {}", row.from.as_str(), row.deleted, row.size);
            let sub = gtk::Label::new(Some(&sub_text));
            sub.add_css_class("files-narrow-sub");
            sub.set_xalign(0.0);
            sub.set_ellipsize(gtk::pango::EllipsizeMode::End);
            text.append(&sub);
            line.append(&text);
            line.update_property(&[gtk::accessible::Property::Label(row.label.as_str())]);
            item.set_child(Some(&line));
        });
        let list = gtk::ListView::new(Some(selection.clone()), Some(factory));
        list.add_css_class("files-narrow-list");
        list.update_property(&[gtk::accessible::Property::Label("Items in the Trash")]);

        if trash_page.is_empty() {
            let empty = alder_view::EmptyState {
                icon: IconName::new("trash-2").map_err(|e| e.to_string())?,
                title: Text::new("The Trash is empty"),
                body: Some(Text::new(
                    "What you delete waits here for 30 days before it goes for good.",
                )),
                actions: Vec::new(),
            };
            let empty = widgets::empty_state(&empty, |_| {});
            empty.set_vexpand(true);
            page.append(&empty);
        } else {
            let scroll = gtk::ScrolledWindow::builder()
                .vexpand(true)
                .hscrollbar_policy(gtk::PolicyType::Never)
                .child(&list)
                .build();
            page.append(&scroll);
        }

        // Compact Trash footer: count + one primary Restore button.
        let foot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        foot.add_css_class("files-narrow-foot");
        let summary = gtk::Label::new(Some(&format!(
            "{}, {}",
            trash_view.foot.lead.as_str(),
            trash_view.foot.size.as_str()
        )));
        summary.set_xalign(0.0);
        summary.set_hexpand(true);
        summary.set_ellipsize(gtk::pango::EllipsizeMode::End);
        foot.append(&summary);

        let restore_this = self.clone();
        let on_restore: Rc<dyn Fn(&ActionId)> = Rc::new(move |_| {
            restore_this.restore_selected();
        });
        let restore_btn = widgets::button(&trash_view.restore, true, &on_restore);
        restore_btn.set_visible(trash_view.has_selection);
        foot.append(&restore_btn);
        page.append(&foot);

        let sel_this = self.clone();
        let sel_src = list.downgrade();
        let sel_summary = summary.clone();
        let sel_btn = restore_btn.clone();
        selection.connect_selection_changed(move |selection, _, _| {
            if sel_src.upgrade().is_none_or(|w| !w.is_mapped()) {
                return;
            }
            let ids: Vec<alder_fileops::TrashId> = {
                let mut state = sel_this.trash.borrow_mut();
                let Some(page) = state.as_mut() else { return };
                let chosen = (0..selection.n_items())
                    .filter(|i| selection.is_selected(*i))
                    .filter_map(|i| page.items().get(usize::try_from(i).ok()?).map(|t| t.id))
                    .collect::<Vec<_>>();
                page.select(chosen.iter().copied());
                chosen
            };
            let again = sel_this.trash.borrow().as_ref().and_then(|p| p.view().ok());
            if let Some(again) = again {
                sel_summary.set_label(&format!(
                    "{}, {}",
                    again.foot.lead.as_str(),
                    again.foot.size.as_str()
                ));
                sel_btn.set_visible(!ids.is_empty());
            }
        });

        let trash_nav_page = adw::NavigationPage::builder()
            .tag(TAG_FOLDER)
            .title("Trash")
            .child(&page)
            .build();
        let mut pages = vec![trash_nav_page];
        if self.state.borrow().narrow_page() == NarrowPage::Places {
            pages.push(self.narrow_places_nav_page(controls, &browser_view)?);
        }

        let nav = adw::NavigationView::new();
        nav.set_pop_on_escape(true);
        nav.replace(&pages);
        let weak = Rc::downgrade(self);
        nav.connect_popped(move |_, _| {
            if let Some(this) = weak.upgrade() {
                let state = this.state.take();
                let (next, _) = model::step(state, Event::NarrowBack);
                this.state.replace(next);
            }
        });
        self.narrow_nav.replace(Some(nav.downgrade()));
        self.narrow_foot.take();

        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.add_css_class("alder-app");
        root.add_css_class("files");
        root.set_overflow(gtk::Overflow::Hidden);
        nav.set_vexpand(true);
        nav.set_hexpand(true);
        root.append(&nav);

        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&root));
        window.set_content(Some(&overlay));
        self.viewport.take();
        list.grab_focus();
        let shown = self.shown.borrow().clone();
        if let Some(message) = shown {
            self.show_toast(&message);
        }
        self.sync_jobs();
        Ok(())
    }
}

#[cfg(all(test, feature = "fixture"))]
mod tests {
    use super::*;
    use crate::browser::Source;
    use crate::jobs::Host;

    fn pump(timeout: std::time::Duration, mut done: impl FnMut() -> bool) -> bool {
        let start = std::time::Instant::now();
        let ctx = glib::MainContext::default();
        while start.elapsed() < timeout {
            for _ in 0..32 {
                if !ctx.iteration(false) {
                    break;
                }
            }
            if done() {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        done()
    }

    #[test]
    #[ignore = "requires a disposable GTK display"]
    fn narrow_breakpoint_switches_pages_and_restores_wide_grid_without_losing_state()
    -> Result<(), Box<dyn std::error::Error>> {
        use std::time::Duration;

        adw::init()?;
        let style = crate::style::Style::load()?;
        let (state, tree) = model::fixtures::narrow()?;
        let app = adw::Application::builder()
            .application_id("dev.alderlinux.Files.NarrowTest")
            .flags(adw::gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.register(adw::gio::Cancellable::NONE)?;
        let window = adw::ApplicationWindow::builder()
            .default_width(600)
            .default_height(780)
            .build();
        window.set_size_request(style.min_width, style.min_height);
        let browser = Browser::new(
            window.downgrade(),
            state,
            Source::Sample {
                tree: Rc::new(tree),
                service: model::fixtures::groves(),
                launcher: alder_apps::open::FakeLauncher::new(),
            },
            style.icons,
            Host::new(&app),
        );
        browser.attach_breakpoint(&window, style.narrow_breakpoint);
        browser.render(&window, None)?;
        window.present();

        assert!(
            pump(Duration::from_secs(5), || {
                browser.state.borrow().layout() == LayoutMode::Narrow
                    && browser.narrow_nav.borrow().is_some()
            }),
            "600px window did not apply narrow breakpoint"
        );
        assert_eq!(
            browser.state.borrow().presentation(),
            Presentation::NarrowRows
        );
        assert_eq!(browser.state.borrow().wide_mode(), ViewMode::Grid);

        // Push Places, then pop back to Folder.
        browser.narrow_open_page(NarrowPage::Places);
        assert_eq!(browser.state.borrow().narrow_page(), NarrowPage::Places);
        browser.narrow_pop();
        assert!(
            pump(Duration::from_secs(3), || {
                browser.state.borrow().narrow_page() == NarrowPage::Folder
            }),
            "popping Places did not return to Folder"
        );

        // Push Details, then pop back to Folder.
        browser.narrow_open_page(NarrowPage::Details);
        assert_eq!(browser.state.borrow().narrow_page(), NarrowPage::Details);
        browser.narrow_pop();
        assert!(
            pump(Duration::from_secs(3), || {
                browser.state.borrow().narrow_page() == NarrowPage::Folder
            }),
            "popping Details did not return to Folder"
        );

        // Transition back to wide (>= 640px) preserves folder, selection, and Grid mode.
        browser.on_breakpoint_changed(LayoutMode::Wide);
        assert!(
            pump(Duration::from_secs(3), || {
                browser.state.borrow().layout() == LayoutMode::Wide
                    && browser.narrow_nav.borrow().is_none()
            }),
            "unapplying narrow breakpoint did not restore wide layout"
        );
        assert_eq!(browser.state.borrow().presentation(), Presentation::Grid);
        assert_eq!(
            browser
                .state
                .borrow()
                .current()
                .map(ToString::to_string)
                .as_deref(),
            Some("/home/test/Pictures")
        );
        let selected: Vec<String> = browser
            .state
            .borrow()
            .selection()
            .iter()
            .map(|k| k.name.to_string())
            .collect();
        assert_eq!(selected, ["IMG_4791.HEIC"]);

        window.close();
        Ok(())
    }
}
