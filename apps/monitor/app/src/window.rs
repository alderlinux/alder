//! Kit frame and navigation. Only Overview has a populated page.
use std::{cell::RefCell, rc::Rc};

use alder_ui::widgets::{self, WindowAction};
use alder_view::{
    Action, ActionId, Header, HeaderForm, IconName, Label, RowId, Sidebar, Text, Tool, ViewError,
};
use libadwaita::{self as adw, gtk, prelude::*};

use crate::{Options, model, overview};

pub fn present(
    app: &adw::Application,
    options: Rc<Options>,
    (width, height): (i32, i32),
) -> Result<(), ViewError> {
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Monitor")
        .default_width(width)
        .default_height(height)
        .build();
    let screen = Rc::new(Screen {
        window: window.downgrade(),
        empty: options.empty.clone(),
        view: RefCell::new(options.overview.clone()),
        active: RefCell::default(),
    });
    screen.show(None)?;
    window.present();
    if !options.fixture {
        let live = screen.clone();
        crate::live::start(&window, move |view| {
            if let Err(error) = live.refresh(view) {
                tracing::warn!(%error, "cannot refresh Monitor");
            }
        });
    }
    // Navigation callbacks keep only a weak screen. Its lifetime follows
    // this window even for a fixture with no polling task.
    window.connect_destroy(move |_| *screen.active.borrow_mut() = None);
    Ok(())
}

fn tool(id: &str, name: &str) -> Result<Tool, ViewError> {
    Ok(Tool {
        action: Action::new(ActionId::new(id)?, Text::new(name), Label::new(name)?)
            .with_icon(IconName::new(id)?)
            .disabled(),
        active: false,
    })
}

fn header(window: &adw::ApplicationWindow, title: Text) -> Result<gtk::Widget, ViewError> {
    let weak = window.downgrade();
    let bar = widgets::header(
        &Header {
            leading: vec![],
            form: HeaderForm::Title(title),
            trailing: vec![tool("search", "Search")?, tool("menu", "Menu")?],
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

struct Screen {
    window: adw::glib::WeakRef<adw::ApplicationWindow>,
    empty: model::EmptyState,
    view: RefCell<Option<model::OverviewView>>,
    active: RefCell<Option<Active>>,
}

struct Active {
    selected: RowId,
    side: gtk::ScrolledWindow,
    column: gtk::Box,
    page: Option<overview::Page>,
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
        let prior = self.view.replace(next);
        if let Some(active) = self.active.borrow_mut().as_mut()
            && let Some(view) = self.view.borrow().as_ref()
        {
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
                if let Some(page) = &active.page {
                    page.update(view)?;
                }
                return Ok(());
            }
        }
        self.show(None)
    }

    fn show(self: &Rc<Self>, selected: Option<&RowId>) -> Result<(), ViewError> {
        let Some(window) = self.window.upgrade() else {
            return Ok(());
        };
        let (side, title, content) = if let Some(view) = self.view.borrow().as_ref() {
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
            let content = page.as_ref().map_or_else(
                || widgets::empty_state(&self.empty, |_| {}),
                |p| p.root.clone(),
            );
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
            });
            (Some(side.upcast()), row.title.clone(), content)
        } else {
            *self.active.borrow_mut() = None;
            (
                None,
                Text::new("Monitor"),
                widgets::empty_state(&self.empty, |_| {}),
            )
        };
        let frame = widgets::app_window(side.as_ref(), &header(&window, title)?, &content);
        frame.add_css_class("monitor");
        window.set_content(Some(&frame));
        Ok(())
    }
}
