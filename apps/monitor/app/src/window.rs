//! Kit frame and navigation. Only Overview has a populated page.
use std::rc::Rc;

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
    show(&window, &options, None)?;
    window.present();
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

fn sidebar(
    window: &adw::ApplicationWindow,
    options: Rc<Options>,
    view: Sidebar,
    machine: &model::Footer,
) -> gtk::Widget {
    let weak = window.downgrade();
    let selected = view.selected().cloned();
    let nav = widgets::sidebar(
        &view,
        move |id| {
            if selected.as_ref() != Some(id)
                && let Some(window) = weak.upgrade()
                && let Err(error) = show(&window, &options, Some(id))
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
    gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&column)
        .build()
        .upcast()
}

fn show(
    window: &adw::ApplicationWindow,
    options: &Rc<Options>,
    selected: Option<&RowId>,
) -> Result<(), ViewError> {
    let (side, title, content) = if let Some(view) = &options.overview {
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
        let page = if Some(id) == nav.selected() {
            overview::page(view)?
        } else {
            widgets::empty_state(&options.empty, |_| {})
        };
        let current = Sidebar::new(
            nav.label().clone(),
            nav.brand().cloned(),
            nav.sections().to_vec(),
            Some(id.clone()),
        )?;
        (
            Some(sidebar(window, options.clone(), current, &view.footer)),
            row.title.clone(),
            page,
        )
    } else {
        (
            None,
            Text::new("Monitor"),
            widgets::empty_state(&options.empty, |_| {}),
        )
    };
    let frame = widgets::app_window(side.as_ref(), &header(window, title)?, &content);
    frame.add_css_class("monitor");
    window.set_content(Some(&frame));
    Ok(())
}
