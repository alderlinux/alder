//! Kit frame, navigation and per-window samples.
use std::{cell::RefCell, rc::Rc};

use alder_apps::door::MonitorDoor;
use alder_monitor_model::apps::{Choices, Event, StopTarget};
use alder_monitor_model::{InitialScreen, ProcessGroup, loading::FailureReason};
use alder_ui::widgets::{self, WindowAction};
use alder_view::{
    Action, ActionId, Header, HeaderForm, IconName, Label, RowId, Sidebar, Text, Tool, ViewError,
};
use libadwaita::{self as adw, gtk, prelude::*};

use crate::{Options, live::LiveUpdate, model, overview};

/// The application holds only a weak link to the window's screen, so
/// activation can reuse it without keeping a closed window or worker alive.
pub fn presenter(
    options: Options,
    size: (i32, i32),
) -> impl Fn(&adw::Application, Option<MonitorDoor>) {
    let current = RefCell::new(std::rc::Weak::<Screen>::new());
    move |app, target| {
        // A last sample may still own the screen after its window closed.
        let existing = current.borrow().upgrade().filter(|screen| {
            screen
                .window
                .upgrade()
                .is_some_and(|window| window.is_visible())
        });
        let result = if let Some(screen) = existing {
            screen.present(target)
        } else {
            create(app, &options, size, target).map(|screen| {
                current.replace(Rc::downgrade(&screen));
            })
        };
        if let Err(error) = result {
            tracing::error!(%error, "cannot display Monitor");
            if app.active_window().is_none() {
                app.quit();
            }
        }
    }
}

fn create(
    app: &adw::Application,
    options: &Options,
    (width, height): (i32, i32),
    target: Option<MonitorDoor>,
) -> Result<Rc<Screen>, ViewError> {
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Monitor")
        .default_width(width)
        .default_height(height)
        .build();
    let mut choices = Choices::default();
    if options.initial_page == Some("apps") && options.process_mode == model::processes::Mode::ByApp
    {
        choices.toggle(ProcessGroup::Grove(alder_proc::GroveKey::new("rust")));
    }
    choices.search(options.query.clone());
    let mut process_choices = model::processes::Choices::default();
    process_choices.select(options.selected_process);
    let ender = crate::end::Ender::new(&window, options.ending.clone(), options.fixture);
    let initial_mode = if options.overview.is_some() {
        ScreenMode::Ready
    } else if !options.fixture {
        ScreenMode::Loading
    } else {
        match options.screen {
            InitialScreen::Normal => ScreenMode::Empty,
            InitialScreen::Loading => ScreenMode::Loading,
            InitialScreen::ReadingFailed => ScreenMode::Failed(FailureReason::TimedOut),
        }
    };
    let screen = Rc::new(Screen {
        ender,
        window: window.downgrade(),
        empty: options.empty.clone(),
        fixture: options.fixture,
        mode: RefCell::new(initial_mode),
        view: RefCell::new(options.overview.clone()),
        active: RefCell::default(),
        sample: RefCell::new(options.sample.clone()),
        choices: Rc::new(RefCell::new(choices)),
        process_mode: Rc::new(RefCell::new(options.process_mode)),
        process_choices: Rc::new(RefCell::new(process_choices)),
        startup_initial: RefCell::new(options.startup.clone()),
        connection: Default::default(),
        groves: RefCell::default(),
        live: RefCell::default(),
    });
    if target.is_none() {
        let initial = options.initial_page.map(RowId::new).transpose()?;
        screen.show(initial.as_ref())?;
    }
    screen.present(target)?;
    // A fixture may start with Force quit already on offer.
    if let Some(job) = screen.ender.with(crate::model::ending::Ending::offerable) {
        screen.ender.step(crate::model::ending::Event::Review(job));
    }
    if !options.fixture {
        let groves = Rc::new(crate::link::GroveLink::open());
        *screen.groves.borrow_mut() = Some(groves.clone());
        let weak = Rc::downgrade(&screen);
        let live = crate::live::start(&window, groves, move |update| {
            let Some(screen) = weak.upgrade() else { return };
            let result = match update {
                LiveUpdate::Loading => screen.set_loading(),
                LiveUpdate::Failed(reason) => screen.set_failed(reason),
                LiveUpdate::Ready(view) => screen.refresh(Some(*view)),
            };
            if let Err(error) = result {
                tracing::warn!(%error, "cannot refresh Monitor");
            }
        });
        *screen.live.borrow_mut() = Some(live);
    }
    // Navigation callbacks keep only a weak screen. Its lifetime follows
    // this window even for a fixture with no polling task.
    let owner = screen.clone();
    window.connect_destroy(move |_| {
        let live = owner.live.borrow_mut().take();
        if let Some(live) = live {
            live.close();
        }
        owner.groves.borrow_mut().take();
        *owner.active.borrow_mut() = None;
    });
    Ok(screen)
}

fn tool(id: &str, name: &str) -> Result<Tool, ViewError> {
    Ok(Tool {
        action: Action::new(ActionId::new(id)?, Text::new(name), Label::new(name)?)
            .with_icon(IconName::new(id)?)
            .disabled(),
        active: false,
    })
}

fn header(
    window: &adw::ApplicationWindow,
    title: Text,
    tools: Option<&gtk::Box>,
) -> Result<gtk::Widget, ViewError> {
    let weak = window.downgrade();
    let bar = widgets::header(
        &Header {
            leading: vec![],
            form: HeaderForm::Title(title),
            trailing: if tools.is_some() {
                vec![tool("menu", "Menu")?]
            } else {
                vec![tool("search", "Search")?, tool("menu", "Menu")?]
            },
        },
        |_| {},
        |_| {},
        move |action| {
            let Some(window) = weak.upgrade() else { return };
            match action {
                WindowAction::Minimize => window.minimize(),
                WindowAction::Maximize if window.is_maximized() => window.unmaximize(),
                WindowAction::Maximize => window.maximize(),
                WindowAction::Close => window.close(),
            }
        },
    );
    if let Some(tools) = tools
        && let Some(container) = bar.downcast_ref::<gtk::Box>()
    {
        container.insert_child_after(tools, container.first_child().as_ref());
    }
    Ok(gtk::WindowHandle::builder().child(&bar).build().upcast())
}

fn footer(view: &model::Footer) -> gtk::Box {
    let foot = gtk::Box::new(gtk::Orientation::Vertical, 0);
    foot.add_css_class("machine");
    if let Some(release) = &view.release {
        foot.append(&overview::label(release.as_str(), "strong"));
    }
    let mut details = Vec::new();
    if let Some(cpu) = &view.processor {
        details.push(format!("{}-core {}", view.cores, cpu.as_str()));
    }
    details.push(view.memory.to_string());
    if let Some(up) = view.uptime {
        details.push(format!("up {up}"));
    }
    let line = overview::label(&details.join(" · "), "secondary");
    line.set_wrap(true);
    foot.append(&line);
    foot
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ScreenMode {
    Empty,
    Loading,
    Failed(FailureReason),
    Ready,
}

struct Screen {
    window: adw::glib::WeakRef<adw::ApplicationWindow>,
    empty: model::EmptyState,
    fixture: bool,
    mode: RefCell<ScreenMode>,
    view: RefCell<Option<model::OverviewView>>,
    active: RefCell<Option<Active>>,
    sample: RefCell<Option<model::Readings>>,
    choices: Rc<RefCell<Choices>>,
    process_mode: Rc<RefCell<model::processes::Mode>>,
    process_choices: Rc<RefCell<model::processes::Choices>>,
    startup_initial: RefCell<Option<model::startup::StartupState>>,
    /// The connection chosen on the Network page.
    connection: crate::network::Chosen,
    ender: Rc<crate::end::Ender>,
    groves: RefCell<Option<Rc<crate::link::GroveLink>>>,
    live: RefCell<Option<crate::live::Live>>,
}

struct Active {
    selected: RowId,
    side: gtk::ScrolledWindow,
    column: gtk::Box,
    page: Option<overview::Page>,
    processor: Option<crate::processor::Page>,
    memory: Option<crate::memory::Page>,
    graphics: Option<crate::graphics::Page>,
    storage: Option<crate::storage::Page>,
    network: Option<Rc<crate::network::Page>>,
    power: Option<Rc<crate::power::Page>>,
    apps: Option<Rc<crate::apps::Page>>,
    startup: Option<Rc<crate::startup::Page>>,
}

// The Monitor sidebar has one focus stop per row and no trailing actions.
// Keep the focused id (which need not be the selected id) across samples.
fn stops(column: &gtk::Box, nav: &Sidebar) -> Vec<(RowId, gtk::Widget)> {
    let buttons = std::iter::successors(column.first_child().and_then(|s| s.first_child()), |w| {
        w.next_sibling()
    })
    .filter(|w| w.is_focusable());
    nav.sections()
        .iter()
        .flat_map(|s| &s.rows)
        .map(|r| r.id.clone())
        .zip(buttons)
        .collect()
}

// Keep the kit's buttons (including keyboard focus and a pending click)
// while only their figures change. Fall back to a complete kit render on
// hotplug or if the kit no longer exposes these trailing labels.
fn refresh_figures(column: &gtk::Box, old: &Sidebar, new: &Sidebar) -> bool {
    let buttons = stops(column, old);
    let rows = new.sections().iter().flat_map(|s| &s.rows);
    if buttons.len() != rows.clone().count() {
        return false;
    }
    for ((id, button), row) in buttons.into_iter().zip(rows) {
        if id != row.id {
            return false;
        }
        let tail = button
            .first_child()
            .and_then(|line| line.last_child())
            .and_then(|w| w.downcast::<gtk::Label>().ok());
        match (&row.trailing, tail) {
            (alder_view::Trailing::None, None) => continue,
            (alder_view::Trailing::Text(value), Some(label))
                if label.has_css_class("alder-tail") =>
            {
                label.set_text(value.as_str())
            }
            (alder_view::Trailing::Count(value), Some(label))
                if label.has_css_class("alder-badge") =>
            {
                label.set_text(&value.to_string())
            }
            _ => return false,
        }
        button.update_property(&[gtk::accessible::Property::Label(row.label.as_str())]);
    }
    true
}

impl Screen {
    fn present(self: &Rc<Self>, target: Option<MonitorDoor>) -> Result<(), ViewError> {
        if let Some(door) = target {
            self.choices.borrow_mut().step(Event::Open(door));
            let page = self.active.borrow().as_ref().and_then(|a| a.apps.clone());
            if let Some(page) = page {
                page.open()?;
            } else {
                self.show(Some(&RowId::new("apps")?))?;
            }
        }
        if let Some(window) = self.window.upgrade() {
            window.present();
        }
        Ok(())
    }

    fn confirm(self: &Rc<Self>, target: StopTarget) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let dialog = adw::AlertDialog::builder()
            .heading(format!("Stop {}?", target.key.as_str()))
            .body(if self.sample.borrow().is_some() {
                "This stops the sample grove only."
            } else {
                "This stops the programs running in the grove. Unsaved work may be lost."
            })
            .build();
        dialog.add_response("cancel", "Cancel");
        dialog.add_response("stop", "Stop grove");
        dialog.set_response_appearance("stop", adw::ResponseAppearance::Destructive);
        dialog.set_default_response(Some("cancel"));
        dialog.set_close_response("cancel");
        let weak = Rc::downgrade(self);
        dialog.connect_response(None, move |_, reply| {
            if reply == "stop"
                && let Some(screen) = weak.upgrade()
            {
                screen.stop(target.clone());
            }
        });
        dialog.present(Some(&window));
    }

    fn stop(self: &Rc<Self>, target: StopTarget) {
        let mut sample = self.sample.borrow().clone();
        if let Some(r) = &mut sample {
            if model::fixtures::after_stop_target(r, &target).is_some() {
                let next = model::overview(r);
                self.sample.replace(sample);
                if let Err(error) = self.refresh(Some(next)) {
                    tracing::warn!(%error, "Cannot refresh sample");
                }
            } else {
                self.stop_failed();
            }
            return;
        }
        let Some(groves) = self.groves.borrow().clone() else {
            self.stop_failed();
            return;
        };
        let weak = Rc::downgrade(self);
        groves.stop(target, move |ok| {
            if !ok && let Some(screen) = weak.upgrade() {
                screen.stop_failed();
            }
        });
    }

    fn set_loading(self: &Rc<Self>) -> Result<(), ViewError> {
        *self.mode.borrow_mut() = ScreenMode::Loading;
        self.view.replace(None);
        self.show(None)
    }

    fn set_failed(self: &Rc<Self>, reason: FailureReason) -> Result<(), ViewError> {
        *self.mode.borrow_mut() = ScreenMode::Failed(reason);
        self.view.replace(None);
        self.show(None)
    }

    fn retry(&self) {
        let live = self.live.borrow().clone();
        if let Some(live) = live {
            live.retry();
        }
    }

    fn stop_failed(&self) {
        if let Some(window) = self.window.upgrade() {
            let dialog = adw::AlertDialog::new(
                Some("Could not stop the grove"),
                Some("Check its status in Groves."),
            );
            dialog.add_response("close", "Close");
            dialog.present(Some(&window));
        }
    }

    fn sidebar(self: &Rc<Self>, view: Sidebar, machine: &model::Footer) -> gtk::Box {
        let weak = Rc::downgrade(self);
        let selected = view.selected().cloned();
        let nav = widgets::sidebar(
            &view,
            move |id| {
                if selected.as_ref() != Some(id)
                    && let Some(screen) = weak.upgrade()
                    && let Err(error) = screen.show(Some(id))
                {
                    tracing::warn!(%error, "cannot display Monitor page");
                }
            },
            |_| {},
        );
        nav.set_vexpand(true);
        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        column.append(&nav);
        column.append(&footer(machine));
        column
    }

    fn refresh(self: &Rc<Self>, next: Option<model::OverviewView>) -> Result<(), ViewError> {
        if next.is_some() {
            *self.mode.borrow_mut() = ScreenMode::Ready;
        }
        if let Some(apps) = next.as_ref().and_then(|v| v.apps.as_ref()) {
            self.ender.step(crate::model::ending::Event::Observed {
                now: self.ender.now(),
                alive: apps.alive.clone(),
            });
        }
        let prior = self.view.replace(next);
        let current_view = self.view.borrow().clone();
        let handled = {
            let mut active_slot = self.active.borrow_mut();
            if let (Some(active), Some(view)) = (active_slot.as_mut(), current_view.as_ref()) {
                let nav = view.sidebar.as_ref().map_err(Clone::clone)?;
                if nav
                    .sections()
                    .iter()
                    .flat_map(|s| &s.rows)
                    .any(|r| r.id == active.selected)
                {
                    if prior.as_ref().is_none_or(|old| old.footer != view.footer)
                        && let Some(previous) = active.column.last_child()
                    {
                        active.column.remove(&previous);
                        active.column.append(&footer(&view.footer));
                    }
                    if prior
                        .as_ref()
                        .and_then(|old| old.sidebar.as_ref().ok())
                        .is_none_or(|old| old != nav && !refresh_figures(&active.column, old, nav))
                    {
                        let current = Sidebar::new(
                            nav.label().clone(),
                            nav.brand().cloned(),
                            nav.sections().to_vec(),
                            Some(active.selected.clone()),
                        )?;
                        let focused = prior
                            .as_ref()
                            .and_then(|v| v.sidebar.as_ref().ok())
                            .and_then(|old| {
                                stops(&active.column, old)
                                    .into_iter()
                                    .find(|(_, w)| w.has_focus())
                                    .map(|(id, _)| id)
                            });
                        active.column = self.sidebar(current, &view.footer);
                        active.side.set_child(Some(&active.column));
                        if let Some(id) = focused
                            && let Some((_, button)) = stops(&active.column, nav)
                                .into_iter()
                                .find(|(key, _)| *key == id)
                        {
                            button.grab_focus();
                        }
                    }
                    if let Some(apps) = &active.apps {
                        apps.update(view)?;
                    }
                    if let Some(page) = &active.processor {
                        page.update(view)?;
                    }
                    if let Some(page) = &active.memory {
                        page.update(view)?;
                    }
                    if let Some(page) = &active.graphics {
                        page.update(view)?;
                    }
                    if let Some(page) = &active.storage {
                        page.update(view)?;
                    }
                    if let Some(page) = &active.network {
                        page.update(view)?;
                    }
                    if let Some(page) = &active.power {
                        page.update(view)?;
                    }
                    if let Some(page) = &active.page {
                        page.update(view)?;
                    }
                    let _ = &active.startup;
                    true
                } else {
                    false
                }
            } else {
                false
            }
        };
        if handled {
            return Ok(());
        }
        if self.choices.borrow().pending() {
            self.show(Some(&RowId::new("apps")?))
        } else {
            self.show(None)
        }
    }

    fn show(self: &Rc<Self>, selected: Option<&RowId>) -> Result<(), ViewError> {
        let Some(window) = self.window.upgrade() else {
            return Ok(());
        };
        let current_view = self.view.borrow().clone();
        let (side, title, content, tools) = if let Some(view) = current_view.as_ref() {
            let nav = view.sidebar.as_ref().map_err(Clone::clone)?;
            let id = selected
                .or(nav.selected())
                .ok_or(ViewError::UnknownSelection)?;
            let row = nav
                .sections()
                .iter()
                .flat_map(|s| &s.rows)
                .find(|r| &r.id == id)
                .ok_or(ViewError::UnknownSelection)?;
            let page = (Some(id) == nav.selected())
                .then(|| overview::Page::new(view))
                .transpose()?;
            let weak = Rc::downgrade(self);
            let apps = (id.as_str() == "apps")
                .then(|| {
                    crate::apps::Page::new(
                        view,
                        self.choices.clone(),
                        self.process_mode.clone(),
                        self.process_choices.clone(),
                        self.sample.borrow().is_some(),
                        self.ender.clone(),
                        move |target| {
                            if let Some(screen) = weak.upgrade() {
                                screen.confirm(target);
                            }
                        },
                    )
                })
                .transpose()?;
            let processor = (id.as_str() == "cpu")
                .then(|| crate::processor::Page::new(view))
                .transpose()?;
            let memory = (id.as_str() == "memory")
                .then(|| crate::memory::Page::new(view))
                .transpose()?;
            let graphics = (id.as_str() == "gpu")
                .then(|| crate::graphics::Page::new(view))
                .transpose()?;
            let storage = (id.as_str() == "disk")
                .then(|| crate::storage::Page::new(view))
                .transpose()?;
            let network = (id.as_str() == "net")
                .then(|| crate::network::Page::new(view, self.connection.clone()))
                .transpose()?;
            let power = (id.as_str() == "power")
                .then(|| crate::power::Page::new(view, self.fixture))
                .transpose()?;
            let weak_startup = Rc::downgrade(self);
            let startup = (id.as_str() == "startup")
                .then(|| {
                    let seeded = self.startup_initial.borrow().clone();
                    crate::startup::Page::new(seeded, self.fixture, move |count| {
                        if let Some(screen) = weak_startup.upgrade() {
                            let mut sample = screen.sample.borrow().clone();
                            if let Some(r) = &mut sample {
                                r.startup_apps = count;
                                let next = model::overview(r);
                                screen.sample.replace(sample);
                                let _ = screen.refresh(Some(next));
                            }
                        }
                    })
                })
                .transpose()?;
            let tools = apps.as_ref().map(|a| a.tools.clone());
            let content = if let Some(p) = &page {
                p.root.clone()
            } else if let Some(p) = &processor {
                p.root.clone().upcast()
            } else if let Some(p) = &memory {
                p.root.clone().upcast()
            } else if let Some(p) = &graphics {
                p.root.clone().upcast()
            } else if let Some(p) = &storage {
                p.root.clone().upcast()
            } else if let Some(p) = &network {
                p.root.clone().upcast()
            } else if let Some(p) = &power {
                p.root.clone().upcast()
            } else if let Some(a) = &apps {
                a.root.clone().upcast()
            } else if let Some(s) = &startup {
                s.root.clone().upcast()
            } else {
                widgets::empty_state(&self.empty, |_| {})
            };
            let current = Sidebar::new(
                nav.label().clone(),
                nav.brand().cloned(),
                nav.sections().to_vec(),
                Some(id.clone()),
            )?;
            let column = self.sidebar(current, &view.footer);
            let side = gtk::ScrolledWindow::builder()
                .hscrollbar_policy(gtk::PolicyType::Never)
                .child(&column)
                .build();
            *self.active.borrow_mut() = Some(Active {
                selected: id.clone(),
                side: side.clone(),
                column,
                page,
                processor,
                memory,
                graphics,
                storage,
                network,
                power,
                apps,
                startup,
            });
            let title = if matches!(
                id.as_str(),
                "cpu" | "memory" | "gpu" | "disk" | "net" | "power" | "startup"
            ) {
                Text::new("")
            } else {
                row.title.clone()
            };
            (Some(side.upcast()), title, content, tools)
        } else {
            *self.active.borrow_mut() = None;
            match *self.mode.borrow() {
                ScreenMode::Loading => {
                    let load = model::loading::loading_view()?;
                    let nav = widgets::sidebar(&load.sidebar, |_| {}, |_| {});
                    nav.set_vexpand(true);
                    let side = gtk::ScrolledWindow::builder()
                        .hscrollbar_policy(gtk::PolicyType::Never)
                        .child(&nav)
                        .build();
                    let content = crate::loading::page(&load)?;
                    (Some(side.upcast()), Text::new("Overview"), content, None)
                }
                ScreenMode::Failed(reason) => {
                    let sidebar_view = model::loading::empty_sidebar()?;
                    let nav = widgets::sidebar(&sidebar_view, |_| {}, |_| {});
                    nav.set_vexpand(true);
                    let side = gtk::ScrolledWindow::builder()
                        .hscrollbar_policy(gtk::PolicyType::Never)
                        .child(&nav)
                        .build();
                    let weak = Rc::downgrade(self);
                    let content = crate::loading::failed(reason, move || {
                        if let Some(screen) = weak.upgrade() {
                            screen.retry();
                        }
                    })?;
                    (Some(side.upcast()), Text::new("Overview"), content, None)
                }
                ScreenMode::Empty | ScreenMode::Ready => (
                    None,
                    Text::new("Monitor"),
                    widgets::empty_state(&self.empty, |_| {}),
                    None,
                ),
            }
        };
        let frame = widgets::app_window(
            side.as_ref(),
            &header(&window, title, tools.as_ref())?,
            &content,
        );
        frame.add_css_class("monitor");
        window.set_content(Some(&frame));
        Ok(())
    }
}
