//! The window: the sidebar, the header and the selected page, rebuilt from the model's view after
//! every event. The focused control keeps the focus, by name.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use alder_config_gio::Store;
use alder_settings_model::{self as model, Body, Command, Event, Page, State};
use alder_tokens::Tokens;
use alder_ui::widgets::{self, WindowAction};
use alder_view::{Header, HeaderForm, IconName, RowId, Text, ViewError};
use libadwaita::gtk;
use libadwaita::gtk::prelude::*;
use libadwaita::{self as adw, gio, glib, prelude::*};

use crate::page::{self, Send};

struct Screen {
    window: adw::ApplicationWindow,
    tokens: Tokens,
    /// The real configuration, absent for a fixture. Only read here; writing is #414.
    store: Option<Store>,
    state: RefCell<State>,
}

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
        if ["page-", "style-", "accent-", "frost", "wallpaper"]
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
        let content = match &view.body {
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
        let had = focused(&self.window);
        self.window.set_content(Some(&frame));
        if let Some(widget) = had.and_then(|name| find(&frame, &name)) {
            widget.grab_focus();
        }
        Ok(())
    }

    fn apply(self: &Rc<Self>, event: Event) {
        let (next, command) = model::step(self.state.borrow().clone(), event);
        *self.state.borrow_mut() = next;
        self.carry_out(command);
        if let Err(error) = self.render() {
            tracing::error!(%error, "cannot draw Settings");
        }
    }

    fn carry_out(self: &Rc<Self>, command: Command) {
        match command {
            Command::None => {}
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
        store,
        state: RefCell::new(state),
    });
    screen.render()?;
    // The window keeps its screen: the widgets hold only weak links to it. The stylesheet
    // alone follows a change of scheme, so nothing here is drawn again for one.
    let held = RefCell::new(Some(screen));
    window.connect_destroy(move |_| {
        held.borrow_mut().take();
    });
    window.present();
    Ok(())
}
