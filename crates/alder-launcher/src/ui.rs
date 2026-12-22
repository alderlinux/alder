//! The launcher's widgets: a full-screen layer surface holding either the centred panel or the
//! grid. It maps `alder_shell_model::launcher`'s answers to widgets and keys to model calls.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use alder_apps::open::{Launch, Launcher as LaunchPort, Step, plan, run};
use alder_kwin::{Event, KwinWindows};
use alder_shell_model::launcher::{
    self, Category, Entry, Filter, GridApp, GridStep, Group, GroveChip, Kind, Selection, Surface,
    grid, name_lines, search,
};
use alder_shell_model::{Desktops, WindowList};
use alder_view::{Chip, Monogram, Text};
use groves_client::GroveClient;
use groves_core::location::Roots;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use gtk4 as gtk;
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

use crate::groves::{self, GroveRows, Loader};
use crate::sources::{self, Apps};

/// Everything that changes while the launcher is used.
struct State {
    surface: Surface,
    filter: Filter,
    category: Category,
    selected: Selection,
    apps: Apps,
    groves: Loader,
    files: Vec<Entry>,
    /// The desktop's recent files (`launcher.recents`), for the start page.
    recent: Vec<Entry>,
    recents_on: bool,
    list: WindowList,
    desktops: Desktops,
    kwin: Option<KwinWindows>,
    /// The entries on screen in order, for the arrow keys and Enter.
    flat: Vec<Entry>,
    grid: Vec<GridApp>,
    /// The tile the arrow keys are on in the grid.
    grid_at: Selection,
    /// The pinned apps, from `desk.toml` (or `$ALDER_PINS`, for tests and fixtures only).
    pins: Vec<String>,
}

pub struct Launcher {
    window: gtk::Window,
    pages: gtk::Stack,
    entry: gtk::Entry,
    chips: gtk::Box,
    results: gtk::Box,
    grid_entry: gtk::Entry,
    categories: gtk::Box,
    flow: gtk::FlowBox,
    /// The size of a grid tile's icon (`shell.grid-icon`).
    grid_icon: i32,
    mode: gio::SimpleAction,
    st: RefCell<State>,
    /// Keeps the launcher following `desk.toml` for as long as it runs.
    following: RefCell<Option<alder_config_gio::Followed>>,
}

fn chip(label: &str, on: bool) -> gtk::Button {
    let b = gtk::Button::with_label(label);
    b.add_css_class("chip");
    b.set_focusable(false);
    if on {
        b.add_css_class("on");
    }
    b
}

/// The desktop-file id of the app a window result belongs to.
fn window_app(e: &Entry) -> String {
    e.keywords
        .get(1)
        .map(|a| format!("{a}.desktop"))
        .unwrap_or_default()
}

/// A filter chip: its icon, then its label.
fn filter_chip(f: Filter, on: bool) -> gtk::Button {
    let b = chip("", on);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    if let Some(name) = f.icon() {
        row.append(&sized(alder_ui::widgets::icon(&name), 13));
    }
    row.append(&gtk::Label::new(Some(f.label())));
    b.set_child(Some(&row));
    b
}

/// A glyph of the kit's set (`"search"` is `search-symbolic` in the Alder theme).
fn glyph(name: &str, size: i32) -> gtk::Image {
    sized(
        gtk::Image::from_icon_name(&format!("{name}-symbolic")),
        size,
    )
}

fn sized(img: gtk::Image, size: i32) -> gtk::Image {
    img.set_pixel_size(size);
    img
}

/// An app that names no icon.
fn no_app_icon() -> gtk::Image {
    glyph("app-window", 28)
}

/// The characters a pinned tile's name has on one line before it takes a second, and the width
/// the label asks for.
const PINNED_NAME: usize = 12;
const PINNED_NAME_WIDTH: i32 = 12;

fn keycap(text: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.add_css_class("keycap");
    l.set_valign(gtk::Align::Center);
    l
}

impl Launcher {
    pub fn new(app: &gtk::Application) -> Rc<Self> {
        let tokens = alder_tokens::Tokens::load().ok();
        let width = tokens.as_ref().map_or(760.0, |t| t.shell("launcher-width")) as i32;
        let top = tokens.as_ref().map_or(132.0, |t| t.shell("launcher-top")) as i32;
        let grid_icon = tokens.as_ref().map_or(72.0, |t| t.shell("grid-icon")) as i32;

        let window = gtk::Window::new();
        window.set_application(Some(app));
        window.add_css_class("alder-surface");
        alder_ui::layer_surface(
            &window,
            "alder-launcher",
            Layer::Overlay,
            &[Edge::Top, Edge::Bottom, Edge::Left, Edge::Right],
        );
        // Zero exclusive zone: KWin keeps the surface out of the taskbar's strip, so the bar stays
        // visible and clickable under the veil, as in the mockups.

        // ---- the centred panel ----
        let entry = gtk::Entry::new();
        entry.set_placeholder_text(Some("Search apps, files, settings and actions"));
        entry.add_css_class("lq-entry");
        entry.set_hexpand(true);
        let glass = glyph("search", 22);
        let query_row = gtk::Box::new(gtk::Orientation::Horizontal, 14);
        query_row.add_css_class("lq");
        query_row.append(&glass);
        query_row.append(&entry);
        query_row.append(&keycap("Esc"));
        let chips = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        chips.add_css_class("chips");
        let results = gtk::Box::new(gtk::Orientation::Vertical, 0);
        results.add_css_class("results");
        let foot = gtk::Box::new(gtk::Orientation::Horizontal, 16);
        foot.add_css_class("lfoot");
        for (keys, t) in [
            (&["\u{21b5}"][..], "Open"),
            (&["Tab"][..], "Filter"),
            (&["Ctrl", "K"][..], "Actions"),
        ] {
            let b = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            for k in keys {
                b.append(&keycap(k));
            }
            b.append(&gtk::Label::new(Some(t)));
            foot.append(&b);
        }
        let hint = gtk::Label::new(Some("Type \"=\" to calculate, \">\" to run a command"));
        hint.set_hexpand(true);
        hint.set_xalign(1.0);
        foot.append(&hint);
        let panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
        panel.add_css_class("lpanel");
        panel.set_size_request(width, -1);
        panel.set_halign(gtk::Align::Center);
        panel.set_valign(gtk::Align::Start);
        panel.set_margin_top(top);
        panel.append(&query_row);
        panel.append(&chips);
        panel.append(&results);
        panel.append(&foot);
        let panel_page = gtk::Box::new(gtk::Orientation::Vertical, 0);
        panel_page.add_css_class("lveil");
        panel_page.append(&panel);

        // ---- the full-screen grid ----
        let grid_entry = gtk::Entry::new();
        grid_entry.set_placeholder_text(Some("Search apps"));
        grid_entry.add_css_class("fs-entry");
        grid_entry.set_primary_icon_name(Some("search-symbolic"));
        grid_entry.set_size_request(width, -1);
        grid_entry.set_halign(gtk::Align::Center);
        let categories = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        categories.add_css_class("fs-chips");
        categories.set_halign(gtk::Align::Center);
        let flow = gtk::FlowBox::new();
        flow.set_selection_mode(gtk::SelectionMode::None);
        flow.set_homogeneous(true);
        flow.set_min_children_per_line(4);
        flow.set_max_children_per_line(8);
        flow.set_column_spacing(0);
        flow.set_row_spacing(0);
        flow.set_halign(gtk::Align::Center);
        flow.set_valign(gtk::Align::Start);
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_child(Some(&flow));
        scroll.set_vexpand(true);
        scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
        let grid_page = gtk::Box::new(gtk::Orientation::Vertical, 22);
        grid_page.add_css_class("fsveil");
        grid_page.append(&grid_entry);
        grid_page.append(&categories);
        grid_page.append(&scroll);

        let pages = gtk::Stack::new();
        pages.add_named(&panel_page, Some("search"));
        pages.add_named(&grid_page, Some("grid"));
        window.set_child(Some(&pages));

        let l = Rc::new(Launcher {
            window,
            pages,
            entry,
            chips,
            results,
            grid_entry,
            categories,
            flow,
            grid_icon,
            mode: gio::SimpleAction::new_stateful(
                "mode",
                Some(glib::VariantTy::STRING),
                &Surface::Hidden.name().to_variant(),
            ),
            st: RefCell::new(State {
                surface: Surface::Hidden,
                filter: Filter::All,
                category: Category::All,
                selected: Selection::First,
                apps: Apps::default(),
                groves: Loader::default(),
                files: Vec::new(),
                recent: Vec::new(),
                recents_on: true,
                list: WindowList::new(),
                desktops: Desktops::new(),
                kwin: None,
                flat: Vec::new(),
                grid: Vec::new(),
                pins: Vec::new(),
                grid_at: Selection::First,
            }),
            following: RefCell::new(None),
        });
        l.follow_pins();
        l.wire(&panel, &panel_page, &grid_page);
        l.connect_kwin();
        l
    }

    pub fn mode_action(&self) -> &gio::SimpleAction {
        &self.mode
    }

    fn wire(self: &Rc<Self>, panel: &gtk::Box, panel_page: &gtk::Box, grid_page: &gtk::Box) {
        let l = self.clone();
        self.entry.connect_changed(move |_| {
            l.st.borrow_mut().selected = Selection::First;
            l.render_results();
        });
        let l = self.clone();
        self.grid_entry.connect_changed(move |_| {
            l.st.borrow_mut().grid_at = Selection::First;
            l.render_grid();
        });

        // A click outside the panel (on the veil) closes; one on the panel does not.
        let inside = gtk::GestureClick::new();
        inside.connect_pressed(|g, _, _, _| {
            g.set_state(gtk::EventSequenceState::Claimed);
        });
        panel.add_controller(inside);
        let outside = gtk::GestureClick::new();
        let l = self.clone();
        outside.connect_released(move |_, _, _, _| l.set_surface(Surface::Hidden));
        panel_page.add_controller(outside);
        let outside = gtk::GestureClick::new();
        let l = self.clone();
        outside.connect_released(move |g, _, x, y| {
            // On the grid, a click that lands on empty veil closes it; tiles activate themselves.
            let hit = grid_page_pick(g, x, y);
            if !hit {
                l.set_surface(Surface::Hidden);
            }
        });
        grid_page.add_controller(outside);

        let l = self.clone();
        self.flow.connect_child_activated(move |_, child| {
            let key = child.widget_name().to_string();
            l.open_app(&key);
        });

        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let l = self.clone();
        keys.connect_key_pressed(move |_, key, _, mods| {
            if l.key(key, mods) {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        self.window.add_controller(keys);
    }

    /// Handle a key. True when the launcher used it.
    fn key(self: &Rc<Self>, key: gdk::Key, mods: gdk::ModifierType) -> bool {
        let surface = self.st.borrow().surface;
        match key {
            gdk::Key::Escape => self.set_surface(Surface::Hidden),
            gdk::Key::Tab | gdk::Key::ISO_Left_Tab => {
                let back =
                    key == gdk::Key::ISO_Left_Tab || mods.contains(gdk::ModifierType::SHIFT_MASK);
                if surface == Surface::Grid {
                    let mut s = self.st.borrow_mut();
                    s.category = if back {
                        s.category.previous()
                    } else {
                        s.category.next()
                    };
                    s.grid_at = Selection::First;
                    drop(s);
                    self.render_grid();
                } else {
                    let mut s = self.st.borrow_mut();
                    s.filter = s.filter.tab(s.groves.available, back);
                    s.selected = Selection::First;
                    drop(s);
                    self.render_results();
                }
            }
            gdk::Key::Down | gdk::Key::Up if surface == Surface::Search => {
                let d = if key == gdk::Key::Down { 1 } else { -1 };
                let mut s = self.st.borrow_mut();
                s.selected = s.selected.arrow(s.flat.len(), d);
                drop(s);
                self.render_results();
            }
            gdk::Key::Left | gdk::Key::Right | gdk::Key::Up | gdk::Key::Down
                if surface == Surface::Grid =>
            {
                let step = match key {
                    gdk::Key::Left => GridStep::Left,
                    gdk::Key::Right => GridStep::Right,
                    gdk::Key::Up => GridStep::Up,
                    _ => GridStep::Down,
                };
                let columns = self.grid_columns();
                let mut s = self.st.borrow_mut();
                s.grid_at = s.grid_at.grid_arrow(s.grid.len(), columns, step);
                drop(s);
                self.mark_grid_selection();
            }
            gdk::Key::k | gdk::Key::K if mods.contains(gdk::ModifierType::CONTROL_MASK) => {
                // Ctrl+K: the actions, as the footer says.
                if surface == Surface::Search {
                    let mut s = self.st.borrow_mut();
                    s.filter = Filter::Actions;
                    s.selected = Selection::First;
                    drop(s);
                    self.entry.set_text("");
                    self.render_results();
                }
            }
            gdk::Key::Return | gdk::Key::KP_Enter => match surface {
                Surface::Search => {
                    let e = {
                        let s = self.st.borrow();
                        s.selected.index().and_then(|i| s.flat.get(i)).cloned()
                    };
                    if let Some(e) = e {
                        self.open(&e);
                    }
                }
                Surface::Grid => {
                    let chosen = {
                        let s = self.st.borrow();
                        s.grid_at
                            .index()
                            .and_then(|i| s.grid.get(i))
                            .map(|a| a.key.clone())
                    };
                    if let Some(k) = chosen {
                        self.open_app(&k);
                    }
                }
                Surface::Hidden => return false,
            },
            _ => return false,
        }
        true
    }

    pub fn toggle(self: &Rc<Self>, wanted: Surface) {
        let now = self.st.borrow().surface;
        self.set_surface(now.toggled(wanted));
    }

    fn set_surface(self: &Rc<Self>, to: Surface) {
        self.st.borrow_mut().surface = to;
        self.mode.set_state(&to.name().to_variant());
        match to {
            Surface::Hidden => {
                self.window.set_keyboard_mode(KeyboardMode::None);
                self.window.set_visible(false);
            }
            Surface::Search | Surface::Grid => {
                self.reload();
                self.scan_files();
                let (stack, entry) = if to == Surface::Search {
                    ("search", &self.entry)
                } else {
                    ("grid", &self.grid_entry)
                };
                self.pages.set_visible_child_name(stack);
                entry.set_text("");
                self.window.set_keyboard_mode(KeyboardMode::Exclusive);
                self.window.present();
                entry.grab_focus();
                if to == Surface::Search {
                    self.render_results();
                } else {
                    self.render_grid();
                }
            }
        }
    }

    /// Fresh entries each time the launcher opens: installed apps change, so does the file list.
    /// The grove rows are the last answer from Groves, shown at once; a new question goes to a
    /// worker and its answer fills them in. The launcher never waits for Groves.
    fn reload(self: &Rc<Self>) {
        {
            let mut s = self.st.borrow_mut();
            s.filter = Filter::All;
            s.category = Category::All;
            s.selected = Selection::First;
            s.grid_at = Selection::First;
        }
        self.rebuild_apps();
        let ticket = self.st.borrow_mut().groves.start();
        let l = self.clone();
        glib::spawn_future_local(async move {
            let home = glib::home_dir();
            let rows = gio::spawn_blocking(move || ask_groves(&home)).await;
            let taken =
                l.st.borrow_mut()
                    .groves
                    .finish(ticket, rows.unwrap_or_default());
            if taken {
                l.refresh_apps();
            }
        });
    }

    /// Read the pins from `desk.toml` and follow the file: the Pinned chip changes with the
    /// taskbar, with no restart. `$ALDER_PINS` fixes them instead (tests and fixtures only).
    fn follow_pins(self: &Rc<Self>) {
        use alder_config::{ConfigStore, areas::desk};
        if let Some(fixed) =
            alder_shell_model::desk::pins_override(std::env::var("ALDER_PINS").ok().as_deref())
        {
            self.st.borrow_mut().pins = fixed;
            return;
        }
        let store = alder_config_gio::Store::open();
        let (config, _diagnostics) = store.get(&desk::SCHEMA);
        self.st.borrow_mut().pins = alder_shell_model::desk::pins(&config);
        self.st.borrow_mut().recents_on = config.bool(&desk::LAUNCHER_RECENTS);
        let l = Rc::downgrade(self);
        let followed = store.follow(&desk::SCHEMA, move |update| {
            let Some(l) = l.upgrade() else { return };
            l.st.borrow_mut().pins = alder_shell_model::desk::pins(&update.config);
            l.st.borrow_mut().recents_on = update.config.bool(&desk::LAUNCHER_RECENTS);
            l.refresh_apps();
        });
        *self.following.borrow_mut() = Some(followed);
    }

    fn refresh_apps(self: &Rc<Self>) {
        self.rebuild_apps();
        let surface = self.st.borrow().surface;
        match surface {
            Surface::Search => self.render_results(),
            Surface::Grid => self.render_grid(),
            Surface::Hidden => {}
        }
    }

    /// The app list, with the grove chips of the groves known now.
    fn rebuild_apps(&self) {
        let pins = self.st.borrow().pins.clone();
        let apps = alder_apps_gio::GioApps::new(alder_apps_gio::Dirs::from_environment());
        let mut s = self.st.borrow_mut();
        let infos = s.groves.infos.clone();
        s.apps = sources::apps(&pins, &apps, &infos);
    }

    fn connect_kwin(self: &Rc<Self>) {
        let mut k = match alder_kwin::connect() {
            Ok(k) => k,
            Err(e) => {
                tracing::warn!("window list unavailable: {e}");
                return;
            }
        };
        let evs = k.take_events();
        let fd = k.fd();
        {
            let mut s = self.st.borrow_mut();
            for ev in evs {
                apply(&mut s, ev);
            }
            s.kwin = Some(k);
        }
        let l = self.clone();
        glib_unix::unix_fd_add_local(
            fd,
            glib::IOCondition::IN | glib::IOCondition::ERR | glib::IOCondition::HUP,
            move |_, cond| {
                if cond.intersects(glib::IOCondition::ERR | glib::IOCondition::HUP) {
                    tracing::error!("compositor connection lost; exiting");
                    std::process::exit(1);
                }
                let evs = l.st.borrow_mut().kwin.as_mut().map(|k| k.dispatch());
                match evs {
                    Some(Ok(evs)) => {
                        let mut s = l.st.borrow_mut();
                        for ev in evs {
                            apply(&mut s, ev);
                        }
                    }
                    Some(Err(e)) => {
                        tracing::warn!("window list: {e}");
                        std::process::exit(1);
                    }
                    None => {}
                }
                glib::ControlFlow::Continue
            },
        );
    }

    fn scan_files(self: &Rc<Self>) {
        let l = self.clone();
        glib::spawn_future_local(async move {
            let home = glib::home_dir();
            let h = home.clone();
            let found = gio::spawn_blocking(move || sources::scan_files(&h, 3, 400)).await;
            let h = home.clone();
            let recents = gio::spawn_blocking(move || {
                use alder_fileops::Recents;
                let list = alder_fileops_gio::GioRecents::new().list(30);
                match list {
                    Ok(list) => sources::recent_entries(&h, &list, std::time::SystemTime::now()),
                    Err(e) => {
                        tracing::warn!("recent files: {e}");
                        Vec::new()
                    }
                }
            })
            .await;
            if let Ok(recents) = recents {
                l.st.borrow_mut().recent = recents;
            }
            if let Ok(found) = found {
                let now = std::time::SystemTime::now();
                l.st.borrow_mut().files = found
                    .into_iter()
                    .map(|(p, m, d)| sources::file_entry(&home, &p, now, m, d))
                    .collect();
                if l.st.borrow().surface == Surface::Search {
                    l.render_results();
                }
            }
        });
    }

    fn all_entries(&self) -> Vec<Entry> {
        let s = self.st.borrow();
        let names: HashMap<String, String> = s
            .apps
            .entries
            .iter()
            .filter(|e| e.kind == Kind::App)
            .map(|e| {
                (
                    e.key.trim_end_matches(".desktop").to_owned(),
                    e.name.clone(),
                )
            })
            .collect();
        let mut v = s.apps.entries.clone();
        v.extend(s.files.iter().cloned());
        v.extend(s.groves.entries.iter().cloned());
        v.extend(launcher::actions());
        v.extend(sources::windows(&s.list, &s.desktops, &names));
        v
    }

    /// What a result is drawn with: its glyph from the kit's set, or for an app or a window the
    /// app's own icon, looked up by its id.
    fn icon_for(&self, e: &Entry) -> gtk::Image {
        let s = self.st.borrow();
        if let Some(name) = e.glyph() {
            return sized(alder_ui::widgets::icon(&name), 16);
        }
        let app_icon = |id: &str| match s.apps.icons.get(id) {
            Some(i) => sized(gtk::Image::from_gicon(i), 28),
            None => no_app_icon(),
        };
        match e.kind {
            Kind::Offer => glyph(
                s.groves
                    .offers
                    .get(&e.key)
                    .map_or("chevron-right", |o| o.label.icon()),
                16,
            ),
            Kind::Window => app_icon(&window_app(e)),
            _ => app_icon(&e.key),
        }
    }

    fn render_results(self: &Rc<Self>) {
        let q = self.entry.text().to_string();
        let (filter, available) = {
            let mut s = self.st.borrow_mut();
            (s.filter, s.selected) = s.filter.refresh(s.groves.available, s.selected);
            (s.filter, s.groves.available)
        };
        let entries = self.all_entries();
        // Before anything is typed, under All: the start page of `04-launcher`.
        let at_home = q.trim().is_empty() && filter == Filter::All;
        let pins: Vec<alder_shell_model::AppId> = self
            .st
            .borrow()
            .pins
            .iter()
            .map(|p| alder_shell_model::AppId::new(p))
            .collect();
        let recents = {
            let s = self.st.borrow();
            if s.recents_on {
                s.recent.clone()
            } else {
                Vec::new()
            }
        };
        let home = launcher::home(&entries, &recents, &pins);
        let mut groups: Vec<Group> = search(&entries, &q, filter);
        // `=` and `>` replace the results with their one row.
        if let Some(e) = launcher::prefixed(&q) {
            groups = vec![Group {
                kind: e.kind,
                entries: vec![e],
            }];
        }
        if at_home {
            // The groves stay below the start page; apps and the rest are in Pinned and the grid.
            groups.retain(|g| matches!(g.kind, Kind::Grove | Kind::Offer));
        }
        let mut flat: Vec<Entry> = if at_home {
            home.flat().into_iter().cloned().collect()
        } else {
            Vec::new()
        };
        flat.extend(launcher::flatten(&groups).into_iter().cloned());
        let selected = {
            let mut s = self.st.borrow_mut();
            s.selected = s.selected.results(&s.flat, &flat);
            s.flat = flat;
            s.selected.index()
        };

        while let Some(c) = self.chips.first_child() {
            self.chips.remove(&c);
        }
        for f in Filter::visible(available) {
            let b = filter_chip(f, f == filter);
            let l = self.clone();
            b.connect_clicked(move |_| {
                let mut s = l.st.borrow_mut();
                s.filter = f;
                s.selected = Selection::First;
                drop(s);
                l.render_results();
                l.entry.grab_focus();
            });
            self.chips.append(&b);
        }

        while let Some(c) = self.results.first_child() {
            self.results.remove(&c);
        }
        let mut index = 0usize;
        if at_home && !home.pinned.is_empty() {
            let head = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            let h = gtk::Label::new(Some("PINNED"));
            h.add_css_class("sec");
            h.set_xalign(0.0);
            h.set_hexpand(true);
            head.append(&h);
            let label = gtk::Box::new(gtk::Orientation::Horizontal, 4);
            label.append(&gtk::Label::new(Some("All apps")));
            label.append(&glyph("chevron-right", 14));
            let all = gtk::Button::new();
            all.set_child(Some(&label));
            all.add_css_class("flat");
            all.add_css_class("all-apps");
            let l = self.clone();
            all.connect_clicked(move |_| l.toggle(Surface::Grid));
            head.append(&all);
            self.results.append(&head);
            let tiles = gtk::FlowBox::new();
            tiles.add_css_class("home-pins");
            tiles.set_selection_mode(gtk::SelectionMode::None);
            tiles.set_max_children_per_line(7);
            tiles.set_min_children_per_line(7);
            tiles.set_homogeneous(true);
            for e in &home.pinned {
                tiles.append(&self.pinned_tile(e, Some(index) == selected));
                index += 1;
            }
            self.results.append(&tiles);
        }
        if at_home && !home.recent.is_empty() {
            let h = gtk::Label::new(Some("PICK UP WHERE YOU LEFT OFF"));
            h.add_css_class("sec");
            h.set_xalign(0.0);
            self.results.append(&h);
            for e in &home.recent {
                self.results
                    .append(&self.row(e, Some(index) == selected, true));
                index += 1;
            }
        }
        for g in &groups {
            let h = gtk::Label::new(Some(&g.kind.heading().to_uppercase()));
            h.add_css_class("sec");
            h.set_xalign(0.0);
            self.results.append(&h);
            for e in &g.entries {
                self.results
                    .append(&self.row(e, Some(index) == selected, false));
                index += 1;
            }
        }
        if index == 0 {
            let l = gtk::Label::new(Some("Nothing found"));
            l.add_css_class("empty");
            self.results.append(&l);
        }
    }

    /// A pinned app on the start page: its icon over its name, as in `04-launcher`.
    fn pinned_tile(self: &Rc<Self>, e: &Entry, on: bool) -> gtk::Box {
        let tile = gtk::Box::new(gtk::Orientation::Vertical, 6);
        tile.add_css_class("home-tile");
        if on {
            tile.add_css_class("on");
        }
        let img = self.icon_for(e);
        img.set_pixel_size(40);
        img.set_halign(gtk::Align::Center);
        tile.append(&img);
        let name = gtk::Label::new(Some(&name_lines(&e.name, PINNED_NAME)));
        name.set_ellipsize(gtk::pango::EllipsizeMode::End);
        name.set_justify(gtk::Justification::Center);
        name.set_max_width_chars(PINNED_NAME_WIDTH);
        tile.append(&name);
        let click = gtk::GestureClick::new();
        let (l, e) = (self.clone(), e.clone());
        click.connect_released(move |g, _, _, _| {
            g.set_state(gtk::EventSequenceState::Claimed);
            l.open(&e);
        });
        tile.add_controller(click);
        tile
    }

    fn row(self: &Rc<Self>, e: &Entry, on: bool, at_home: bool) -> gtk::Box {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        row.add_css_class("res");
        if on {
            row.add_css_class("on");
        }
        let ic = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        ic.set_size_request(30, 30);
        ic.set_halign(gtk::Align::Center);
        ic.set_valign(gtk::Align::Center);
        match (e.kind, &e.chip) {
            (Kind::Grove, Some(c)) => ic.append(&grove_tile(c)),
            _ => {
                // Under "Pick up where you left off" `04` draws a terminal's window as a glyph
                // tile; in search results it keeps the app's icon (`08e`).
                let terminal = at_home
                    && e.kind == Kind::Window
                    && self.st.borrow().apps.terminals.contains(&window_app(e));
                let img = if terminal {
                    glyph("square-terminal", 16)
                } else {
                    self.icon_for(e)
                };
                img.set_halign(gtk::Align::Center);
                if terminal || !matches!(e.kind, Kind::App | Kind::Window) {
                    ic.add_css_class("ic");
                }
                ic.append(&img);
            }
        }
        row.append(&ic);
        let name = gtk::Label::new(Some(&e.name));
        name.add_css_class("name");
        row.append(&name);
        if !e.detail.is_empty() {
            let d = gtk::Label::new(Some(&e.detail));
            d.add_css_class("detail");
            d.set_ellipsize(gtk::pango::EllipsizeMode::End);
            row.append(&d);
        }
        let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        row.append(&spacer);
        // The grove chip, where an exported app or a grove's handoff says which grove it is for.
        // A grove's own row says it with its tile instead.
        if let (Some(c), false) = (&e.chip, e.kind == Kind::Grove) {
            row.append(&grove_chip(c));
        }
        if on {
            let t = gtk::Label::new(Some(match e.kind {
                Kind::Window => "Open window",
                Kind::Action | Kind::Command => "Run",
                Kind::Calc => "Copy",
                Kind::Grove => "Open in Terminal",
                Kind::App | Kind::Setting | Kind::File | Kind::Offer => "Open",
            }));
            t.add_css_class("where");
            row.append(&t);
            row.append(&keycap("\u{21b5}"));
        } else if !e.trailing.is_empty() && e.kind != Kind::App {
            let t = gtk::Label::new(Some(&e.trailing));
            t.add_css_class("where");
            row.append(&t);
        }
        let click = gtk::GestureClick::new();
        let (l, e) = (self.clone(), e.clone());
        click.connect_released(move |g, _, _, _| {
            g.set_state(gtk::EventSequenceState::Claimed);
            l.open(&e);
        });
        row.add_controller(click);
        row
    }

    fn render_grid(self: &Rc<Self>) {
        let q = self.grid_entry.text().to_string();
        let cat = self.st.borrow().category;
        let apps = {
            let s = self.st.borrow();
            grid(&s.apps.grid, cat, &q)
        };
        while let Some(c) = self.categories.first_child() {
            self.categories.remove(&c);
        }
        for c in Category::ALL {
            let b = chip(c.label(), c == cat);
            let l = self.clone();
            b.connect_clicked(move |_| {
                let mut s = l.st.borrow_mut();
                s.category = c;
                s.grid_at = Selection::First;
                drop(s);
                l.render_grid();
                l.grid_entry.grab_focus();
            });
            self.categories.append(&b);
        }
        self.flow.remove_all();
        for a in &apps {
            self.flow.append(&self.tile(a));
        }
        let mut s = self.st.borrow_mut();
        s.grid_at = s.grid_at.tiles(&s.grid, &apps);
        s.grid = apps;
        drop(s);
        self.mark_grid_selection();
    }

    /// How many tiles are in one row now: the tiles that share the first one's top edge.
    fn grid_columns(&self) -> usize {
        let top = |w: &gtk::Widget| w.compute_bounds(&self.flow).map(|b| b.y());
        let mut child = self.flow.first_child();
        let Some(first) = child.clone().and_then(|c| top(&c)) else {
            return 1;
        };
        let mut n = 0usize;
        while let Some(c) = child {
            if top(&c).is_some_and(|y| (y - first).abs() < 1.0) {
                n = n.saturating_add(1);
            } else {
                break;
            }
            child = c.next_sibling();
        }
        n.max(1)
    }

    /// Shows which tile Enter opens.
    fn mark_grid_selection(&self) {
        let at = self.st.borrow().grid_at.index();
        let mut i = 0usize;
        let mut child = self.flow.first_child();
        while let Some(c) = child {
            if Some(i) == at {
                c.add_css_class("on");
            } else {
                c.remove_css_class("on");
            }
            i = i.saturating_add(1);
            child = c.next_sibling();
        }
    }

    fn tile(&self, a: &GridApp) -> gtk::FlowBoxChild {
        let b = gtk::Box::new(gtk::Orientation::Vertical, 12);
        b.add_css_class("tile");
        let img = match self.st.borrow().apps.icons.get(&a.key) {
            Some(i) => gtk::Image::from_gicon(i),
            None => no_app_icon(),
        };
        img.set_pixel_size(self.grid_icon);
        img.add_css_class("tile-icon");
        let name = gtk::Label::new(Some(&a.name));
        name.set_ellipsize(gtk::pango::EllipsizeMode::End);
        name.set_max_width_chars(14);
        if let Some(chip) = &a.chip
            && let Ok(letter) = Monogram::new(chip.monogram)
        {
            let icon = gtk::Overlay::new();
            icon.set_halign(gtk::Align::Center);
            icon.set_child(Some(&img));
            let badge = alder_ui::widgets::monogram(
                letter,
                chip.dye,
                alder_ui::widgets::MonogramSize::Small,
            );
            badge.set_halign(gtk::Align::End);
            badge.set_valign(gtk::Align::End);
            badge.set_can_target(false);
            icon.set_tooltip_text(Some(&chip.name));
            icon.add_overlay(&badge);
            b.append(&icon);
        } else {
            b.append(&img);
        }
        b.append(&name);
        let c = gtk::FlowBoxChild::new();
        c.set_widget_name(&a.key);
        if let Some(chip) = &a.chip {
            let label = format!("{}, from the {} grove", a.name, chip.name);
            c.update_property(&[gtk::accessible::Property::Label(&label)]);
        }
        c.set_child(Some(&b));
        c
    }

    /// Carries out the offer behind `key`: the plan checks the grove again, starts it if it is
    /// stopped, and the launcher port starts the app.
    fn hand_off(&self, key: &str) {
        let (offer, snapshot, infos) = {
            let s = self.st.borrow();
            let Some(offer) = s.groves.offers.get(key) else {
                tracing::warn!("no handoff for {key}");
                return;
            };
            (
                offer.clone(),
                s.groves.snapshot.clone(),
                s.groves.infos.clone(),
            )
        };
        let steps = match plan(&offer, &snapshot, &infos) {
            Ok(steps) => steps,
            Err(e) => {
                tracing::warn!("{key}: {e}");
                return;
            }
        };
        // Starting a grove waits on Groves, so it happens on a worker; the app is started after.
        let (starts, rest): (Vec<Step>, Vec<Step>) = steps
            .into_iter()
            .partition(|s| matches!(s, Step::StartGrove(_)));
        let key = key.to_owned();
        glib::spawn_future_local(async move {
            let home = glib::home_dir();
            if !starts.is_empty() {
                let h = home.clone();
                let started = gio::spawn_blocking(move || {
                    let roots = Roots {
                        home: h.clone(),
                        groves: h.join("Groves"),
                    };
                    let client = GroveClient::connect(roots).map_err(|e| e.to_string())?;
                    run(&starts, &client, &alder_apps::open::FakeLauncher::default())
                        .map_err(|e| e.to_string())
                })
                .await;
                match started {
                    Ok(Ok(())) => {}
                    Ok(Err(e)) => return tracing::warn!("{key}: {e}"),
                    Err(_) => return tracing::warn!("{key}: the worker stopped"),
                }
            }
            let Some(client) = connect_groves(&home) else {
                return tracing::warn!("{key}: Groves is not running");
            };
            let launcher = alder_apps_gio::GioLauncher::new(alder_ui::activation_token);
            if let Err(e) = run(&rest, &client, &launcher) {
                tracing::warn!("{key}: {e}");
            }
        });
    }

    fn open_app(self: &Rc<Self>, key: &str) {
        launch(key);
        self.set_surface(Surface::Hidden);
    }

    fn open(self: &Rc<Self>, e: &Entry) {
        match e.kind {
            Kind::App | Kind::Setting => launch(&e.key),
            Kind::Offer => self.hand_off(&e.key),
            Kind::Grove => self.hand_off(&format!("open.terminal@{}", e.key)),
            Kind::File => {
                let f = gio::File::for_path(&e.key);
                if let Err(err) =
                    gio::AppInfo::launch_default_for_uri(&f.uri(), None::<&gio::AppLaunchContext>)
                {
                    tracing::warn!("open {}: {err}", e.key);
                }
            }
            Kind::Window => {
                if let (Some(w), Some(k)) = (e.window, &self.st.borrow().kwin) {
                    k.activate(w);
                }
            }
            Kind::Action => run_action(&e.key),
            Kind::Calc => {
                // No result yet (the text is not a sum): stay, so the row can say why.
                if e.key.is_empty() {
                    return;
                }
                if let Some(display) = gdk::Display::default() {
                    display.clipboard().set_text(&e.key);
                }
            }
            Kind::Command => {
                if e.key.is_empty() {
                    return;
                }
                run_in_terminal(&e.key);
            }
        }
        self.set_surface(Surface::Hidden);
    }
}

/// Hands a command line to the Terminal, the way Groves' "Open in Terminal" does: the launcher
/// never runs a shell itself. The line runs in the person's shell and waits for Enter, so a quick
/// command's output can be read.
fn run_in_terminal(line: &str) {
    use alder_apps::open::{Launch, Launcher};
    let script = format!("{line}\nprintf '\\nDone. Press Enter to close. '; read -r _");
    let launch = Launch::RunInTerminal {
        terminal: alder_shell_model::AppId::new("dev.alderlinux.Terminal"),
        argv: vec!["sh".to_owned(), "-c".to_owned(), script],
        cwd: None,
    };
    tracing::info!("run in terminal: {line}");
    let launcher = alder_apps_gio::GioLauncher::new(alder_ui::activation_token);
    if let Err(e) = launcher.launch(&launch) {
        tracing::warn!("run in terminal: {e}");
    }
}

/// Carry out a desk action through the system service, the way the quick settings' power menu does.
fn run_action(key: &str) {
    let Some(sys) = alder_system::System::connect() else {
        tracing::warn!("action {key}: the system services are not reachable");
        return;
    };
    tracing::info!("action {key}");
    match key {
        "lock" => sys.lock(),
        "sleep" => sys.suspend(),
        "restart" => sys.reboot(),
        "log-out" => sys.log_out(),
        other => tracing::warn!("action {other}: not an action"),
    }
}

/// Asks Groves for its groves and builds the rows. Runs on a worker, with a short timeout: Groves
/// not running, or slow, is no rows.
fn ask_groves(home: &std::path::Path) -> GroveRows {
    let roots = Roots {
        home: home.to_path_buf(),
        groves: home.join("Groves"),
    };
    let Ok(client) = GroveClient::connect(roots) else {
        return GroveRows::default();
    };
    let client = client.with_timeout(groves::ASK_TIMEOUT_MS);
    let apps = alder_apps_gio::GioApps::new(alder_apps_gio::Dirs::from_environment());
    groves::load(&client, &apps, home)
}

fn connect_groves(home: &std::path::Path) -> Option<GroveClient> {
    let roots = Roots {
        home: home.to_path_buf(),
        groves: home.join("Groves"),
    };
    GroveClient::connect(roots).ok()
}

/// The tile of a grove: its letter in its dye.
fn grove_tile(c: &GroveChip) -> gtk::Widget {
    match Monogram::new(c.monogram) {
        Ok(m) => alder_ui::widgets::monogram(m, c.dye, alder_ui::widgets::MonogramSize::Row),
        Err(_) => gtk::Label::new(None).upcast(),
    }
}

/// The grove chip of the kit: the small tile, then the name.
fn grove_chip(c: &GroveChip) -> gtk::Widget {
    match Monogram::new(c.monogram) {
        Ok(monogram) => alder_ui::widgets::chip(&Chip::Grove {
            monogram,
            dye: c.dye,
            name: Text::new(c.name.clone()),
        }),
        Err(_) => gtk::Label::new(Some(&c.name)).upcast(),
    }
}

fn apply(s: &mut State, ev: Event) {
    match ev {
        Event::Window(w) => s.list.apply(w),
        Event::Desktop(d) => s.desktops.apply(d),
    }
}

fn launch(desktop_id: &str) {
    let id = desktop_id.trim_end_matches(".desktop");
    let launcher = alder_apps_gio::GioLauncher::new(alder_ui::activation_token);
    // A settings page found by searching opens in Settings, like every other way in.
    let what = if id.starts_with("kcm_") {
        Launch::settings_for(id)
    } else {
        Launch::Activate(alder_domain::AppId::new(id))
    };
    if let Err(e) = launcher.launch(&what) {
        tracing::warn!("launch {desktop_id}: {e}");
    }
}

/// Whether a click at (x, y) on the grid page landed on something that handles it itself.
fn grid_page_pick(g: &gtk::GestureClick, x: f64, y: f64) -> bool {
    let Some(w) = g.widget() else { return false };
    let Some(hit) = w.pick(x, y, gtk::PickFlags::DEFAULT) else {
        return false;
    };
    // The page box and the scrolled window's empty area are veil; anything else is content.
    !(hit == w
        || hit.has_css_class("fsveil")
        || hit.type_().name() == "GtkViewport"
        || hit.type_().name() == "GtkFlowBox")
}
