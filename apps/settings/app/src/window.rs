//! The window: the sidebar, the header and the selected page, rebuilt from the model's view after
//! every event. The focused control keeps the focus, by name.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::time::Duration;

use alder_config_gio::Store;
use alder_settings_model::sound::{DeviceId, SoundCommand, SoundEvent, SoundPort};
use alder_settings_model::{self as model, Body, Command, Event, Page, State};
use alder_system::sound::{self as server, Running};
use alder_tokens::Tokens;
use alder_ui::widgets::{self, WindowAction};
use alder_view::{Header, HeaderForm, IconName, RowId, Text, ViewError};
use libadwaita::gtk;
use libadwaita::gtk::prelude::*;
use libadwaita::{self as adw, gio, glib, prelude::*};

use crate::page::{self, Send};
use crate::sound::Machine;
use crate::sound_page;

struct Screen {
    window: adw::ApplicationWindow,
    tokens: Tokens,
    /// The real configuration, absent for a fixture. Only read here; writing is #414.
    store: Option<Store>,
    state: RefCell<State>,
    sound: SoundLink,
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

fn header(title: &str, window: &adw::ApplicationWindow) -> gtk::Widget {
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
        if [
            "page-",
            "style-",
            "accent-",
            "frost",
            "wallpaper",
            "output-",
            "input-",
            "test",
            "tone-",
            "balance",
        ]
        .iter()
        .any(|prefix| name.starts_with(prefix))
        {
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
        let mut live = None;
        let content = match &view.body {
            Body::Sound(page) => {
                let (content, handles) = sound_page::build(page, &self.tokens, &send);
                live = Some(handles);
                content
            }
            Body::Appearance(page) => page::appearance(page, &self.tokens, &send),
            Body::Empty(empty) => widgets::empty_state(empty, |_| {}),
        };
        let side = sidebar(&view.sidebar, &send)?;
        let frame = widgets::app_window(
            Some(&side),
            &header(view.title.as_str(), &self.window),
            &content,
        );
        frame.add_css_class("settings");
        *self.sound.live.borrow_mut() = live;
        let had = focused(&self.window);
        self.window.set_content(Some(&frame));
        if let Some(widget) = had.and_then(|name| find(&frame, &name)) {
            widget.grab_focus();
        }
        Ok(())
    }

    fn apply(self: &Rc<Self>, event: Event) {
        let level = matches!(event, Event::Sound(SoundEvent::Level(_)));
        let heard = matches!(event, Event::Sound(SoundEvent::Heard(_)));
        let selected = matches!(event, Event::Select(_));
        let (next, command) = model::step(self.state.borrow().clone(), event);
        *self.state.borrow_mut() = next;
        self.carry_out(command);
        if level {
            self.show_sound(|live, page| live.show_level(page));
            return;
        }
        if let Err(error) = self.render() {
            tracing::error!(%error, "cannot draw Settings");
        }
        // Sliders follow the machine only when it speaks, so a drag is never pulled back.
        if heard {
            self.show_sound(|live, page| live.show(page));
        }
        if selected {
            self.hold_sound();
        }
        self.hold_meter();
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

    fn carry_out(self: &Rc<Self>, command: Command) {
        match command {
            Command::None => {}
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
                tracing::info!(
                    ?change,
                    "Settings does not change the machine yet (issue 414)"
                );
            }
            Command::Read => {
                if let Some(store) = &self.store {
                    let event = model::report(store);
                    let (next, _) = model::step(self.state.borrow().clone(), event);
                    *self.state.borrow_mut() = next;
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
            Command::OpenWallpaper => {
                tracing::info!("the choice of wallpapers is not drawn yet");
            }
        }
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
        store,
        state: RefCell::new(state),
    });
    SCREEN.with(|s| *s.borrow_mut() = Rc::downgrade(&screen));
    screen.render()?;
    screen.show_sound(|live, page| live.show(page));
    screen.hold_sound();
    // The window keeps its screen: the widgets hold only weak links to it. The stylesheet
    // alone follows a change of scheme, so nothing here is drawn again for one.
    let held = RefCell::new(Some(screen));
    window.connect_destroy(move |_| {
        held.borrow_mut().take();
    });
    window.present();
    Ok(())
}
