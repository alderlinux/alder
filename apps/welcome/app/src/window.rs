//! The window: the left panel, "Your apps", "Start here" and the foot. It draws a `model::View`
//! and sends the person's actions to `step`; it decides nothing.

use crate::machine;
use alder_apps::open::Launcher;
use alder_apps_gio::GioLauncher;
use alder_tokens::Tokens;
use alder_ui::{
    rgba as css_colour,
    widgets::{self, WindowAction},
};
use alder_welcome_model::{self as model, AppKey, Command, Event, StartRow, State};
use libadwaita as adw;
use libadwaita::gtk;
use libadwaita::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

/// Where the image installs the dusk wallpaper, and where a source checkout keeps it.
const WALLPAPERS: [&str; 2] = [
    "/usr/share/backgrounds/alder/fen-dusk.svg",
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../design/assets/wallpapers/fen-dusk.svg"
    ),
];

/// Everything the window keeps: the state, the pieces that are redrawn, and the ways out.
struct Shell {
    state: RefCell<State>,
    /// The line at the foot of the left panel, read once.
    version: String,
    apps: gtk::Box,
    start: gtk::Box,
    switch: gtk::Switch,
    problem: gtk::Label,
    window: adw::ApplicationWindow,
    tokens: Tokens,
    store: alder_config_gio::Store,
    launcher: Box<dyn Launcher>,
}

/// A spacing step from `design/tokens.json` (`space.*`), in whole logical pixels.
pub(crate) fn space(tokens: &Tokens, step: &str) -> i32 {
    tokens.space(step).unwrap_or(0.0).round() as i32
}

/// The left panel's own CSS: the serif is the brand face (permitted for Welcome first-run) and
/// the text is the light palette's paper, because the panel is dark in both schemes.
fn panel_css(t: &Tokens) -> String {
    let font = t.font("brand").unwrap_or("serif");
    let paint = |palette: &alder_tokens::Palette| {
        palette.try_get("paper").map(css_colour).unwrap_or_default()
    };
    let (paper, ink) = (paint(&t.light), paint(&t.dark));
    let hero = t.type_size("hero");
    let header_height = t.app("header-height").unwrap_or(48.0);
    let head_pad = t.space("2").unwrap_or(8.0);
    format!(
        ".welcome-panel {{ --welcome-brand: \"{font}\", serif; background: {ink}; }}\n\
         .welcome-panel label {{ color: {paper}; }}\n\
         .welcome-title {{ font-family: var(--welcome-brand); font-size: {hero}px; font-weight: 600; }}\n\
         .welcome-version {{ opacity: 0.6; }}\n\
         .welcome-tagline {{ opacity: 0.8; }}\n\
         .welcome-head {{ min-height: {header_height}px; padding: 0 {head_pad}px; background: transparent; }}\n"
    )
}

fn wallpaper() -> gtk::Picture {
    let picture = WALLPAPERS
        .iter()
        .find(|p| std::path::Path::new(p).exists())
        .map_or_else(gtk::Picture::new, gtk::Picture::for_filename);
    picture.set_content_fit(gtk::ContentFit::Cover);
    picture.set_can_shrink(true);
    picture
}

fn left_panel(version: &str, tokens: &Tokens) -> gtk::Widget {
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&wallpaper()));
    let column = gtk::Box::new(gtk::Orientation::Vertical, space(tokens, "3"));
    let inset = space(tokens, "8");
    column.set_margin_top(space(tokens, "10"));
    column.set_margin_bottom(inset);
    column.set_margin_start(inset);
    column.set_margin_end(inset);
    let title = gtk::Label::new(Some("Welcome\nto Alder"));
    title.add_css_class("welcome-title");
    title.set_xalign(0.0);
    title.set_wrap(true);
    let tagline = gtk::Label::new(Some(
        "A quiet desktop that updates itself and gets out of the way.",
    ));
    tagline.add_css_class("welcome-tagline");
    tagline.set_xalign(0.0);
    tagline.set_wrap(true);
    let version = gtk::Label::new(Some(version));
    version.add_css_class("welcome-version");
    version.add_css_class("monospace");
    version.set_xalign(0.0);
    version.set_visible(!version.text().is_empty());
    version.set_vexpand(true);
    version.set_valign(gtk::Align::End);
    column.append(&title);
    column.append(&tagline);
    column.append(&version);
    overlay.add_overlay(&column);
    overlay.add_css_class("welcome-panel");
    overlay.set_size_request(340, -1);
    overlay.set_overflow(gtk::Overflow::Hidden);
    let handle = gtk::WindowHandle::new();
    handle.set_child(Some(&overlay));
    handle.upcast()
}

pub(crate) fn heading(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class("heading");
    label.set_xalign(0.0);
    label
}

pub(crate) fn card() -> gtk::ListBox {
    let list = gtk::ListBox::new();
    list.add_css_class("alder-card-list");
    list.set_selection_mode(gtk::SelectionMode::None);
    list
}

/// A two-line text block.
pub(crate) fn lines(title: &str, line: &str) -> gtk::Box {
    let text = gtk::Box::new(gtk::Orientation::Vertical, 0);
    text.set_hexpand(true);
    let t = gtk::Label::new(Some(title));
    t.set_xalign(0.0);
    t.add_css_class("heading");
    let l = gtk::Label::new(Some(line));
    l.set_xalign(0.0);
    l.add_css_class("dim-label");
    l.set_wrap(true);
    text.append(&t);
    text.append(&l);
    text
}

fn app_icon(key: AppKey, tokens: &Tokens) -> gtk::Image {
    // An app's own icon, when it has one the theme can draw; the kit's window otherwise, never
    // GTK's missing-image mark.
    let theme = gtk::gdk::Display::default().map(|d| gtk::IconTheme::for_display(&d));
    let image = machine::installed(key)
        .and_then(|info| info.icon())
        .filter(|icon| theme.as_ref().is_some_and(|t| t.has_gicon(icon)))
        .map_or_else(
            || gtk::Image::from_icon_name("app-window-symbolic"),
            |icon| gtk::Image::from_gicon(&icon),
        );
    image.set_pixel_size(
        tokens
            .app("tool")
            .map_or_else(|| space(tokens, "8"), |v| v.round() as i32),
    );
    image
}

fn app_row(v: &model::AppView, tokens: &Tokens) -> gtk::ListBoxRow {
    let outer = gtk::Box::new(gtk::Orientation::Vertical, space(tokens, "2"));
    let pad_v = space(tokens, "2");
    outer.set_margin_top(pad_v);
    outer.set_margin_bottom(pad_v);
    let top = gtk::Box::new(gtk::Orientation::Horizontal, space(tokens, "3"));
    top.append(&app_icon(v.key, tokens));
    top.append(&lines(v.name.as_str(), v.line.as_str()));
    let trailing = gtk::Label::new(Some(v.trailing.as_str()));
    trailing.add_css_class(if v.ready { "success" } else { "dim-label" });
    trailing.set_valign(gtk::Align::Center);
    top.append(&trailing);
    outer.append(&top);
    if let Some(bar) = v.bar {
        let progress = gtk::ProgressBar::new();
        match bar {
            Some(ratio) => progress.set_fraction(f64::from(ratio.get()) / 1000.0),
            None => progress.pulse(),
        }
        outer.append(&progress);
    }
    let row = gtk::ListBoxRow::new();
    row.set_activatable(false);
    row.set_child(Some(&outer));
    row
}

fn start_icon(row: StartRow) -> &'static str {
    match row {
        StartRow::Restore => "hard-drive-symbolic",
        StartRow::Find => "search-symbolic",
        StartRow::Grove => "box-symbolic",
        StartRow::MoreApps => "shopping-bag-symbolic",
        StartRow::Appearance => "palette-symbolic",
    }
}

fn start_row(v: &model::StartView, tokens: &Tokens) -> gtk::ListBoxRow {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, space(tokens, "3"));
    let pad_v = space(tokens, "2");
    line.set_margin_top(pad_v);
    line.set_margin_bottom(pad_v);
    line.append(&gtk::Image::from_icon_name(start_icon(v.row)));
    line.append(&lines(v.title.as_str(), v.line.as_str()));
    line.append(&gtk::Image::from_icon_name("chevron-right-symbolic"));
    let row = gtk::ListBoxRow::new();
    row.set_activatable(true);
    row.set_child(Some(&line));
    row
}

impl Shell {
    /// Run the reducer and carry out what it asks.
    fn send(self: &Rc<Self>, event: Event) {
        let (next, commands) = model::step(self.state.borrow().clone(), event);
        *self.state.borrow_mut() = next;
        for command in commands {
            match command {
                Command::WatchApps | Command::ReadShow => {}
                Command::WriteShow(on) => {
                    if !machine::write_show(&self.store, on) {
                        // After this signal is over: the switch is moved back from outside its
                        // own handler.
                        let me = Rc::clone(self);
                        gtk::glib::idle_add_local_once(move || {
                            me.send(Event::ShowNotSaved { wanted: on });
                        });
                    }
                }
                Command::Open(StartRow::Restore) => {
                    crate::restore_dialog::open(&self.window);
                }
                Command::Open(row) => machine::open(self.launcher.as_ref(), row),
                Command::Close => self.window.close(),
            }
        }
        self.draw();
    }

    /// Draw the state: the lists are rebuilt, which is cheap and keeps one path.
    fn draw(self: &Rc<Self>) {
        let v = model::view(&self.state.borrow(), &self.version);
        while let Some(child) = self.apps.first_child() {
            self.apps.remove(&child);
        }
        let apps = card();
        for a in &v.apps {
            apps.append(&app_row(a, &self.tokens));
        }
        self.apps.append(&apps);
        while let Some(child) = self.start.first_child() {
            self.start.remove(&child);
        }
        let start = card();
        let rows: Vec<StartRow> = v.start.iter().map(|s| s.row).collect();
        for s in &v.start {
            start.append(&start_row(s, &self.tokens));
        }
        let me = Rc::clone(self);
        start.connect_row_activated(move |_, row| {
            if let Some(r) = usize::try_from(row.index()).ok().and_then(|i| rows.get(i)) {
                me.send(Event::RowOpened(*r));
            }
        });
        self.start.append(&start);
        if self.switch.is_active() != v.show_at_sign_in {
            self.switch.set_active(v.show_at_sign_in);
        }
        let problem = v.switch_problem.as_ref().map_or("", |t| t.as_str());
        self.problem.set_label(problem);
        self.problem.set_visible(!problem.is_empty());
    }

    /// Ask the machine how every app stands, and tell the model.
    fn refresh_apps(self: &Rc<Self>) {
        let up = machine::network_up();
        let metered = machine::network_metered();
        let low_battery = machine::low_battery();
        for key in AppKey::ALL {
            self.send(Event::AppChanged(
                key,
                machine::status(key, up, metered, low_battery),
            ));
        }
    }
}

/// Open the window. `fixture` shows a named state instead of the machine's.
pub fn open(
    app: &adw::Application,
    fixture: Option<State>,
    restore: Option<alder_welcome_model::restore::Restore>,
) {
    let Ok(tokens) = Tokens::load() else {
        tracing::error!("cannot load design tokens for Welcome");
        return;
    };
    if let Some(display) = gtk::gdk::Display::default() {
        let provider = gtk::CssProvider::new();
        provider.load_from_string(&panel_css(&tokens));
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
        );
    }
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Welcome")
        .default_width(920)
        .default_height(600)
        .build();

    let top_bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    top_bar.add_css_class("welcome-head");
    let top_spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    top_spacer.set_hexpand(true);
    top_bar.append(&top_spacer);
    let weak = window.downgrade();
    top_bar.append(&widgets::window_buttons(move |action| {
        let Some(window) = weak.upgrade() else { return };
        match action {
            WindowAction::Close => window.close(),
            WindowAction::Minimize => window.minimize(),
            WindowAction::Maximize if window.is_maximized() => window.unmaximize(),
            WindowAction::Maximize => window.maximize(),
        }
    }));
    let top_handle = gtk::WindowHandle::new();
    top_handle.set_child(Some(&top_bar));

    let right_body = gtk::Box::new(gtk::Orientation::Vertical, space(&tokens, "3"));
    right_body.set_hexpand(true);
    right_body.set_vexpand(true);
    right_body.set_margin_top(space(&tokens, "2"));
    right_body.set_margin_bottom(space(&tokens, "5"));
    let side_margin = space(&tokens, "6");
    right_body.set_margin_start(side_margin);
    right_body.set_margin_end(side_margin);
    let apps = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let start = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let foot = gtk::Box::new(gtk::Orientation::Horizontal, space(&tokens, "3"));
    let switch = gtk::Switch::new();
    switch.set_valign(gtk::Align::Center);
    let switch_label = gtk::Label::new(Some("Show Welcome when I sign in"));
    switch_label.set_hexpand(true);
    switch_label.set_xalign(0.0);
    let done = gtk::Button::with_label("Done");
    done.add_css_class("suggested-action");
    foot.append(&switch);
    foot.append(&switch_label);
    foot.append(&done);
    right_body.append(&heading("Your apps"));
    right_body.append(&apps);
    right_body.append(&heading("Start here"));
    right_body.append(&start);
    let spacer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    spacer.set_vexpand(true);
    right_body.append(&spacer);
    let problem = gtk::Label::new(None);
    problem.add_css_class("error");
    problem.add_css_class("caption");
    problem.set_xalign(0.0);
    problem.set_wrap(true);
    problem.set_visible(false);
    right_body.append(&problem);
    right_body.append(&foot);

    let right_pane = gtk::Box::new(gtk::Orientation::Vertical, 0);
    right_pane.set_hexpand(true);
    right_pane.append(&top_handle);
    right_pane.append(&right_body);

    let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let version = if fixture.is_some() {
        model::version_line(model::fixtures::OS_RELEASE)
    } else {
        machine::version_line()
    };
    root.append(&left_panel(&version, &tokens));
    root.append(&right_pane);
    window.set_content(Some(&root));

    let store = alder_config_gio::Store::open();
    let shell = Rc::new(Shell {
        state: RefCell::new(fixture.clone().unwrap_or_default()),
        version,
        apps,
        start,
        switch,
        problem,
        window: window.clone(),
        tokens,
        store,
        launcher: Box::new(GioLauncher::without_token()),
    });
    let me = Rc::clone(&shell);
    shell
        .switch
        .connect_active_notify(move |s| me.send(Event::ShowToggled(s.is_active())));
    let me = Rc::clone(&shell);
    done.connect_clicked(move |_| me.send(Event::DonePressed));

    shell.send(Event::Started);
    let on = machine::show_at_sign_in(&shell.store);
    shell.send(Event::ShowRead(on));
    if fixture.is_none() {
        shell.refresh_apps();
        let me = Rc::clone(&shell);
        gtk::gio::AppInfoMonitor::get().connect_changed(move |_| me.refresh_apps());
        let me = Rc::clone(&shell);
        gtk::gio::NetworkMonitor::default().connect_network_available_notify(move |_| {
            me.refresh_apps();
        });
        let me = Rc::clone(&shell);
        gtk::gio::NetworkMonitor::default().connect_network_metered_notify(move |_| {
            me.refresh_apps();
        });
        let me = Rc::clone(&shell);
        if let Some(watch) = machine::watch_power(move || me.refresh_apps()) {
            let slot = RefCell::new(Some(watch));
            window.connect_destroy(move |_| {
                slot.take();
            });
        }
    }
    // A restore fixture shows the dialog alone (a screenshot of one window).
    match restore {
        Some(state) => crate::restore_dialog::open_at(&window, Some(state)),
        None => window.present(),
    }
}
