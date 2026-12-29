//! Drive the window model. Sessions live as long as their stable pane id, not
//! as long as the tab is selected, and never hold the window alive.
mod close;
mod lookup;
mod notifications;
pub(crate) mod quick;
use crate::backend::{Backend, Launch, Listener, Report, Style, vte::Grid};
use crate::commands::{Clip, Commands};
use crate::groves;
use crate::header::{self, Header};
use crate::search::{Action, Search};
use alder_apps::door::{self, Door, DoorApp, Place};
use alder_terminal_model::{self as model, Command, Event, PaneId, Target, WindowView};
use alder_tokens::Tokens;
use alder_view::Text;
use groves::Read;
use libadwaita::{self as adw, glib, gtk, prelude::*};
pub(crate) use notifications::time;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

pub(crate) struct Window {
    window: glib::WeakRef<adw::ApplicationWindow>,
    header: Header,
    dialog: Option<(model::CloseId, adw::Dialog)>,
    start_dialog: Option<(model::StartId, adw::Dialog)>,
    stack: gtk::Stack,
    search: Option<Rc<Search>>,
    link_chooser: Option<Rc<crate::links::Chooser>>,
    overlay: gtk::Overlay,
    sessions: BTreeMap<PaneId, Grid>,
    links: BTreeMap<PaneId, crate::links::PaneLinks>,
    notices: notifications::Notices,
    pages: BTreeMap<model::TabId, crate::panes::Page>,
    send: header::SendEvent,
    groves: groves::Lookups,
    opening: Option<(model::Placement, groves::Task)>,
    launching: Option<groves::Task>,
    menu_task: Option<groves::Task>,
    popup: Option<Rc<groves::Lookup>>,
    waiting: BTreeMap<PaneId, groves::Pending>,
    state: model::State,
    tokens: Tokens,
    /// Set for the quick terminal (#376): the second kind of window over the same machine.
    quick: Option<quick::Parts>,
    /// `apps/terminal.toml`, as last read; every grid follows it.
    settings: model::settings::Settings,
    /// Keeps the file followed for as long as the window lives.
    followed: Option<alder_config_gio::Followed>,
    #[cfg(feature = "fixture")]
    fixture: bool,
}

fn build(
    app: &adw::Application,
    options: &super::Options,
    quick: bool,
) -> Result<(adw::ApplicationWindow, Rc<RefCell<Window>>), String> {
    let commands = Commands::new().map_err(|e| e.to_string())?;
    let tokens = Tokens::load()?;
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Terminal")
        .build();
    header::install_style(&WidgetExt::display(&window), &tokens)?;
    let stack = gtk::Stack::builder()
        .hhomogeneous(false)
        .vhomogeneous(false)
        .build();
    stack.add_css_class("terminal-body");
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&stack));
    let limit = tokens.app("dlg-width").ok_or("no menu size token")?.round() as i32;
    let offset = tokens.app("tool").ok_or("no tool size token")?.round() as i32;
    let driver = Rc::new_cyclic(|weak: &Weak<RefCell<Window>>| {
        let target = weak.clone();
        let send: header::SendEvent = Rc::new(move |event| {
            if let Some(driver) = target.upgrade() {
                dispatch(&driver, event);
            }
        });
        let load = weak.clone();
        let menu = crate::menu::Menu::new(
            commands.clone(),
            send.clone(),
            move |fill| {
                if let Some(driver) = load.upgrade() {
                    driver.borrow_mut().load_menu(load.clone(), fill);
                }
            },
            limit,
            offset,
        );
        let restore = weak.clone();
        menu.popover.connect_closed(move |_| {
            if let Some(driver) = restore.upgrade() {
                let mut ui = driver.borrow_mut();
                ui.menu_task = None;
                ui.popup = None;
            }
            let restore = restore.clone();
            glib::idle_add_local_once(move || {
                if let Some(driver) = restore.upgrade() {
                    let ui = driver.borrow();
                    if ui.search.is_none()
                        && ui.link_chooser.is_none()
                        && !ui.header.menu.popover.is_visible()
                        && let Some(target) = ui.focus_target()
                    {
                        target.grab_focus();
                    }
                }
            });
        });
        let header = Header::new(send.clone(), menu, quick);
        let (content, parts) = if quick {
            let (content, parts) = quick::content(&overlay);
            (content, Some(parts))
        } else {
            (overlay.clone().upcast(), None)
        };
        let frame = alder_ui::widgets::app_window(None, header.handle.upcast_ref(), &content);
        if quick {
            frame.add_css_class("terminal-quick");
        }
        window.set_content(Some(&frame));
        RefCell::new(Window {
            window: window.downgrade(),
            header,
            dialog: None,
            start_dialog: None,
            stack,
            search: None,
            link_chooser: None,
            overlay,
            sessions: BTreeMap::new(),
            links: BTreeMap::new(),
            notices: notifications::Notices::new(app, weak.clone()),
            pages: BTreeMap::new(),
            send,
            groves: groves::Lookups::default(),
            opening: None,
            launching: None,
            menu_task: None,
            popup: None,
            waiting: BTreeMap::new(),
            state: options.state.clone(),
            tokens,
            quick: parts,
            settings: model::settings::Settings::default(),
            followed: None,
            #[cfg(feature = "fixture")]
            fixture: options.fixture,
        })
    });
    // A fixture shows a fixed state: it never reads the person's file.
    #[cfg(feature = "fixture")]
    let follow = !options.fixture;
    #[cfg(not(feature = "fixture"))]
    let follow = true;
    if follow {
        let weak = Rc::downgrade(&driver);
        let (initial, followed) =
            crate::settings::follow(&alder_config_gio::Store::open(), move |settings| {
                if let Some(driver) = weak.upgrade() {
                    driver.borrow_mut().configure(settings);
                }
            });
        let mut ui = driver.borrow_mut();
        ui.configure(initial);
        ui.followed = Some(followed);
    }
    let weak = Rc::downgrade(&driver);
    let search = move |action| {
        weak.upgrade()
            .is_some_and(|driver| search_action(&driver, action))
    };
    let open = search.clone();
    driver.borrow().header.search.connect_clicked(move |_| {
        open(Action::Open);
    });
    let weak = Rc::downgrade(&driver);
    driver.borrow().header.menu.popover.connect_show(move |_| {
        if let Some(driver) = weak.upgrade() {
            let mut ui = driver.borrow_mut();
            ui.search = None;
            ui.link_chooser = None;
        }
    });
    // A popover is a separate GTK native; its keys need the same table as the
    // window. Only the window controller owns the driver, never the popover.
    let keys = driver.clone();
    let receiver = Rc::downgrade(&driver);
    let numbered = move |key| receiver.upgrade()?.borrow().numbered(key);
    let receiver = Rc::downgrade(&driver);
    let clipboard = Rc::downgrade(&driver);
    let clip = move |clip| {
        clipboard
            .upgrade()
            .is_some_and(|driver| clipboard_action(&driver, clip))
    };
    let link_weak = Rc::downgrade(&driver);
    let open_links = move || {
        link_weak
            .upgrade()
            .is_some_and(|driver| links_action(&driver))
    };
    driver
        .borrow()
        .header
        .menu
        .popover
        .add_controller(commands.clone().controller(
            numbered.clone(),
            search.clone(),
            open_links.clone(),
            move |event| {
                receiver
                    .upgrade()
                    .is_some_and(|driver| shortcut(&driver, event))
            },
            clip.clone(),
        ));
    window.add_controller(commands.controller(
        numbered,
        search,
        open_links,
        move |event| shortcut(&keys, event),
        clip,
    ));
    let weak = Rc::downgrade(&driver);
    let settings = window.settings();
    let changed = settings.connect_gtk_application_prefer_dark_theme_notify(move |_| {
        if let Some(driver) = weak.upgrade() {
            let mut driver = driver.borrow_mut();
            match driver.style() {
                Ok(style) => {
                    for grid in driver.sessions.values_mut() {
                        grid.apply(style.clone());
                    }
                }
                Err(error) => tracing::error!(%error, "cannot update grid appearance"),
            }
        }
    });
    window.add_weak_ref_notify_local(move || settings.disconnect(changed));
    let weak = Rc::downgrade(&driver);
    window.connect_close_request(move |_| {
        if let Some(driver) = weak.upgrade() {
            dispatch(&driver, Event::CloseWindow);
        }
        glib::Propagation::Stop
    });
    Ok((window, driver))
}

/// The window's driver, held weakly by whatever may later hand it a command.
pub(crate) type Handle = Weak<RefCell<Window>>;

/// Do what another launch asked for in the window that is already open (#758, #1350).
/// `false` when that window has gone and a new one must be made.
pub(crate) fn run(handle: &Handle, request: super::Request) -> bool {
    let Some(driver) = handle.upgrade() else {
        return false;
    };
    let window = driver.borrow().window.upgrade();
    let Some(window) = window.filter(|window| window.application().is_some()) else {
        return false;
    };
    fulfil(&driver, request);
    window.present();
    true
}

fn fulfil(driver: &Rc<RefCell<Window>>, request: super::Request) {
    match request {
        super::Request::Run(command) => dispatch(driver, Event::RunCommand(command)),
        super::Request::Open(words) => open_door(driver, &words),
    }
}

/// The door (`--place`, `--folder`): read by `alder_apps::door` and nothing else. Whatever
/// cannot be done is said in the window.
fn open_door(driver: &Rc<RefCell<Window>>, words: &[std::ffi::OsString]) {
    let said = match door::parse(DoorApp::Terminal, words) {
        Ok(Door::Terminal {
            place: Place::Grove(name),
            folder,
        }) => {
            dispatch(driver, Event::OpenGrove(name, folder));
            None
        }
        Ok(Door::Terminal {
            place: Place::Host,
            folder,
        }) => {
            let (folder, said) = match folder {
                Some(folder) if usable(&folder) => (Some(folder), None),
                Some(folder) => (
                    None,
                    Some(format!(
                        "Cannot open the folder {}: this tab is in your home",
                        folder.display()
                    )),
                ),
                None => (None, None),
            };
            dispatch(driver, Event::OpenHost(folder));
            said
        }
        Ok(_) => Some("That request is not for Terminal".to_owned()),
        Err(error) => Some(format!("Could not open a terminal there: {error}")),
    };
    if let Some(said) = said {
        tracing::warn!("a request to open a terminal was not carried out as asked");
        let mut ui = driver.borrow_mut();
        ui.notice(Text::new(said));
        // With no tab yet, this draws the empty page under the sentence.
        if let Err(error) = ui.render(false) {
            tracing::error!(%error, "cannot display Terminal");
        }
    }
}

/// An absolute folder a shell can be started in. A peer's relative path means nothing here.
fn usable(folder: &std::path::Path) -> bool {
    folder.is_absolute() && folder.to_str().is_some() && folder.is_dir()
}

/// What `16-terminal` draws, in logical pixels, never more than most of the screen
/// (the RFC's default; GTK would otherwise open at the content's minimum).
const DEFAULT_WIDTH: i32 = 1300;
const DEFAULT_HEIGHT: i32 = 852;

/// Open the window: with what this launch (or an early forwarded one) asked for,
/// one tab each, else the default tab.
pub(crate) fn present(
    app: &adw::Application,
    options: &super::Options,
    requests: Vec<super::Request>,
) -> Result<Handle, String> {
    let (window, driver) = build(app, options, false)?;
    let (screen_width, screen_height) = quick::screen_size();
    window.set_default_size(
        DEFAULT_WIDTH.min(screen_width.saturating_mul(9) / 10),
        DEFAULT_HEIGHT.min(screen_height.saturating_mul(9) / 10),
    );
    #[cfg(feature = "fixture")]
    if options.fixture {
        driver.borrow_mut().show_fixture(options)?;
        if options.show_menu {
            let button = driver.borrow().header.menu.button.clone();
            button.add_tick_callback(|button, _| {
                if button.width() == 0 {
                    return glib::ControlFlow::Continue;
                }
                button.popup();
                glib::ControlFlow::Break
            });
        }
        window.present();
        if options.show_close {
            dispatch(&driver, Event::CloseWindow);
        }
        if options.show_search {
            // Stabilise the entry caret, just as replay does for the VTE cursor.
            window.settings().set_gtk_cursor_blink(false);
        }
        if options.show_search && search_action(&driver, Action::Open) {
            let search = driver.borrow().search.clone();
            if let Some(search) = search {
                search.replay(model::fixtures::SEARCH_OPEN);
            }
        }
        return Ok(Rc::downgrade(&driver));
    }
    if requests.is_empty() {
        dispatch(&driver, Event::NewDefaultTab);
    }
    for request in requests {
        fulfil(&driver, request);
    }
    window.present();
    Ok(Rc::downgrade(&driver))
}

/// Ctrl+Shift+C and Ctrl+Shift+V act on the focused grid. While the search entry holds the
/// keyboard they are left to it, so its own text is what they copy and paste.
fn clipboard_action(driver: &Rc<RefCell<Window>>, clip: Clip) -> bool {
    let mut ui = driver.borrow_mut();
    if ui.has_dialog() {
        return false;
    }
    let Some(id) = ui.state.focused() else {
        return false;
    };
    let Some(widget) = ui.sessions.get(&id).and_then(|grid| grid.widget()) else {
        return false;
    };
    let in_search = ui.search.is_some()
        && ui
            .window
            .upgrade()
            .and_then(|window| gtk::prelude::GtkWindowExt::focus(&window))
            .is_some_and(|focus| focus != widget && !focus.is_ancestor(&widget));
    if in_search {
        return false;
    }
    let Some(grid) = ui.sessions.get_mut(&id) else {
        return false;
    };
    match clip {
        Clip::Copy => grid.copy(),
        Clip::Paste => grid.paste(),
    }
    true
}

fn close_links(driver: &Rc<RefCell<Window>>) -> bool {
    let mut ui = driver.borrow_mut();
    if ui.link_chooser.take().is_none() {
        return false;
    }
    if let Some(target) = ui.focus_target() {
        target.grab_focus();
    }
    true
}

fn links_action(driver: &Rc<RefCell<Window>>) -> bool {
    if driver.borrow().has_dialog() {
        return false;
    }
    let button = driver.borrow().header.menu.button.clone();
    button.popdown();
    let (pane, overlay) = {
        let mut ui = driver.borrow_mut();
        if ui.link_chooser.take().is_some() {
            if let Some(target) = ui.focus_target() {
                target.grab_focus();
            }
            return true;
        }
        ui.search = None;
        let Some(pane) = ui.state.focused().and_then(|id| ui.links.get(&id)).cloned() else {
            return false;
        };
        (pane, ui.overlay.clone())
    };
    let weak_notice = Rc::downgrade(driver);
    let weak_close = Rc::downgrade(driver);
    let chooser = crate::links::Chooser::open(
        &pane,
        &overlay,
        move |msg| {
            if let Some(driver) = weak_notice.upgrade() {
                driver.borrow().notice(Text::new(msg));
            }
        },
        move || {
            if let Some(driver) = weak_close.upgrade() {
                close_links(&driver);
            }
        },
    );
    driver.borrow_mut().link_chooser = chooser;
    true
}

fn search_action(driver: &Rc<RefCell<Window>>, action: Action) -> bool {
    use crate::backend::Direction;
    if driver.borrow().has_dialog() {
        return false;
    }
    if action == Action::Close && close_links(driver) {
        return true;
    }
    if action == Action::Open {
        let button = driver.borrow().header.menu.button.clone();
        button.popdown();
        let mut ui = driver.borrow_mut();
        ui.link_chooser = None;
        if let Some(search) = &ui.search {
            search.focus();
            return true;
        }
        let Some(grid) = ui.state.focused().and_then(|id| ui.sessions.get(&id)) else {
            return false;
        };
        let weak = Rc::downgrade(driver);
        ui.search = Search::open(grid, &ui.overlay, &ui.tokens, move || {
            if let Some(driver) = weak.upgrade() {
                search_action(&driver, Action::Close);
            }
        });
        return ui.search.is_some();
    }
    let mut ui = driver.borrow_mut();
    let Some(search) = &ui.search else {
        return false;
    };
    match action {
        Action::Close => {
            ui.search = None;
            if let Some(target) = ui.focus_target() {
                target.grab_focus();
            }
        }
        Action::Next => search.navigate(Direction::Next),
        Action::Previous => search.navigate(Direction::Previous),
        Action::Open => return false,
    }
    true
}

fn shortcut(driver: &Rc<RefCell<Window>>, event: Event) -> bool {
    if driver.borrow().has_dialog() {
        return false;
    }
    if matches!(event, Event::MoveFocus(_)) && !driver.borrow().state.is_split() {
        return false;
    }
    driver.borrow_mut().link_chooser = None;
    let button = driver.borrow().header.menu.button.clone();
    if matches!(event, Event::ChooseGrove(_)) {
        dispatch(driver, event);
        button.popdown();
    } else {
        button.popdown();
        dispatch(driver, event);
    }
    true
}

fn session_event(id: PaneId, report: Report) -> Event {
    match report {
        Report::Title(title) => Event::Title(id, Text::new(title)),
        Report::Output => Event::Output(id),
        Report::Mark(mark) => Event::Mark(id, mark),
        Report::DirectoryUri(uri) => {
            match uri
                .and_then(|uri| crate::paths::directory(&uri, &groves_core::location::Place::Host))
            {
                Some(dir) => Event::Directory(id, dir),
                None => Event::DirectoryCleared(id),
            }
        }
        Report::Exited(status) => Event::Exited(id, exit_of(status)),
        Report::SpawnFailed => {
            tracing::warn!(?id, "could not start terminal child");
            Event::SpawnFailed(id)
        }
    }
}

/// How the child ended, from its wait status: a code, else the signal that ended it.
fn exit_of(status: std::process::ExitStatus) -> model::Exit {
    use std::os::unix::process::ExitStatusExt;
    match (status.code(), status.signal()) {
        (Some(code), _) => model::Exit::Code(code),
        (None, Some(signal)) => model::Exit::Signal(signal),
        (None, None) => model::Exit::Code(-1),
    }
}

fn listener(weak: Weak<RefCell<Window>>, id: PaneId) -> Listener {
    Rc::new(move |report| {
        // Shell batches are already outside the VTE signal. Consume the
        // corresponding row observation before accepting any other batch.
        if let Report::Mark(mark) = report {
            if let Some(driver) = weak.upgrade() {
                let alive = driver.borrow().sessions.contains_key(&id);
                if alive {
                    dispatch(&driver, Event::Mark(id, mark));
                }
            }
            return;
        }
        // Never change the widget hierarchy inside a grid signal. A queued
        // report cannot affect a replacement tab, even after a failed spawn.
        let weak = weak.clone();
        glib::idle_add_local_once(move || {
            if let Some(driver) = weak.upgrade() {
                let alive = driver.borrow().sessions.contains_key(&id);
                if alive {
                    dispatch(&driver, session_event(id, report));
                }
            }
        });
    })
}

fn dispatch(driver: &Rc<RefCell<Window>>, event: Event) {
    deliver(driver, event, None);
}

fn deliver(
    driver: &Rc<RefCell<Window>>,
    event: Event,
    lookup: Option<(Rc<groves::Lookup>, std::time::Instant)>,
) {
    let mut ui = driver.borrow_mut();
    let close = matches!(
        event,
        Event::CloseFocused
            | Event::CloseCurrent
            | Event::ClosePane(_)
            | Event::CloseTab(_)
            | Event::CloseWindow
    );
    // GTK already moved the divider. Recording the share must not remount
    // the tree or take focus while the person is dragging it.
    if matches!(event, Event::Resize(..)) {
        ui.state = model::step(std::mem::take(&mut ui.state), event).0;
        return;
    }
    let before = ui.state.focused();
    let select = matches!(
        event,
        Event::FocusTab(_) | Event::FocusPane(_) | Event::NextTab | Event::PreviousTab
    );
    let resolved = close
        || matches!(
            event,
            Event::ChooseHost
                | Event::GroveRead(..)
                | Event::DefaultRead(_)
                | Event::StartAnswered(..)
        );
    let split = matches!(event, Event::SplitCurrent(_) | Event::Split { .. });
    let jobs = if close || matches!(event, Event::CloseAnswered(..)) {
        ui.sessions
            .iter()
            .map(|(&id, grid)| (id, grid.foreground()))
            .collect()
    } else {
        BTreeMap::new()
    };
    let (mut state, command) =
        model::step_with_foregrounds(std::mem::take(&mut ui.state), event, &jobs);
    let said = state.take_notice();
    ui.state = state;
    if let Some(said) = said {
        ui.notice(said);
    }
    // A synchronous split supersedes an unresolved choice, but a Start
    // reported by a previously waiting pane belongs only to that pane.
    let restore =
        (resolved || (split && matches!(command, Command::Start(..)))) && ui.finish_opening();
    let focus = restore
        || select
        || before != ui.state.focused()
        || matches!(command, Command::Start(id, _) if ui.state.focused() == Some(id));
    if focus {
        ui.search = None;
    }
    // If this request canceled an unresolved lookup, Cancel should restore
    // the original grid, not the no-longer-focusable lookup sink.
    if restore
        && (ui.state.close_question().is_some() || ui.state.start_question().is_some())
        && let Some(target) = ui.focus_target()
    {
        target.grab_focus();
    }
    ui.sync_question();
    ui.sync_start_question();
    match command {
        Command::ShowMenu => {
            let button = ui.header.menu.button.clone();
            drop(ui);
            button.popup();
            return;
        }
        Command::OpenGroves => {
            #[cfg(feature = "fixture")]
            if ui.fixture {
                return;
            }
            if ui.launching.is_none() {
                let bus = ui
                    .window
                    .upgrade()
                    .and_then(|window| window.application()?.dbus_connection());
                let weak = Rc::downgrade(driver);
                ui.launching = Some(groves::Task::new(async move {
                    let result = groves::open_app(bus).await;
                    if let Some(driver) = weak.upgrade() {
                        let mut ui = driver.borrow_mut();
                        ui.launching = None;
                        if let Err(reason) = result {
                            tracing::warn!(%reason, "cannot open Groves");
                            ui.notice(Text::new("Could not open Groves"));
                        }
                    }
                }));
            }
        }
        Command::Notice(text) => ui.notice(text),
        Command::ReadGrove(name, place) => {
            #[cfg(feature = "fixture")]
            if ui.fixture {
                let rows = ui.state.menu().iter().map(|row| row.info.clone()).collect();
                drop(ui);
                dispatch(driver, Event::GroveRead(name, place, rows));
                return;
            }
            ui.read(Rc::downgrade(driver), Read::Named(name, place));
            return;
        }
        Command::ReadDefault => {
            #[cfg(feature = "fixture")]
            if ui.fixture {
                let answer = ui
                    .state
                    .menu()
                    .iter()
                    .find(|row| row.info.is_default)
                    .map(|row| row.info.clone());
                drop(ui);
                dispatch(driver, Event::DefaultRead(Ok(answer)));
                return;
            }
            ui.read(Rc::downgrade(driver), Read::Default);
            return;
        }
        Command::WatchGrove(id, name) => {
            #[cfg(feature = "fixture")]
            if ui.fixture {
                // A recorded choice can show a fresh grid, never request Start.
                drop(ui);
                dispatch(
                    driver,
                    Event::GroveStatus(id, Some(groves_core::port::GroveState::Running)),
                );
                return;
            }
            let Some((lookup, end)) = lookup.or_else(|| {
                let now = std::time::Instant::now();
                let end = now.checked_add(groves::WAIT).unwrap_or(now);
                ui.begin().map(|lookup| (lookup, end))
            }) else {
                drop(ui);
                dispatch(driver, Event::GroveStatus(id, None));
                return;
            };
            let pending = groves::Pending::new(id, name, lookup, end, ui.send.clone());
            ui.waiting.insert(id, pending);
            if let Err(error) = ui.add_grid(id, false) {
                tracing::error!(?id, %error, "could not open tab");
                drop(ui);
                dispatch(driver, Event::SpawnFailed(id));
                return;
            }
        }
        Command::StartGrove(id) => {
            if let Some(pending) = ui.waiting.get(&id) {
                pending.start();
            }
            return;
        }
        Command::Start(id, target) => {
            ui.waiting.remove(&id);
            if let Err(error) = ui.start(id, target, listener(Rc::downgrade(driver), id)) {
                tracing::error!(?id, %error, "could not open tab");
                drop(ui);
                dispatch(driver, Event::SpawnFailed(id));
                return;
            }
        }
        Command::StartAt(id, folder) => {
            let mut launch = Launch::shell();
            launch.directory = folder.to_str().map(str::to_owned);
            if let Err(error) = ui.launch(id, launch, listener(Rc::downgrade(driver), id)) {
                tracing::error!(?id, %error, "could not open tab");
                drop(ui);
                dispatch(driver, Event::SpawnFailed(id));
                return;
            }
        }
        Command::Run(id, command) => {
            ui.waiting.remove(&id);
            let launch = Launch::command(&command);
            if let Err(error) = ui.launch(id, launch, listener(Rc::downgrade(driver), id)) {
                // Never the command: its words are the caller's, not ours to log.
                tracing::error!(?id, %error, "could not open tab");
                drop(ui);
                dispatch(driver, Event::SpawnFailed(id));
                return;
            }
        }
        Command::Completed(id, block) => {
            if let Some(grid) = ui.sessions.get(&id) {
                grid.ledger.complete(block);
                if let Some(duration) = block.notification
                    && ui.settings.notify
                {
                    ui.notices.send(id, duration);
                }
            }
        }
        // The last child can exit while a new tab is being looked up. The
        // tab does not depend on that child; a split does. Explicit close
        // still cancels the lookup above.
        Command::CloseWindow if matches!(ui.opening, Some((model::Placement::Tab, _))) => (),
        // The quick terminal is hidden, not destroyed: it keeps its place and its next show
        // starts a fresh tab if none is left.
        Command::CloseWindow if ui.quick.is_some() => {
            ui.cancel_reads();
            if let Err(error) = ui.render(false) {
                tracing::error!(%error, "cannot display Terminal");
            }
            let window = ui.window.upgrade();
            drop(ui);
            if let Some(window) = window {
                window.set_visible(false);
            }
            return;
        }
        Command::CloseWindow => {
            ui.cancel_reads();
            let window = ui.window.upgrade();
            drop(ui);
            if let Some(window) = window {
                // The model has already committed. Do not re-enter close-request.
                window.destroy();
            }
            return;
        }
        Command::IdExhausted => tracing::error!("no remaining pane identifiers"),
        Command::None => (),
    }
    if let Err(error) = ui.render(focus) {
        tracing::error!(%error, "cannot display Terminal");
    }
}

impl Window {
    fn has_dialog(&self) -> bool {
        self.dialog.is_some() || self.start_dialog.is_some()
    }

    fn cancel_reads(&mut self) {
        self.menu_task = None;
        self.popup = None;
        self.finish_opening();
        self.launching = None;
        self.waiting.clear();
    }

    fn notice(&self, text: Text) {
        let layer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        layer.set_halign(gtk::Align::Center);
        layer.set_valign(gtk::Align::End);
        let weak = layer.downgrade();
        let overlay = self.overlay.downgrade();
        let toast = alder_view::Toast {
            text,
            tone: alder_view::Tone::Warn,
            undo: None,
        };
        layer.append(&alder_ui::widgets::toast(
            &toast,
            |_| {},
            move || {
                if let (Some(overlay), Some(layer)) = (overlay.upgrade(), weak.upgrade()) {
                    overlay.remove_overlay(&layer);
                }
            },
        ));
        self.overlay.add_overlay(&layer);
    }

    fn style(&self) -> Result<Style, String> {
        let desk_dark = self.stack.settings().is_gtk_application_prefer_dark_theme();
        Ok(
            Style::from_tokens(&self.tokens, self.settings.theme.dark(desk_dark))?
                .with_settings(&self.settings),
        )
    }

    /// A new reading of `apps/terminal.toml`: every open grid, tab and split takes it now.
    fn configure(&mut self, settings: model::settings::Settings) {
        self.settings = settings;
        self.state.apply_settings(&self.settings);
        match self.style() {
            Ok(style) => {
                for grid in self.sessions.values_mut() {
                    grid.apply(style.clone());
                }
            }
            Err(error) => tracing::error!(%error, "cannot apply the configuration"),
        }
        if !self.pages.is_empty()
            && let Err(error) = self.render(false)
        {
            tracing::error!(%error, "cannot apply the configuration to open tabs");
        }
    }

    fn add_grid(&mut self, id: PaneId, enabled: bool) -> Result<(), String> {
        let grid = Grid::new(self.style()?);
        let widget = grid.widget().ok_or("session has no grid")?;
        widget.set_sensitive(enabled);
        self.add(id, grid)
    }

    fn add(&mut self, id: PaneId, grid: Grid) -> Result<(), String> {
        let widget = grid.widget().ok_or("session has no grid")?;
        widget.add_css_class("terminal-grid");
        let place = self.state.place(id).ok_or("missing pane")?;
        #[cfg(feature = "fixture")]
        let fixture = self.fixture;
        #[cfg(not(feature = "fixture"))]
        let fixture = false;
        crate::paths::install(&grid, &widget, place, fixture, &self.tokens)?;
        let pane_links = crate::links::install(&grid, &widget, fixture, &self.tokens)?;
        let send = self.send.clone();
        widget.connect_has_focus_notify(move |widget| {
            if widget.has_focus() {
                let weak = widget.downgrade();
                let send = send.clone();
                glib::idle_add_local_once(move || {
                    if weak
                        .upgrade()
                        .is_some_and(|w| w.is_mapped() && w.has_focus())
                    {
                        send(Event::FocusPane(id));
                    }
                });
            }
        });
        self.links.insert(id, pane_links);
        self.sessions.insert(id, grid);
        Ok(())
    }

    #[cfg(feature = "fixture")]
    fn show_fixture(&mut self, options: &super::Options) -> Result<(), String> {
        if let WindowView::Tabs(tabs) = model::view(&self.state).map_err(|e| e.to_string())? {
            let mut jobs = model::fixtures::CLOSE_RUNNING.into_iter();
            for pane in tabs.into_iter().flat_map(|tab| tab.panes) {
                let mut grid = Grid::new(self.style()?);
                let job = if options.show_close {
                    jobs.next().ok_or("missing foreground recording")?
                } else {
                    model::Foreground::Idle
                };
                grid.replay(model::fixtures::recording(&pane), job);
                if options.show_blocks && Some(pane.id) == self.state.focused() {
                    grid.ledger.replay(
                        model::fixtures::three_tab_blocks().ok_or("missing command recording")?,
                    );
                }
                self.add(pane.id, grid)?;
            }
        }
        self.render(true)
    }

    fn start(&mut self, id: PaneId, target: Target, notify: Listener) -> Result<(), String> {
        let launch = match target {
            Target::Host => Launch::shell(),
            Target::Grove { name, .. } => Launch::enter(&name),
        };
        self.launch(id, launch, notify)
    }

    fn launch(&mut self, id: PaneId, launch: Launch, notify: Listener) -> Result<(), String> {
        if !self.sessions.contains_key(&id) {
            self.add_grid(id, true)?;
        }
        let grid = self.sessions.get_mut(&id).ok_or("missing grid")?;
        #[cfg(feature = "fixture")]
        if self.fixture {
            grid.replay("", model::Foreground::Idle);
            return Ok(());
        }
        grid.spawn(launch, notify).map_err(|e| format!("{e:?}"))?;
        grid.widget()
            .ok_or("session has no grid")?
            .set_sensitive(true);
        Ok(())
    }

    fn focus_target(&self) -> Option<gtk::Widget> {
        if self.opening.is_some() {
            return Some(self.overlay.clone().upcast());
        }
        let grid = self.sessions.get(&self.state.focused()?)?.widget()?;
        // The waiting pane's frame takes focus instead of leaving keystrokes
        // with the previous shell while its own grid is insensitive.
        if grid.is_sensitive() {
            Some(grid)
        } else {
            grid.parent()
        }
    }

    fn render(&mut self, focus: bool) -> Result<(), String> {
        let shown = self.render_tabs(focus);
        self.sync_footer();
        shown
    }

    fn render_tabs(&mut self, focus: bool) -> Result<(), String> {
        match model::view(&self.state).map_err(|e| e.to_string())? {
            WindowView::Empty(view) => {
                for page in std::mem::take(&mut self.pages).into_values() {
                    self.stack.remove(&page.root);
                }
                self.sessions.clear();
                self.links.clear();
                self.link_chooser = None;
                self.waiting.clear();
                self.notices.retain(|_| false);
                self.header.show(Vec::new());
                self.header.search.set_sensitive(false);
                if self.stack.visible_child().is_some() {
                    return Ok(());
                }
                let page = adw::StatusPage::new();
                page.set_icon_name(Some(view.icon.as_str()));
                page.set_title(view.title.as_str());
                self.stack.add_child(&page);
            }
            WindowView::Tabs(tabs) => {
                self.pages.retain(|id, page| {
                    let keep = tabs.iter().any(|tab| tab.id == *id);
                    if !keep {
                        self.stack.remove(&page.root);
                    }
                    keep
                });
                self.sessions
                    .retain(|id, _| tabs.iter().any(|tab| tab.panes.iter().any(|p| p.id == *id)));
                self.links.retain(|id, _| self.sessions.contains_key(id));
                self.waiting.retain(|id, _| self.sessions.contains_key(id));
                self.notices.retain(|id| self.sessions.contains_key(&id));
                let mut focus = focus;
                for tab in &tabs {
                    let page = self
                        .pages
                        .entry(tab.id)
                        .or_insert_with(|| crate::panes::Page::new(&self.stack));
                    let tree = self.state.tree(tab.id).ok_or("missing tab tree")?;
                    let changed = page.show(tab, tree, &self.sessions, &self.send, &self.tokens)?;
                    if tab.current && (changed || focus) {
                        self.stack.set_visible_child(&page.root);
                        focus = true;
                    }
                }
                self.header.show(tabs);
                self.header.search.set_sensitive(
                    self.state
                        .focused()
                        .is_some_and(|id| !self.waiting.contains_key(&id)),
                );
                if focus
                    && self.search.is_none()
                    && self.link_chooser.is_none()
                    && !self.header.menu.popover.is_visible()
                {
                    self.focus_target()
                        .ok_or("no grid for focused pane")?
                        .grab_focus();
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::scripted::{Frame, Scripted};
    use model::Activity;
    use std::os::unix::process::ExitStatusExt;
    use std::process::ExitStatus;

    #[test]
    fn grove_child_uses_only_the_validated_name_as_an_argument() {
        let name = groves_core::kernel::GroveName::parse("work-2").unwrap();
        let session = Launch::enter(&name);
        assert_eq!(session.program, "groves");
        assert_eq!(session.args, ["enter", "work-2"]);
        assert!(session.directory.is_none());
    }

    #[test]
    fn a_nonzero_child_exit_is_not_a_spawn_failure() {
        let (state, Command::Start(pane, _)) =
            model::step(model::State::default(), Event::NewTab(Target::Host))
        else {
            panic!("no pane")
        };
        let exited = Report::Exited(ExitStatus::from_raw(1 << 8));
        assert_eq!(
            session_event(pane, exited),
            Event::Exited(pane, model::Exit::Code(1))
        );
        let killed = Report::Exited(ExitStatus::from_raw(9));
        assert_eq!(
            session_event(pane, killed),
            Event::Exited(pane, model::Exit::Signal(9))
        );
        assert_eq!(
            session_event(pane, Report::SpawnFailed),
            Event::SpawnFailed(pane)
        );
        assert_eq!(state.focused(), Some(pane));
    }

    #[test]
    fn reports_follow_the_original_pane_even_after_switch_and_close() {
        let (state, Command::Start(first, _)) =
            model::step(model::State::default(), Event::NewTab(Target::Host))
        else {
            panic!("no first pane")
        };
        let (state, Command::Start(second, _)) = model::step(state, Event::NewTab(Target::Host))
        else {
            panic!("no second pane")
        };
        let mut session = Scripted::new([
            Frame::Event(Report::Title("build".into())),
            Frame::Event(Report::DirectoryUri(Some("file:///tmp/a%20b".into()))),
            Frame::Output("done".into()),
            Frame::Event(Report::DirectoryUri(Some(
                "file://remote.invalid/work".into(),
            ))),
            Frame::Event(Report::Exited(ExitStatus::from_raw(0))),
        ]);
        let state = Rc::new(RefCell::new(state));
        let sink = state.clone();
        session
            .spawn(
                Launch::shell(),
                Rc::new(move |report| {
                    let (next, command) = model::step(sink.take(), session_event(first, report));
                    assert_eq!(command, Command::None);
                    sink.replace(next);
                }),
            )
            .unwrap();
        assert!(session.advance() && session.advance() && session.advance());
        let WindowView::Tabs(tabs) = model::view(&state.borrow()).unwrap() else {
            panic!("no tabs")
        };
        let id = tabs[0].id;
        assert_eq!(tabs[0].title.as_str(), "build");
        assert_eq!(tabs[0].activity, Activity::Unseen);
        assert_eq!(
            state.borrow().tree(id).unwrap().first().directory,
            Some("/tmp/a b".into())
        );
        assert!(session.advance());
        assert_eq!(state.borrow().tree(id).unwrap().first().directory, None);
        let (remaining, _) = model::step_with_foregrounds(
            state.take(),
            Event::CloseTab(id),
            &[(first, model::Foreground::Idle)].into(),
        );
        assert!(remaining.tree(id).is_none());
        state.replace(remaining.clone());
        assert!(session.advance());
        assert_eq!(*state.borrow(), remaining);
        assert_eq!(remaining.focused(), Some(second));
        assert_eq!(
            model::step(remaining, session_event(second, Report::SpawnFailed)).1,
            Command::CloseWindow
        );
    }
}
