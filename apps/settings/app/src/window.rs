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
use alder_settings_model::bluetooth::{BluetoothCommand, BluetoothEvent};
use alder_settings_model::displays::{self as screens, DisplaysCommand, DisplaysEvent};
use alder_settings_model::network::{NetworkCommand, NetworkEvent, NetworkPort};
use alder_settings_model::power::{PowerCommand, PowerEvent, PowerPort, power_report, write_power};
use alder_settings_model::sound::{DeviceId, SoundCommand, SoundEvent, SoundPort};
use alder_settings_model::{self as model, Body, Change, Command, Event, Page, State, Wallpaper};
use alder_system::sound::{self as server, Running};
use alder_tokens::Tokens;
use alder_ui::widgets::{self, WindowAction};
use alder_view::{Header, HeaderForm, IconName, RowId, Text, ViewError};
use libadwaita::gtk;
use libadwaita::gtk::prelude::*;
use libadwaita::{self as adw, gio, glib, prelude::*};

use crate::bluetooth;
use crate::bluetooth_page;
use crate::displays;
use crate::displays_page;
use crate::machine::Machine as Computer;
use crate::network::{self, Answer};
use crate::network_sheet;
use crate::pages::{self, Send};
use crate::power;
use crate::sound::Machine;
use crate::sound_page;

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
    network: NetworkLink,
    bluetooth: BluetoothLink,
    /// The page last drawn, whose scroll position the next drawing keeps.
    drawn: Cell<Option<Page>>,
    displays: DisplaysLink,
    /// Absent for a fixture and without a system bus.
    power: Option<power::Machine>,
    /// The files, followed while the Power page shows.
    power_files: RefCell<Vec<Followed>>,
    /// Whether the machine's power signals are subscribed: once, for the life of the window.
    watching: Cell<bool>,
}

/// The Displays page's hold on the machine and its open question.
#[derive(Default)]
struct DisplaysLink {
    /// Absent for a fixture.
    machine: Option<displays::Machine>,
    question: RefCell<Option<displays_page::Question>>,
    /// The countdown, while a question is open.
    ticking: RefCell<Option<glib::SourceId>>,
    /// Whether the monitors are followed: once, for the life of the window.
    watching: Cell<bool>,
    /// The page as drawn, without its question.
    drawn: RefCell<Option<screens::Displays>>,
}

/// The Sound page's hold on the machine: nothing is held while another page shows.
#[derive(Default)]
struct SoundLink {
    /// Absent for a fixture.
    machine: Option<Machine>,
    changes: RefCell<Option<Running>>,
    meter: RefCell<Option<(DeviceId, Running)>>,
    live: RefCell<Option<sound_page::Live>>,
    /// A read is already on its way.
    reading: Cell<bool>,
}

/// The Network page's hold on the machine, and its sheet.
#[derive(Default)]
struct NetworkLink {
    /// Absent for a fixture and without a system bus.
    machine: Option<Rc<network::Machine>>,
    /// Whether NetworkManager's signals are subscribed: once, for the life of the window.
    watching: Cell<bool>,
    /// A read is already on its way.
    reading: Cell<bool>,
    /// Asks the radio to look around while the page shows.
    scanning: RefCell<Option<glib::SourceId>>,
    sheet: RefCell<Option<network_sheet::Live>>,
}

/// The Bluetooth page's hold on the machine, and its sheet.
#[derive(Default)]
struct BluetoothLink {
    /// Absent for a fixture and without a system bus.
    machine: Option<bluetooth::Machine>,
    /// The page was the one showing when last looked at.
    shown: Cell<bool>,
    /// A read is already on its way.
    reading: Cell<bool>,
    sheet: RefCell<Option<bluetooth_page::Live>>,
}

/// How often the radio is asked to look while the Network page shows.
const SCAN: Duration = Duration::from_secs(15);

thread_local! {
    /// The open window, for reports that arrive from the sound server's threads.
    static SCREEN: RefCell<Weak<Screen>> = const { RefCell::new(Weak::new()) };
}

/// Runs `f` on the main loop with the window, if it is still there. Callable from any thread.
fn on_screen(f: impl FnOnce(&Rc<Screen>) + std::marker::Send + 'static) {
    glib::idle_add_once(move || {
        if let Some(screen) = SCREEN.with(|s| s.borrow().upgrade()) {
            f(&screen);
        }
    });
}

/// What BlueZ's side says arrives on a later turn of the main loop: a command in progress holds
/// nothing the answer needs.
fn bluetooth_answer() -> bluetooth::Answer {
    Rc::new(|event| {
        glib::idle_add_local_once(move || {
            if let Some(screen) = SCREEN.with(|s| s.borrow().upgrade()) {
                screen.apply(Event::Bluetooth(event));
                screen.read_bluetooth();
            }
        });
    })
}

/// Longer than [`SETTLE`]: a discovery reports many devices a second.
const SETTLE_DEVICES: Duration = Duration::from_millis(500);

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

/// The header of a page: its name, the window's buttons and, on a page inside a page, the way
/// back.
fn header(
    title: &str,
    back: Option<Box<dyn Fn()>>,
    window: &adw::ApplicationWindow,
) -> gtk::Widget {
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
    if let Some(back) = back {
        let button = gtk::Button::new();
        button.add_css_class("arrow");
        button.add_css_class("back");
        button.set_halign(gtk::Align::Start);
        button.set_valign(gtk::Align::Center);
        button.set_widget_name(&pages::focus_name("back"));
        button.set_child(Some(&pages::icon("chevron-left")));
        button.update_property(&[gtk::accessible::Property::Label("Back")]);
        button.connect_clicked(move |_| back());
        over.add_overlay(&button);
    }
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
        // The question counts down over a page that stays as it is.
        if let Body::Displays(page) = &view.body {
            self.show_question(page.ask.as_ref(), &send);
            let mut shape = (**page).clone();
            shape.ask = None;
            if self.displays.drawn.borrow().as_ref() == Some(&shape) {
                return Ok(());
            }
            *self.displays.drawn.borrow_mut() = Some(shape);
        } else {
            self.show_question(None, &send);
            self.displays.drawn.take();
        }
        let page = self.state.borrow().page();
        let scrolled = (self.drawn.replace(Some(page)) == Some(page))
            .then(|| self.scroll_position())
            .flatten();
        let (content, live) = pages::content(&view.body, &self.tokens, &send);
        let side = sidebar(&view.sidebar, &send)?;
        // A page of one profile or device under the list: its title, and the way back.
        let inner = match &view.body {
            Body::Network(page) => page.detail.as_ref().map(|d| {
                let back = Event::Network(NetworkEvent::Back);
                (d.title.as_str(), back)
            }),
            // The device's own page names it; the header keeps the page's name.
            Body::Bluetooth(page) => page.detail.as_ref().map(|_| {
                let back = Event::Bluetooth(BluetoothEvent::Back);
                (view.title.as_str(), back)
            }),
            Body::Appearance(_)
            | Body::Sound(_)
            | Body::Power(_)
            | Body::Displays(_)
            | Body::About(_)
            | Body::Elsewhere(_)
            | Body::Empty(_) => None,
        };
        let title = inner
            .as_ref()
            .map_or(view.title.as_str(), |(title, _)| title);
        let back = inner.map(|(_, event)| {
            let send = Rc::clone(&send);
            Box::new(move || send(event.clone())) as Box<dyn Fn()>
        });
        let frame = widgets::app_window(Some(&side), &header(title, back, &self.window), &content);
        frame.add_css_class("settings");
        *self.sound.live.borrow_mut() = live;
        let had = focused(&self.window);
        self.window.set_content(Some(&frame));
        if let Some(widget) = had.and_then(|name| find(&frame, &name)) {
            widget.grab_focus();
        }
        if let Some(value) = scrolled
            && let Some(scroll) =
                find(&frame, pages::SCROLL).and_then(|w| w.downcast::<gtk::ScrolledWindow>().ok())
        {
            // Once the new column has its height.
            glib::idle_add_local_once(move || scroll.vadjustment().set_value(value));
        }
        self.sheet(&view.body, &send);
        Ok(())
    }

    fn scroll_position(&self) -> Option<f64> {
        let content = self.window.content()?;
        let scroll = find(&content, pages::SCROLL)?;
        let scroll = scroll.downcast::<gtk::ScrolledWindow>().ok()?;
        Some(scroll.vadjustment().value())
    }

    /// Puts up, rewords or takes down the sheet the view asks for.
    fn sheet(&self, body: &Body, send: &Send) {
        self.bluetooth_sheet(body, send);
        let wanted = match body {
            Body::Network(page) => page.sheet.as_ref(),
            Body::Bluetooth(_) => None,
            Body::Appearance(_)
            | Body::Sound(_)
            | Body::Power(_)
            | Body::Displays(_)
            | Body::About(_)
            | Body::Elsewhere(_)
            | Body::Empty(_) => None,
        };
        let held = self.network.sheet.borrow_mut().take();
        let next = match (held, wanted) {
            (Some(mut live), Some(sheet)) if live.fits(sheet) => {
                live.show(sheet);
                Some(live)
            }
            (held, wanted) => {
                if let Some(live) = held {
                    live.close();
                }
                wanted.map(|sheet| network_sheet::present(sheet, &self.window, &self.tokens, send))
            }
        };
        *self.network.sheet.borrow_mut() = next;
    }

    fn bluetooth_sheet(&self, body: &Body, send: &Send) {
        let wanted = match body {
            Body::Bluetooth(page) => page.sheet.as_ref(),
            Body::Appearance(_)
            | Body::Network(_)
            | Body::Sound(_)
            | Body::Power(_)
            | Body::Displays(_)
            | Body::About(_)
            | Body::Elsewhere(_)
            | Body::Empty(_) => None,
        };
        let held = self.bluetooth.sheet.borrow_mut().take();
        let next = match (held, wanted) {
            (Some(live), Some(sheet)) if live.fits(sheet) => Some(live),
            (held, wanted) => {
                if let Some(live) = held {
                    live.close();
                }
                wanted.map(|sheet| bluetooth_page::present(sheet, &self.window, &self.tokens, send))
            }
        };
        *self.bluetooth.sheet.borrow_mut() = next;
    }

    /// Looks for devices and follows BlueZ while the Bluetooth page shows.
    fn hold_bluetooth(self: &Rc<Self>) {
        let Some(machine) = &self.bluetooth.machine else {
            return;
        };
        if self.state.borrow().page() != Page::Bluetooth {
            if self.bluetooth.shown.replace(false) {
                machine.stop_looking();
            }
            return;
        }
        self.bluetooth.shown.set(true);
        machine.watch(|| on_screen(|screen| screen.read_bluetooth()));
        machine.look();
        self.read_bluetooth();
    }

    /// Asks BlueZ soon, once for however many signals arrive meanwhile.
    fn read_bluetooth(self: &Rc<Self>) {
        if self.bluetooth.reading.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(SETTLE_DEVICES, move || {
            let Some(screen) = weak.upgrade() else {
                return;
            };
            screen.bluetooth.reading.set(false);
            if let Some(machine) = &screen.bluetooth.machine
                && screen.state.borrow().page() == Page::Bluetooth
            {
                // No answer in time says nothing; the next signal asks again.
                if let Some(heard) = machine.read()
                    && screen.state.borrow().bluetooth().heard() != Some(&heard)
                {
                    screen.apply(Event::Bluetooth(BluetoothEvent::Heard(heard)));
                }
            }
        });
    }

    fn bluetooth_command(self: &Rc<Self>, command: BluetoothCommand) {
        // A fixture has no machine: its page changes nothing.
        let Some(machine) = self.bluetooth.machine.clone() else {
            return;
        };
        if let BluetoothCommand::SendFile(device) = command {
            let dialog = gtk::FileDialog::builder()
                .title("Send a file")
                .modal(true)
                .build();
            dialog.open(Some(&self.window), gio::Cancellable::NONE, move |result| {
                // Cancelling is an error here, and nothing to say.
                if let Some(path) = result.ok().and_then(|file| file.path()) {
                    machine.send(&device, &path);
                }
            });
            return;
        }
        machine.run(&command);
        // A newly switched-on adapter starts looking.
        if command == BluetoothCommand::Power(true) {
            machine.look();
        }
        self.read_bluetooth();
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
            self.hold_network();
            self.hold_bluetooth();
            self.hold_displays();
        }
        self.hold_countdown();
        self.hold_meter();
    }

    /// Reads NetworkManager for the Network page, follows it, and looks around while it shows.
    fn hold_network(self: &Rc<Self>) {
        let Some(machine) = &self.network.machine else {
            return;
        };
        if self.state.borrow().page() != Page::Network {
            if let Some(source) = self.network.scanning.take() {
                source.remove();
            }
            return;
        }
        if !self.network.watching.replace(true) {
            machine.watch(|| on_screen(|screen| screen.read_network()));
        }
        if self.network.scanning.borrow().is_none() {
            machine.scan();
            let scanner = Rc::clone(machine);
            let source = glib::timeout_add_local(SCAN, move || {
                scanner.scan();
                glib::ControlFlow::Continue
            });
            *self.network.scanning.borrow_mut() = Some(source);
        }
        self.read_network();
    }

    /// Asks NetworkManager soon, once for however many signals arrive meanwhile.
    fn read_network(self: &Rc<Self>) {
        if self.network.reading.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(SETTLE, move || {
            let Some(screen) = weak.upgrade() else {
                return;
            };
            screen.network.reading.set(false);
            if let Some(machine) = &screen.network.machine
                && screen.state.borrow().page() == Page::Network
            {
                let heard = machine.read();
                if screen.state.borrow().network().heard() != Some(&heard) {
                    screen.apply(Event::Network(NetworkEvent::Heard(heard)));
                }
            }
        });
    }

    fn network_command(self: &Rc<Self>, command: NetworkCommand) {
        // A fixture has no machine: its page changes nothing.
        let Some(machine) = self.network.machine.clone() else {
            return;
        };
        let weak = Rc::downgrade(self);
        let answer: Answer = Rc::new(move |event| {
            let weak = weak.clone();
            glib::idle_add_local_once(move || {
                if let Some(screen) = weak.upgrade() {
                    screen.apply(Event::Network(event));
                    screen.read_network();
                }
            });
        });
        if command == NetworkCommand::Import {
            self.choose_vpn_file(answer);
            return;
        }
        machine.run(&command, &answer);
        self.read_network();
    }

    /// Asks for a `.ovpn` or WireGuard file and imports it.
    fn choose_vpn_file(self: &Rc<Self>, answer: Answer) {
        let files = gtk::FileFilter::new();
        files.set_name(Some("VPN files"));
        files.add_suffix("ovpn");
        files.add_suffix("conf");
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&files);
        let dialog = gtk::FileDialog::builder()
            .title("Import a VPN file")
            .filters(&filters)
            .modal(true)
            .build();
        dialog.open(Some(&self.window), gio::Cancellable::NONE, move |result| {
            // Cancelling is an error here, and nothing to say.
            let Some(path) = result.ok().and_then(|file| file.path()) else {
                return;
            };
            let problem = alder_system::network::import_vpn(&path).err();
            answer(NetworkEvent::Imported(problem));
        });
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
        if let Some(machine) = &self.power
            && self.state.borrow().page() == Page::Power
        {
            let heard = machine.read();
            if self.state.borrow().power().heard() != Some(&heard) {
                self.apply(Event::Power(PowerEvent::Heard(heard)));
            }
        }
    }

    fn read_files(self: &Rc<Self>) {
        if let Some(store) = &self.store
            && self.state.borrow().page() == Page::Power
        {
            self.apply(Event::Power(power_report(store)));
        }
    }

    /// Opens, moves or closes the question to match the view.
    fn show_question(&self, ask: Option<&screens::Ask>, send: &Send) {
        let mut open = self.displays.question.borrow_mut();
        match (ask, open.as_ref()) {
            (Some(ask), Some(question)) => question.show(ask),
            (Some(ask), None) => {
                *open = Some(displays_page::ask(&self.tokens, ask, &self.window, send));
            }
            (None, Some(_)) => {
                if let Some(question) = open.take() {
                    question.close();
                }
            }
            (None, None) => {}
        }
    }

    /// Counts the seconds of an open question.
    fn hold_countdown(self: &Rc<Self>) {
        let asking =
            self.state.borrow().displays().question().is_some() && self.displays.machine.is_some();
        let mut ticking = self.displays.ticking.borrow_mut();
        if !asking {
            if let Some(source) = ticking.take() {
                source.remove();
            }
        } else if ticking.is_none() {
            let weak = Rc::downgrade(self);
            *ticking = Some(glib::timeout_add_local(Duration::from_secs(1), move || {
                if let Some(screen) = weak.upgrade() {
                    screen.apply(Event::Displays(DisplaysEvent::Tick));
                }
                glib::ControlFlow::Continue
            }));
        }
    }

    /// Reads the displays when their page is shown, and follows them from then on.
    fn hold_displays(self: &Rc<Self>) {
        let Some(machine) = &self.displays.machine else {
            return;
        };
        if self.state.borrow().page() != Page::Displays {
            return;
        }
        if self.state.borrow().displays().question().is_none() {
            machine.recover();
        }
        if !self.displays.watching.replace(true)
            && let Some(display) = gtk::gdk::Display::default()
        {
            display.monitors().connect_items_changed(|_, _, _, _| {
                on_screen(|screen| screen.read_displays());
            });
        }
        self.read_displays();
    }

    fn read_displays(self: &Rc<Self>) {
        if let Some(machine) = &self.displays.machine
            && self.state.borrow().page() == Page::Displays
        {
            let brightness = machine.brightness();
            if let Some(outputs) = displays::read() {
                self.apply(Event::Displays(DisplaysEvent::Heard(outputs)));
            }
            self.apply(Event::Displays(DisplaysEvent::Brightness(brightness)));
        }
    }

    /// Reads again once the guard has had time to put the old arrangement back.
    fn read_displays_soon(self: &Rc<Self>) {
        for wait in [400, 1500, 4000] {
            let weak = Rc::downgrade(self);
            glib::timeout_add_local_once(Duration::from_millis(wait), move || {
                if let Some(screen) = weak.upgrade() {
                    screen.read_displays();
                }
            });
        }
    }

    fn change_displays(self: &Rc<Self>, command: DisplaysCommand) {
        // A fixture has no machine: its page changes nothing.
        let Some(machine) = &self.displays.machine else {
            return;
        };
        match command {
            DisplaysCommand::Change { previous, next } => {
                let mut machine = machine.clone();
                // Off the main loop: the question counts down while KScreen works.
                std::thread::spawn(move || {
                    let changed = screens::guard::change(&mut machine, &previous, &next);
                    on_screen(move |screen| {
                        if let Err(reason) = changed {
                            screen.apply(Event::Displays(DisplaysEvent::Refused(reason)));
                        }
                        screen.read_displays();
                    });
                });
            }
            DisplaysCommand::Keep => {
                screens::guard::keep(&mut machine.clone());
                self.read_displays_soon();
            }
            DisplaysCommand::Restore(_) => {
                screens::guard::restore(&mut machine.clone());
                self.read_displays_soon();
            }
            DisplaysCommand::Brightness(percent) => machine.set_brightness(percent),
        }
    }

    fn show_sound(&self, show: impl FnOnce(&sound_page::Live, &model::sound::Sound)) {
        if let Some(live) = self.sound.live.borrow().as_ref()
            && let Ok(view) = model::view(&self.state.borrow())
            && let Body::Sound(page) = &view.body
        {
            show(live, page);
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
            if let Some(machine) = &screen.sound.machine
                && screen.state.borrow().page() == Page::Sound
            {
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
                std::thread::spawn(move || {
                    if let Err(error) = child.wait() {
                        tracing::warn!(%error, "waiting for kcmshell6");
                    }
                });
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
            Command::Network(command) => self.network_command(command),
            Command::Bluetooth(command) => self.bluetooth_command(command),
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
            Command::Displays(command) => self.change_displays(command),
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
        }
    }
}

/// Hands the open window an event from outside: a door.
pub fn deliver(event: Event) {
    if let Some(screen) = SCREEN.with(|s| s.borrow().upgrade()) {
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
        displays: DisplaysLink {
            machine: store.is_some().then(displays::Machine::connect).flatten(),
            ..DisplaysLink::default()
        },
        power: store
            .is_some()
            .then(alder_system::System::connect)
            .flatten()
            .map(power::Machine),
        network: NetworkLink {
            machine: store
                .is_some()
                .then(network::Machine::connect)
                .flatten()
                .map(Rc::new),
            ..NetworkLink::default()
        },
        bluetooth: BluetoothLink {
            machine: store
                .is_some()
                .then(|| bluetooth::Machine::connect(bluetooth_answer()))
                .flatten(),
            ..BluetoothLink::default()
        },
        drawn: Cell::new(None),
        power_files: RefCell::default(),
        watching: Cell::new(false),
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
    screen.hold_network();
    screen.hold_bluetooth();
    screen.hold_displays();
    // The desks' pictures are drawn for one scheme; the rest follows the stylesheet.
    if let Some(settings) = gtk::Settings::default() {
        settings.connect_gtk_application_prefer_dark_theme_notify(|_| {
            on_screen(|screen| {
                screen.displays.drawn.take();
                if let Err(error) = screen.render() {
                    tracing::error!(%error, "cannot draw Settings");
                }
            });
        });
    }
    // Closing with a question open is not an answer. The guard would see to it; this is sooner.
    let weak = Rc::downgrade(&screen);
    window.connect_close_request(move |_| {
        if let Some(screen) = weak.upgrade() {
            screen.apply(Event::Displays(DisplaysEvent::Dismiss));
        }
        glib::Propagation::Proceed
    });
    // The window keeps its screen: the widgets hold only weak links to it. The stylesheet
    // alone follows a change of scheme, so nothing here is drawn again for one.
    let held = RefCell::new(Some(screen));
    window.connect_destroy(move |_| {
        held.borrow_mut().take();
    });
    window.present();
    Ok(())
}
