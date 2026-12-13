//! Drive the window model. Sessions live as long as their stable pane id, not
//! as long as the tab is selected, and never hold the window alive.
use crate::backend::{Backend, Launch, Listener, Report, Style, vte::Grid};
use crate::commands::Commands;
use crate::header::{self, Header};
use alder_terminal_model::{self as model, Command, Event, PaneId, Target, WindowView};
use alder_tokens::Tokens;
use alder_view::Text;
use libadwaita::{self as adw, glib, gtk, prelude::*};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

struct Window {
    window: glib::WeakRef<adw::ApplicationWindow>,
    header: Header,
    stack: gtk::Stack,
    sessions: BTreeMap<PaneId, Grid>,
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
    dispatch(&driver, Event::NewTab(Target::Host));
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
            tracing::error!(?id, "could not start the shell");
            Event::SessionExited(id)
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

fn dispatch(driver: &Rc<RefCell<Window>>, event: Event) {
    let mut ui = driver.borrow_mut();
    let before = ui.state.focused();
    let select = matches!(
        event,
        Event::FocusTab(_) | Event::NextTab | Event::PreviousTab
    );
    let (state, command) = model::step(std::mem::take(&mut ui.state), event);
    ui.state = state;
    match command {
        Command::Start(id, target) => {
            if let Err(error) = ui.start(id, target, listener(Rc::downgrade(driver), id)) {
                tracing::error!(?id, %error, "could not open tab");
                drop(ui);
                dispatch(driver, Event::SessionExited(id));
                return;
            }
        }
        Command::CloseWindow => {
            if let Some(window) = ui.window.upgrade() {
                window.close();
            }
            return;
        }
        Command::IdExhausted => tracing::error!("no remaining pane identifiers"),
        Command::None => (),
    }
    let focus = select || before != ui.state.focused();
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
        let mut grid = Grid::new(self.style()?);
        #[cfg(feature = "fixture")]
        if self.fixture {
            grid.replay("");
            return self.add(id, grid);
        }
        let launch = match target {
            Target::Host => Launch::shell(),
            Target::Grove { .. } => return Err("no live grove target".into()),
        };
        grid.spawn(launch, notify).map_err(|e| format!("{e:?}"))?;
        self.add(id, grid)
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
