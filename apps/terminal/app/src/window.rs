//! Drive the window model. Sessions live as long as their stable pane id, not
//! as long as the tab is selected, and never hold the window alive.
use crate::backend::{Backend, Launch, Listener, Report, Style, vte::Grid};
use crate::commands::Commands;
use crate::groves;
use crate::header::{self, Header};
use alder_terminal_model::{self as model, Command, Event, PaneId, Target, WindowView};
use alder_tokens::Tokens;
use alder_view::Text;
use groves_core::port::Groves;
use libadwaita::{self as adw, glib, gtk, prelude::*};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

struct Window {
    window: glib::WeakRef<adw::ApplicationWindow>,
    header: Header,
    stack: gtk::Stack,
    sessions: BTreeMap<PaneId, Grid>,
    groves: Rc<dyn Groves>,
    waiting: BTreeMap<PaneId, groves::Pending>,
    state: model::State,
    tokens: Tokens,
    #[cfg(feature = "fixture")]
    fixture: bool,
}

pub fn present(app: &adw::Application, options: &super::Options) -> Result<(), String> {
    let commands = Commands::new().map_err(|e| e.to_string())?;
    let tokens = Tokens::load()?;
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Terminal")
        .build();
    header::install_style(&WidgetExt::display(&window), &tokens)?;
    let stack = gtk::Stack::new();
    stack.add_css_class("terminal-body");
    let driver = Rc::new_cyclic(|weak: &Weak<RefCell<Window>>| {
        let target = weak.clone();
        let header = Header::new(Rc::new(move |event| {
            if let Some(driver) = target.upgrade() {
                dispatch(&driver, event);
            }
        }));
        window.set_content(Some(&alder_ui::widgets::app_window(
            None,
            header.handle.upcast_ref(),
            stack.upcast_ref(),
        )));
        RefCell::new(Window {
            window: window.downgrade(),
            header,
            stack,
            sessions: BTreeMap::new(),
            groves: groves::port(),
            waiting: BTreeMap::new(),
            state: options.state.clone(),
            tokens,
            #[cfg(feature = "fixture")]
            fixture: options.fixture,
        })
    });
    let keys = driver.clone();
    window.add_controller(commands.controller(move |event| dispatch(&keys, event)));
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
    #[cfg(feature = "fixture")]
    if options.fixture {
        driver.borrow_mut().show_fixture()?;
        window.present();
        return Ok(());
    }
    dispatch(&driver, Event::NewDefaultTab);
    if !driver.borrow().sessions.is_empty() {
        window.present();
    }
    Ok(())
}

fn session_event(id: PaneId, report: Report) -> Event {
    match report {
        Report::Title(title) => Event::Title(id, Text::new(title)),
        Report::Output => Event::Output(id),
        Report::DirectoryUri(uri) => {
            let local = uri
                .and_then(|uri| glib::filename_from_uri(&uri).ok())
                .filter(|(_, host)| {
                    host.as_ref()
                        .is_none_or(|name| name == "localhost" || name == &glib::host_name())
                });
            match local {
                Some((dir, _)) => Event::Directory(id, dir),
                None => Event::DirectoryCleared(id),
            }
        }
        Report::Exited(_) => Event::SessionExited(id),
        Report::SpawnFailed => {
            tracing::warn!(?id, "could not start terminal child");
            Event::SpawnFailed(id)
        }
    }
}

fn listener(weak: Weak<RefCell<Window>>, id: PaneId) -> Listener {
    Rc::new(move |report| {
        // Never change the widget hierarchy inside a grid signal. A queued
        // report cannot affect a replacement tab, even after a failed spawn.
        let weak = weak.clone();
        glib::idle_add_local_once(move || {
            if let Some(driver) = weak.upgrade()
                && driver.borrow().sessions.contains_key(&id)
            {
                dispatch(&driver, session_event(id, report));
            }
        });
    })
}

fn check_grove(driver: &Rc<RefCell<Window>>, id: PaneId, wake: groves::Wake) {
    let status = {
        let ui = driver.borrow();
        let Some(pending) = ui.waiting.get(&id) else {
            return;
        };
        pending.status(ui.groves.as_ref())
    };
    let event = match wake {
        groves::Wake::Check => Event::GroveStatus(id, status),
        groves::Wake::Deadline => Event::GroveDeadline(id, status),
    };
    dispatch(driver, event);
}

fn dispatch(driver: &Rc<RefCell<Window>>, event: Event) {
    let mut ui = driver.borrow_mut();
    let before = ui.state.focused();
    let select = matches!(
        event,
        Event::FocusTab(_) | Event::NextTab | Event::PreviousTab
    );
    let (state, command) = model::step(std::mem::take(&mut ui.state), event);
    ui.state = state;
    let focus = select
        || before != ui.state.focused()
        || matches!(command, Command::Start(id, _) if ui.state.focused() == Some(id));
    match command {
        Command::ReadDefault => {
            let answer = ui.groves.default_grove();
            drop(ui);
            dispatch(driver, Event::DefaultRead(answer));
            return;
        }
        Command::WatchGrove(id, name) => {
            let weak = Rc::downgrade(driver);
            let pending = groves::watch(ui.groves.as_ref(), name, move |wake| {
                let weak = weak.clone();
                glib::idle_add_local_once(move || {
                    if let Some(driver) = weak.upgrade() {
                        check_grove(&driver, id, wake);
                    }
                });
            });
            ui.waiting.insert(id, pending);
            if let Err(error) = ui.add_grid(id, false) {
                tracing::error!(?id, %error, "could not open tab");
                drop(ui);
                dispatch(driver, Event::SessionExited(id));
                return;
            }
        }
        Command::StartGrove(id) => {
            let status = ui
                .waiting
                .get(&id)
                .and_then(|pending| pending.start(ui.groves.as_ref()));
            drop(ui);
            dispatch(driver, Event::GroveStatus(id, status));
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
        Command::CloseWindow => {
            ui.waiting.clear();
            if let Some(window) = ui.window.upgrade() {
                window.close();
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
    fn style(&self) -> Result<Style, String> {
        Style::from_tokens(
            &self.tokens,
            self.stack.settings().is_gtk_application_prefer_dark_theme(),
        )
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
        self.stack.add_child(&widget);
        self.sessions.insert(id, grid);
        Ok(())
    }

    #[cfg(feature = "fixture")]
    fn show_fixture(&mut self) -> Result<(), String> {
        if let WindowView::Tabs(tabs) = model::view(&self.state).map_err(|e| e.to_string())? {
            for tab in tabs {
                let mut grid = Grid::new(self.style()?);
                grid.replay(model::fixtures::recording(&tab));
                self.add(tab.pane, grid)?;
            }
        }
        self.render(true)
    }

    fn start(&mut self, id: PaneId, target: Target, notify: Listener) -> Result<(), String> {
        if !self.sessions.contains_key(&id) {
            self.add_grid(id, true)?;
        }
        let grid = self.sessions.get_mut(&id).ok_or("missing grid")?;
        #[cfg(feature = "fixture")]
        if self.fixture {
            grid.replay("");
            return Ok(());
        }
        let launch = match target {
            Target::Host => Launch::shell(),
            Target::Grove { name, .. } => Launch::enter(&name),
        };
        grid.spawn(launch, notify).map_err(|e| format!("{e:?}"))?;
        grid.widget()
            .ok_or("session has no grid")?
            .set_sensitive(true);
        Ok(())
    }

    fn render(&mut self, focus: bool) -> Result<(), String> {
        match model::view(&self.state).map_err(|e| e.to_string())? {
            WindowView::Empty(view) => {
                if self.stack.visible_child().is_some() {
                    return Ok(());
                }
                let page = adw::StatusPage::new();
                page.set_icon_name(Some(view.icon.as_str()));
                page.set_title(view.title.as_str());
                self.stack.add_child(&page);
            }
            WindowView::Tabs(tabs) => {
                self.sessions.retain(|id, grid| {
                    let keep = tabs.iter().any(|tab| tab.pane == *id);
                    if !keep && let Some(widget) = grid.widget() {
                        self.stack.remove(&widget);
                    }
                    keep
                });
                self.waiting.retain(|id, _| self.sessions.contains_key(id));
                self.header.show(tabs);
                if !focus {
                    return Ok(());
                }
                let grid = self
                    .state
                    .focused()
                    .and_then(|id| self.sessions.get(&id))
                    .and_then(Backend::widget)
                    .ok_or("no grid for focused pane")?;
                self.stack.set_visible_child(&grid);
                grid.grab_focus();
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
        assert_eq!(session_event(pane, exited), Event::SessionExited(pane));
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
        let (remaining, _) = model::step(state.take(), Event::CloseTab(id));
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
