//! The window: the sidebar, the header and the selected page, rebuilt from the model's view after
//! every event. The focused control keeps the focus, by name.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::time::Duration;

use alder_config::Source;
use alder_config::areas::appearance::SCHEMA;
use alder_config::areas::{desk, power as power_area};
use alder_config_gio::{Followed, Store};
use alder_settings_model::displays::{DisplaysCommand, DisplaysEvent};
use alder_settings_model::power::{PowerCommand, PowerEvent, PowerPort, power_report, write_power};
use alder_settings_model::sound::{DeviceId, SoundCommand, SoundEvent, SoundPort};
use alder_settings_model::updates::{UpdatesCommand, UpdatesEvent};
use alder_settings_model::{self as model, Body, Change, Command, Event, Page, State, Wallpaper};
use alder_system::sound::{self as server, Running};
use alder_tokens::Tokens;
use alder_ui::dialogs;
use alder_ui::widgets::{self, WindowAction};
use alder_view::{Action, ActionId, Header, HeaderForm, IconName, Label, RowId, Text, ViewError};
use libadwaita::gtk;
use libadwaita::gtk::prelude::*;
use libadwaita::{self as adw, gio, glib, prelude::*};

use crate::displays as displays_edge;
use crate::machine::Machine as Computer;
use crate::pages::{self, Send};
use crate::power;
use crate::sound::Machine;
use crate::sound_page;
use crate::updates as updates_edge;

struct Screen {
    window: adw::ApplicationWindow,
    tokens: Tokens,
    /// The real configuration, absent for a fixture. Settings edits `appearance.toml`; the
    /// appearance service follows the file and derives the rest.
    store: Option<Store>,
    /// Keeps the page following the file, whoever changes it.
    followed: RefCell<Option<Followed>>,
    state: RefCell<State>,
    sound: SoundLink,
    /// Absent for a fixture and without a system bus.
    power: Option<power::Machine>,
    /// The files, followed while the Power page shows.
    power_files: RefCell<Vec<Followed>>,
    /// Whether the machine's power signals are subscribed: once, for the life of the window.
    watching: Cell<bool>,
    /// Absent for a fixture and without a session bus.
    displays: Option<displays_edge::NightLightLink>,
    /// Whether KWin's Night light signal is subscribed: once, for the life of the window.
    watching_displays: Cell<bool>,
    /// Whether `dev.alderlinux.Update1.Changed` is subscribed: once, for the life of the window.
    watching_updates: Cell<bool>,
    /// Guards against presenting duplicate confirmation dialogs across re-renders.
    dialog_open: Cell<bool>,
    /// The open Wallpaper chooser dialog (`13w`, `13x`), updated in place while open.
    wallpaper_dialog: RefCell<Option<adw::Dialog>>,
}

/// The Sound page's hold on the machine: nothing is held while another page shows.
#[derive(Default)]
struct SoundLink {
    /// Absent for a fixture.
    machine: Option<Machine>,
    changes: RefCell<Option<Running>>,
    meter: RefCell<Option<(DeviceId, Running)>>,
    live: RefCell<Option<Rc<sound_page::Live>>>,
    /// A read is already on its way.
    reading: Cell<bool>,
}

thread_local! {
    /// The open window, for reports that arrive from the sound server's threads.
    static SCREEN: RefCell<Weak<Screen>> = const { RefCell::new(Weak::new()) };
}

/// Runs `f` on the main loop with the window, if it is still there. Callable from any thread.
fn on_screen(f: impl FnOnce(&Rc<Screen>) + std::marker::Send + 'static) {
    glib::idle_add_once(move || {
        let screen = SCREEN.with(|s| s.borrow().upgrade());
        if let Some(screen) = screen {
            f(&screen);
        }
    });
}

/// How long changes are gathered before the server is asked once.
const SETTLE: Duration = Duration::from_millis(60);

/// The sidebar's top line: search, the app's name and the menu. Neither button does anything yet.
fn side_head() -> Result<gtk::Widget, ViewError> {
    let line = gtk::CenterBox::new();
    line.add_css_class("side-head");
    let button = |words: &str, glyph: &str| -> Result<gtk::Button, ViewError> {
        let button = gtk::Button::new();
        button.set_has_frame(false);
        button.add_css_class("alder-tool");
        button.set_valign(gtk::Align::Center);
        button.set_child(Some(&widgets::icon(&IconName::new(glyph)?)));
        button.update_property(&[gtk::accessible::Property::Label(words)]);
        button.set_sensitive(false);
        Ok(button)
    };
    line.set_start_widget(Some(&button("Search settings", "search")?));
    line.set_center_widget(Some(&gtk::Label::new(Some("Settings"))));
    line.set_end_widget(Some(&button("Menu", "menu")?));
    Ok(line.upcast())
}

fn sidebar(view: &alder_view::Sidebar, send: &Send) -> Result<gtk::Widget, ViewError> {
    let send = Rc::clone(send);
    let side = widgets::sidebar(
        view,
        move |id: &RowId| {
            if let Some(page) = Page::from_id(id.as_str()) {
                send(Event::Select(page));
            }
        },
        |_| {},
    );
    let Some(column) = side.downcast_ref::<gtk::Box>() else {
        return Ok(side);
    };
    // Name the rows for the focus, and rule a line between the groups.
    let mut children = Vec::new();
    let mut next = column.first_child();
    while let Some(child) = next {
        next = child.next_sibling();
        children.push(child);
    }
    let mut children = children.into_iter();
    for (index, section) in view.sections().iter().enumerate() {
        let mut last = None;
        for row in &section.rows {
            if let Some(child) = children.next() {
                child.set_widget_name(&format!("page-{}", row.id.as_str()));
                last = Some(child);
            }
        }
        if index.saturating_add(1) < view.sections().len()
            && let Some(last) = last
        {
            let rule = gtk::Separator::new(gtk::Orientation::Horizontal);
            rule.add_css_class("group");
            column.insert_child_after(&rule, Some(&last));
        }
    }
    column.prepend(&side_head()?);
    Ok(side)
}

fn header(title: &str, body: &Body, window: &adw::ApplicationWindow, send: &Send) -> gtk::Widget {
    if let Body::Updates(page) = body {
        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        bar.add_css_class("alder-header");

        let heading = gtk::Label::new(Some(title));
        heading.add_css_class("header-title");
        bar.append(&heading);

        if let Some(meta) = &page.last_checked {
            let note = gtk::Label::new(Some(meta.as_str()));
            note.add_css_class("updates-head-meta");
            bar.append(&note);
        }

        let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        bar.append(&spacer);

        if let (Ok(id), Ok(label), Ok(glyph)) = (
            ActionId::new("check-now"),
            Label::new("Check for updates now"),
            IconName::new("refresh-cw"),
        ) {
            let mut action = Action::new(id, Text::new("Check now"), label).with_icon(glyph);
            if page.checking {
                action = action.disabled();
            }
            let send = Rc::clone(send);
            let on_click: Rc<dyn Fn(&ActionId)> =
                Rc::new(move |_| send(Event::Updates(UpdatesEvent::CheckNow)));
            let check = widgets::button(&action, true, &on_click);
            check.add_css_class("updates-check-btn");
            check.set_widget_name(&pages::focus_name("check-now"));
            bar.append(&check);
        }

        let rule = gtk::Box::new(gtk::Orientation::Vertical, 0);
        rule.add_css_class("alder-rule");
        rule.set_valign(gtk::Align::Center);
        bar.append(&rule);

        let window = window.clone();
        bar.append(&widgets::window_buttons(move |action| match action {
            WindowAction::Minimize => window.minimize(),
            WindowAction::Maximize if window.is_maximized() => window.unmaximize(),
            WindowAction::Maximize => window.maximize(),
            WindowAction::Close => window.close(),
        }));

        let handle = gtk::WindowHandle::new();
        handle.set_child(Some(&bar));
        return handle.upcast();
    }

    let view = Header {
        leading: Vec::new(),
        form: HeaderForm::Title(Text::new("")),
        trailing: Vec::new(),
    };
    let window = window.clone();
    let bar = widgets::header(
        &view,
        |_| {},
        |_| {},
        move |action| match action {
            WindowAction::Minimize => window.minimize(),
            WindowAction::Maximize if window.is_maximized() => window.unmaximize(),
            WindowAction::Maximize => window.maximize(),
            WindowAction::Close => window.close(),
        },
    );
    let label = gtk::Label::new(Some(title));
    label.add_css_class("header-title");
    label.set_halign(gtk::Align::Center);
    label.set_can_target(false);
    let over = gtk::Overlay::new();
    over.set_child(Some(&bar));
    over.add_overlay(&label);
    // The bar is the window's handle.
    let handle = gtk::WindowHandle::new();
    handle.set_child(Some(&over));
    handle.upcast()
}

fn find(widget: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if widget.widget_name() == name {
        return Some(widget.clone());
    }
    let mut next = widget.first_child();
    while let Some(child) = next {
        if let Some(found) = find(&child, name) {
            return Some(found);
        }
        next = child.next_sibling();
    }
    None
}

/// The control with the focus: the nearest named widget at or above it.
fn focused(window: &adw::ApplicationWindow) -> Option<String> {
    let mut at = gtk::prelude::GtkWindowExt::focus(window);
    while let Some(widget) = at {
        let name = widget.widget_name();
        if name.starts_with("page-") || name.starts_with(pages::FOCUS) {
            return Some(name.to_string());
        }
        at = widget.parent();
    }
    None
}

impl Screen {
    fn render(self: &Rc<Self>) -> Result<(), ViewError> {
        let view = model::view(&self.state.borrow())?;
        let weak = Rc::downgrade(self);
        // Off the signal that asked: the widgets it came from are about to be replaced.
        let send: Send = Rc::new(move |event| {
            let weak = weak.clone();
            glib::idle_add_local_once(move || {
                if let Some(screen) = weak.upgrade() {
                    screen.apply(event);
                }
            });
        });
        // The same Sound page with other numbers keeps its widgets.
        if let Body::Sound(page) = &view.body
            && self
                .sound
                .live
                .borrow()
                .as_ref()
                .is_some_and(|l| l.fits(page))
        {
            return Ok(());
        }
        let (content, live) = pages::content(&view.body, &self.tokens, &send);
        let side = sidebar(&view.sidebar, &send)?;
        let frame = widgets::app_window(
            Some(&side),
            &header(view.title.as_str(), &view.body, &self.window, &send),
            &content,
        );
        frame.add_css_class("settings");
        *self.sound.live.borrow_mut() = live.map(Rc::new);
        let had = focused(&self.window);
        self.window.set_content(Some(&frame));
        if self.wallpaper_dialog.borrow().is_none()
            && let Some(widget) = had.as_deref().and_then(|name| find(&frame, name))
        {
            widget.grab_focus();
        }
        self.sync_wallpaper_dialog(&view.body, had.as_deref(), &send);
        if let Body::Updates(page) = &view.body
            && let Some(confirm) = &page.confirm
            && !self.dialog_open.replace(true)
        {
            let weak = Rc::downgrade(self);
            dialogs::present_confirm(&self.window, confirm, move |id| {
                if let Some(screen) = weak.upgrade() {
                    screen.dialog_open.set(false);
                    let event = match id.as_str() {
                        "confirm-rollback" => UpdatesEvent::ConfirmRollback,
                        "confirm-firmware" => UpdatesEvent::ConfirmFirmwareUpdate,
                        _ => UpdatesEvent::CancelDialog,
                    };
                    screen.apply(Event::Updates(event));
                }
            });
        }
        Ok(())
    }

    /// Presents, updates in place, or closes the Wallpaper chooser dialog (`13w`, `13x`) to match
    /// the model's view.
    fn sync_wallpaper_dialog(self: &Rc<Self>, body: &Body, had: Option<&str>, send: &Send) {
        if let Body::Appearance(page) = body
            && let Some(chooser) = &page.wallpaper.chooser
        {
            let content = pages::wallpaper_dialog(page, chooser, &self.tokens, send);
            let existing = self.wallpaper_dialog.borrow().clone();
            if let Some(dialog) = existing {
                dialog.set_child(Some(&content));
                if let Some(widget) = had.and_then(|name| find(&content, name)) {
                    widget.grab_focus();
                }
                return;
            }
            let width = (self.tokens.app("settings-clamp").unwrap_or(700.0)
                + self.tokens.app("dlg-pad").unwrap_or(20.0))
            .round() as i32;
            let dialog = adw::Dialog::builder()
                .title(chooser.title.as_str())
                .content_width(width)
                .can_close(true)
                .build();
            dialog.set_child(Some(&content));
            let weak = Rc::downgrade(self);
            dialog.connect_closed(move |_| {
                if let Some(screen) = weak.upgrade() {
                    screen.wallpaper_dialog.borrow_mut().take();
                    let weak = Rc::downgrade(&screen);
                    glib::idle_add_local_once(move || {
                        if let Some(screen) = weak.upgrade() {
                            screen.apply(Event::CloseWallpaperChooser);
                        }
                    });
                }
            });
            *self.wallpaper_dialog.borrow_mut() = Some(dialog.clone());
            dialog.present(Some(&self.window));
        } else {
            let dialog = self.wallpaper_dialog.borrow_mut().take();
            if let Some(dialog) = dialog {
                dialog.close();
            }
        }
    }

    /// Takes an event, does what it asks, and redraws if anything the window shows moved (a
    /// report that says nothing new must not close an open menu).
    fn apply(self: &Rc<Self>, event: Event) {
        let level = matches!(event, Event::Sound(SoundEvent::Level(_)));
        let heard = matches!(event, Event::Sound(SoundEvent::Heard(_)));
        let selected = matches!(event, Event::Select(_));
        let before = self.state.borrow().clone();
        self.advance(event);
        if level {
            self.show_sound(|live, page| live.show_level(page));
            return;
        }
        if *self.state.borrow() != before
            && let Err(error) = self.render()
        {
            tracing::error!(%error, "cannot draw Settings");
        }
        // Sliders follow the machine only when it speaks, so a drag is never pulled back.
        if heard {
            self.show_sound(|live, page| live.show(page));
        }
        if selected {
            self.hold_sound();
            self.hold_power();
            self.hold_displays();
            self.hold_updates();
        }
        self.hold_meter();
    }

    /// Reads Night light state from `kwinrc` and KWin D-Bus, and subscribes to KWin Night light
    /// signals once for the life of the window so Quick Settings and Settings stay in sync.
    fn hold_displays(self: &Rc<Self>) {
        if self.store.is_none() {
            return;
        }
        let page = self.state.borrow().page();
        if page != Page::Displays {
            return;
        }
        if let Some(link) = &self.displays
            && !self.watching_displays.replace(true)
        {
            link.watch(|| on_screen(|screen| screen.read_displays()));
        }
        self.read_displays();
    }

    fn read_displays(self: &Rc<Self>) {
        if self.store.is_none() {
            return;
        }
        let page = self.state.borrow().page();
        if page != Page::Displays {
            return;
        }
        let heard = match &self.displays {
            Some(link) => link.read(),
            None => alder_settings_model::displays::NightLightHeard {
                config: displays_edge::read_kwinrc_config(),
                live: None,
            },
        };
        let changed = self.state.borrow().displays().heard() != Some(&heard);
        if changed {
            self.apply(Event::Displays(DisplaysEvent::Heard(heard)));
        }
    }

    /// Subscribes to `dev.alderlinux.Update1.Changed` once for the life of the window.
    fn hold_updates(self: &Rc<Self>) {
        if self.store.is_none() {
            return;
        }
        let page = self.state.borrow().page();
        if page != Page::SystemUpdates {
            return;
        }
        if !self.watching_updates.replace(true) {
            updates_edge::watch_updates(|| {
                if let Err(error) = alder_ui::tasks::spawn_thread("settings-updates", || {
                    let snap = updates_edge::read_snapshot();
                    on_screen(move |screen| {
                        screen.apply(Event::Updates(UpdatesEvent::Snapshot(Box::new(snap))));
                    });
                }) {
                    tracing::warn!(%error, "cannot start update snapshot worker");
                }
            });
        }
    }

    /// Reads the machine and the files for the Power page, and follows both while it shows.
    fn hold_power(self: &Rc<Self>) {
        let (Some(machine), Some(store)) = (&self.power, &self.store) else {
            return;
        };
        if self.state.borrow().page() != Page::Power {
            self.power_files.borrow_mut().clear();
            return;
        }
        if !self.power_files.borrow().is_empty() {
            return;
        }
        for schema in [&power_area::SCHEMA, &desk::SCHEMA] {
            let followed = store.follow(schema, |_| on_screen(|screen| screen.read_files()));
            self.power_files.borrow_mut().push(followed);
        }
        if !self.watching.replace(true) {
            machine.0.watch(|| on_screen(|screen| screen.read_power()));
        }
        self.read_power();
        self.read_files();
    }

    fn read_power(self: &Rc<Self>) {
        let Some(machine) = &self.power else {
            return;
        };
        if self.state.borrow().page() != Page::Power {
            return;
        }
        let heard = machine.read();
        let changed = self.state.borrow().power().heard() != Some(&heard);
        if changed {
            self.apply(Event::Power(PowerEvent::Heard(heard)));
        }
    }

    fn read_files(self: &Rc<Self>) {
        let Some(store) = &self.store else {
            return;
        };
        if self.state.borrow().page() == Page::Power {
            self.apply(Event::Power(power_report(store)));
        }
    }

    fn show_sound(&self, show: impl FnOnce(&sound_page::Live, &model::sound::Sound)) {
        let live = self.sound.live.borrow().clone();
        let Some(live) = live else {
            return;
        };
        let view = model::view(&self.state.borrow());
        if let Ok(view) = view
            && let Body::Sound(page) = &view.body
        {
            show(&live, page);
        }
    }

    /// Listens to the sound server while the Sound page shows.
    fn hold_sound(self: &Rc<Self>) {
        if self.sound.machine.is_none() {
            return;
        }
        if self.state.borrow().page() != Page::Sound {
            self.sound.changes.take();
            return;
        }
        if self.sound.changes.borrow().is_none() {
            *self.sound.changes.borrow_mut() =
                server::subscribe(|| on_screen(|screen| screen.read_sound()));
            self.read_sound();
        }
    }

    /// Measures the microphone the model says may be measured.
    fn hold_meter(&self) {
        let wanted = {
            let state = self.state.borrow();
            (self.sound.machine.is_some() && state.page() == Page::Sound)
                .then(|| state.sound().meter().cloned())
                .flatten()
        };
        let mut meter = self.sound.meter.borrow_mut();
        if meter.as_ref().map(|(id, _)| id) == wanted.as_ref() {
            return;
        }
        *meter = None;
        *meter = wanted.and_then(|id| {
            let running = server::listen(|level| {
                on_screen(move |screen| {
                    screen.apply(Event::Sound(SoundEvent::Level(level)));
                });
            })?;
            Some((id, running))
        });
    }

    /// Asks the sound server soon, once for however many changes arrive meanwhile.
    fn read_sound(self: &Rc<Self>) {
        if self.sound.reading.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(SETTLE, move || {
            let Some(screen) = weak.upgrade() else {
                return;
            };
            screen.sound.reading.set(false);
            let Some(machine) = &screen.sound.machine else {
                return;
            };
            if screen.state.borrow().page() == Page::Sound {
                let heard = machine.read();
                screen.apply(Event::Sound(SoundEvent::Heard(heard)));
            }
        });
    }

    fn advance(self: &Rc<Self>, event: Event) {
        let (next, command) = model::step(self.state.borrow().clone(), event);
        *self.state.borrow_mut() = next;
        self.carry_out(command);
    }

    /// Follows the file: an editor, quick settings or a dotfiles tool moves the controls.
    fn follow(self: &Rc<Self>) {
        let Some(store) = &self.store else {
            return;
        };
        let weak = Rc::downgrade(self);
        let followed = store.follow(&SCHEMA, move |_| {
            if let Some(screen) = weak.upgrade()
                && let Some(store) = &screen.store
            {
                let event = model::report(store);
                screen.apply(event);
            }
        });
        *self.followed.borrow_mut() = Some(followed);
        // What changed between the first read and the watch.
        self.apply(model::report(store));
    }

    /// Asks for a picture through the system's file chooser.
    fn choose_picture(self: &Rc<Self>) {
        let images = gtk::FileFilter::new();
        images.set_name(Some("Pictures"));
        images.add_pixbuf_formats();
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&images);
        let dialog = gtk::FileDialog::builder()
            .title("Choose a picture")
            .filters(&filters)
            .modal(true)
            .build();
        let weak = Rc::downgrade(self);
        dialog.open(Some(&self.window), gio::Cancellable::NONE, move |result| {
            // Cancelling is an error here, and nothing to say.
            let Ok(file) = result else {
                return;
            };
            let Some(path) = file.path().and_then(|p| p.to_str().map(str::to_owned)) else {
                tracing::warn!("the picture has no path that can be written down");
                return;
            };
            if let Some(screen) = weak.upgrade() {
                screen.apply(Event::Choose(Change::Wallpaper(Wallpaper::File(path))));
            }
        });
    }

    fn open_settings_folder(&self) {
        let Some(store) = &self.store else {
            return;
        };
        let folder = store.dir(Source::User).to_path_buf();
        // A fresh home has none yet; an empty one is what "plain text in here" means.
        if let Err(error) = std::fs::create_dir_all(&folder) {
            tracing::warn!(%error, "cannot make the settings folder");
        }
        let file = gio::File::for_path(folder);
        gtk::FileLauncher::new(Some(&file)).launch(
            Some(&self.window),
            gio::Cancellable::NONE,
            |result| {
                if let Err(error) = result {
                    tracing::warn!(%error, "cannot open the settings folder");
                }
            },
        );
    }

    /// Opens KDE's module for a page Alder has not written.
    fn open_module(self: &Rc<Self>, page: Page, module: &'static str) {
        match std::process::Command::new("kcmshell6")
            .args(module.split(' '))
            .spawn()
        {
            Ok(mut child) => {
                // Reaped when it is closed.
                if let Err(error) = alder_ui::tasks::spawn_thread("settings-kcmshell6", move || {
                    if let Err(error) = child.wait() {
                        tracing::warn!(%error, "waiting for kcmshell6");
                    }
                }) {
                    tracing::warn!(%error, "cannot start kcmshell6 waiter");
                }
            }
            Err(error) => {
                tracing::warn!(%error, module, "cannot start kcmshell6");
                self.advance(Event::ModuleFailed(page));
            }
        }
    }

    fn carry_out(self: &Rc<Self>, command: Command) {
        match command {
            Command::None => {}
            Command::Power(PowerCommand::Mode(mode)) => {
                let Some(machine) = &self.power else {
                    return;
                };
                machine.set_mode(mode);
                // The daemon signals the change; ask anyway, in case it refused.
                let weak = Rc::downgrade(self);
                glib::idle_add_local_once(move || {
                    if let Some(screen) = weak.upgrade() {
                        screen.read_power();
                    }
                });
            }
            Command::Power(PowerCommand::Write(setting)) => {
                // A fixture has no files.
                let Some(store) = &self.store else {
                    return;
                };
                let wrote = write_power(store, setting);
                let weak = Rc::downgrade(self);
                glib::idle_add_local_once(move || {
                    if let Some(screen) = weak.upgrade() {
                        // What the file holds now first, then what went wrong, which it keeps.
                        screen.read_files();
                        screen.apply(Event::Power(wrote));
                    }
                });
            }
            Command::Sound(command) => {
                // A fixture has no machine: its page changes nothing.
                let Some(machine) = &self.sound.machine else {
                    return;
                };
                machine.apply(&command);
                if matches!(command, SoundCommand::PlayTone(_)) && !machine.playing() {
                    let weak = Rc::downgrade(self);
                    glib::idle_add_local_once(move || {
                        if let Some(screen) = weak.upgrade() {
                            screen.apply(Event::Sound(SoundEvent::ToneEnded));
                        }
                    });
                }
                self.read_sound();
            }
            Command::Displays(DisplaysCommand::Read) => {
                self.hold_displays();
            }
            Command::Displays(DisplaysCommand::Apply(cfg)) => {
                if self.store.is_none() {
                    return;
                }
                let result = match &self.displays {
                    Some(link) => link.apply(&cfg),
                    None => displays_edge::write_kwinrc_config(&cfg),
                };
                if let Err(reason) = result {
                    tracing::warn!(%reason, "Night light could not be saved");
                    self.advance(Event::Displays(DisplaysEvent::SaveFailed(reason)));
                }
            }
            Command::Displays(DisplaysCommand::OpenKscreen) => {
                self.open_module(Page::Displays, "kcm_kscreen");
            }
            Command::Write(change) => {
                if let Some(store) = &self.store {
                    let answer = model::write(store, &change);
                    if let Event::Wrote(_, Err(error)) = &answer {
                        tracing::warn!(?change, ?error, "appearance.toml was not changed");
                    }
                    self.advance(answer);
                }
            }
            Command::Read => {
                if let Some(store) = &self.store {
                    let event = model::report(store);
                    self.advance(event);
                }
            }
            Command::OpenInEditor(path) => {
                let file = gio::File::for_path(PathBuf::from(path));
                gtk::FileLauncher::new(Some(&file)).launch(
                    Some(&self.window),
                    gio::Cancellable::NONE,
                    |result| {
                        if let Err(error) = result {
                            tracing::warn!(%error, "cannot open the file");
                        }
                    },
                );
            }
            Command::ShowInFiles(path) => {
                let file = gio::File::for_path(PathBuf::from(path));
                gtk::FileLauncher::new(Some(&file)).open_containing_folder(
                    Some(&self.window),
                    gio::Cancellable::NONE,
                    |result| {
                        if let Err(error) = result {
                            tracing::warn!(%error, "cannot show the file");
                        }
                    },
                );
            }
            Command::OpenWallpaper => self.choose_picture(),
            // A fixture already holds its machine.
            Command::ReadMachine => {
                if self.store.is_some() {
                    self.advance(Event::MachineRead(model::Machine::read(&Computer)));
                }
            }
            Command::OpenSettingsFolder => self.open_settings_folder(),
            Command::OpenModule(page, module) => self.open_module(page, module),
            Command::Updates(cmd) => self.carry_out_updates(cmd),
        }
    }

    fn carry_out_updates(self: &Rc<Self>, command: UpdatesCommand) {
        match command {
            UpdatesCommand::Refresh => {
                // Fixtures keep their own deterministic snapshot.
                if self.store.is_none() {
                    return;
                }
                let prefs = updates_edge::load_preferences();
                self.advance(Event::Updates(UpdatesEvent::PreferencesLoaded(prefs)));
                if let Err(error) = alder_ui::tasks::spawn_thread("settings-updates", || {
                    let snap = updates_edge::read_snapshot();
                    on_screen(move |screen| {
                        screen.apply(Event::Updates(UpdatesEvent::Snapshot(Box::new(snap))));
                    });
                }) {
                    tracing::warn!(%error, "cannot start update snapshot worker");
                }
            }
            UpdatesCommand::CheckNow => {
                if self.store.is_none() {
                    return;
                }
                if let Err(error) = alder_ui::tasks::spawn_thread("settings-updates", || {
                    match updates_edge::check_now() {
                        Ok(snap) => on_screen(move |screen| {
                            screen.apply(Event::Updates(UpdatesEvent::Snapshot(Box::new(snap))));
                        }),
                        Err(msg) => on_screen(move |screen| {
                            screen.apply(Event::Updates(UpdatesEvent::CheckFailed(msg)));
                        }),
                    }
                }) {
                    tracing::warn!(%error, "cannot start update check worker");
                }
            }
            UpdatesCommand::Restart => {
                if self.store.is_none() {
                    return;
                }
                if let Err(error) = alder_ui::tasks::spawn_thread("settings-updates", || {
                    if let Err(error) = updates_edge::restart() {
                        tracing::warn!(%error, "restart failed");
                    }
                }) {
                    tracing::warn!(%error, "cannot start restart worker");
                }
            }
            UpdatesCommand::Rollback => {
                if self.store.is_none() {
                    self.advance(Event::Updates(UpdatesEvent::RollbackQueued));
                    return;
                }
                if let Err(error) = alder_ui::tasks::spawn_thread("settings-updates", || {
                    match updates_edge::rollback() {
                        Ok(snap) => on_screen(move |screen| {
                            screen.apply(Event::Updates(UpdatesEvent::Snapshot(Box::new(snap))));
                        }),
                        Err(msg) => on_screen(move |screen| {
                            screen.apply(Event::Updates(UpdatesEvent::RollbackFailed(msg)));
                        }),
                    }
                }) {
                    tracing::warn!(%error, "cannot start rollback worker");
                }
            }
            UpdatesCommand::CancelRollback => {
                if self.store.is_none() {
                    self.advance(Event::Updates(UpdatesEvent::RollbackCancelled(None)));
                    return;
                }
                if let Err(error) = alder_ui::tasks::spawn_thread("settings-updates", || {
                    match updates_edge::cancel_rollback() {
                        Ok(snap) => on_screen(move |screen| {
                            screen.apply(Event::Updates(UpdatesEvent::RollbackCancelled(Some(
                                Box::new(snap),
                            ))));
                        }),
                        Err(msg) => on_screen(move |screen| {
                            screen.apply(Event::Updates(UpdatesEvent::CancelRollbackFailed(msg)));
                        }),
                    }
                }) {
                    tracing::warn!(%error, "cannot start cancel-rollback worker");
                }
            }
            UpdatesCommand::SavePreferences(prefs) => {
                if self.store.is_none() {
                    return;
                }
                updates_edge::save_preferences(&prefs);
            }
            UpdatesCommand::UpdateFirmware => {
                if self.store.is_none() {
                    self.advance(Event::Updates(UpdatesEvent::FirmwareUpdated(Ok(
                        "All device firmware is up to date".to_owned(),
                    ))));
                    return;
                }
                if let Err(error) = alder_ui::tasks::spawn_thread("settings-updates", || {
                    let result = updates_edge::update_firmware();
                    on_screen(move |screen| {
                        screen.apply(Event::Updates(UpdatesEvent::FirmwareUpdated(result)));
                    });
                }) {
                    tracing::warn!(%error, "cannot start firmware update worker");
                }
            }
        }
    }
}

/// Hands the open window an event from outside: a door.
pub fn deliver(event: Event) {
    let screen = SCREEN.with(|s| s.borrow().upgrade());
    if let Some(screen) = screen {
        screen.apply(event);
    }
}

/// Opens the window showing `state`; `store` is the machine's, or none for a fixture.
pub fn open(
    app: &adw::Application,
    state: State,
    store: Option<Store>,
    tokens: Tokens,
) -> Result<(), ViewError> {
    let size = |name| tokens.app(name).map_or(-1, |v| v.round() as i32);
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Settings")
        .default_width(size("settings-width"))
        .default_height(size("settings-height"))
        .build();
    let screen = Rc::new(Screen {
        window: window.clone(),
        tokens,
        sound: SoundLink {
            machine: store.is_some().then(Machine::default),
            ..SoundLink::default()
        },
        power: store
            .is_some()
            .then(alder_system::System::connect)
            .flatten()
            .map(power::Machine),
        power_files: RefCell::default(),
        watching: Cell::new(false),
        displays: store
            .is_some()
            .then(displays_edge::NightLightLink::connect)
            .flatten(),
        watching_displays: Cell::new(false),
        watching_updates: Cell::new(false),
        dialog_open: Cell::new(false),
        wallpaper_dialog: RefCell::new(None),
        store,
        followed: RefCell::new(None),
        state: RefCell::new(state),
    });
    SCREEN.with(|s| *s.borrow_mut() = Rc::downgrade(&screen));
    screen.render()?;
    screen.show_sound(|live, page| live.show(page));
    screen.hold_sound();
    screen.follow();
    screen.apply(Event::Started);
    screen.hold_power();
    screen.hold_displays();
    screen.hold_updates();
    // The window keeps its screen: the widgets hold only weak links to it. The stylesheet
    // alone follows a change of scheme, so nothing here is drawn again for one.
    let held = RefCell::new(Some(screen));
    window.connect_destroy(move |_| {
        held.borrow_mut().take();
    });
    window.present();
    Ok(())
}
