//! GTK binding for one browser. Only a folder change replaces the frame; selecting a tile
//! updates the model and footer without rebuilding the grid or moving its scroll position.
use std::{cell::RefCell, rc::Rc};

use alder_command::{Chord, CommandId};
use alder_fileops::MemFs;
use alder_files_model::{
    self as model, BrowserView, Command, Event, State, WindowView, controls::Controls,
};
use alder_ui::widgets::{self, WindowAction};
use alder_view::{Text, Toast, Tone};
use libadwaita::{
    self as adw, glib,
    gtk::{self, gdk},
    prelude::*,
};

pub struct Browser {
    window: glib::WeakRef<adw::ApplicationWindow>,
    state: RefCell<State>,
    tree: Rc<MemFs>,
    icon_size: i32,
}

fn chord(key: gdk::Key, modifiers: gdk::ModifierType) -> Option<Chord> {
    use gdk::ModifierType as M;
    let name = match key {
        gdk::Key::Left => "Left",
        gdk::Key::Right => "Right",
        gdk::Key::Up => "Up",
        gdk::Key::Down => "Down",
        gdk::Key::Return | gdk::Key::KP_Enter => "Enter",
        gdk::Key::BackSpace => "Backspace",
        _ => return None,
    };
    if modifiers
        .intersects(M::SHIFT_MASK | M::CONTROL_MASK | M::SUPER_MASK | M::META_MASK | M::HYPER_MASK)
    {
        return None;
    }
    let prefix = if modifiers.contains(M::ALT_MASK) {
        "Alt+"
    } else {
        ""
    };
    Chord::parse(&format!("{prefix}{name}")).ok()
}

fn caption(view: &BrowserView) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.add_css_class("files-caption");
    let title = gtk::Label::new(Some(&format!("In {}", view.title.as_str()).to_uppercase()));
    title.add_css_class("files-heading");
    title.set_xalign(0.0);
    title.set_hexpand(true);
    row.append(&title);
    if let Some(grove) = &view.grove {
        row.append(&widgets::chip(grove));
    }
    let field = match view.sort.field {
        model::SortField::Name => "Name",
        model::SortField::Modified => "Modified",
        model::SortField::Size => "Size",
        model::SortField::Type => "Type",
    };
    let direction = if view.sort.descending { "↑" } else { "↓" };
    let group = if view.sort.folders_first {
        " · folders first"
    } else {
        ""
    };
    let sort = gtk::Label::new(Some(&format!("{field} {direction}{group}")));
    sort.add_css_class("files-sort");
    row.append(&sort);
    row
}

fn footer(view: &BrowserView) -> (gtk::Box, gtk::Label) {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.add_css_class("files-foot");
    let summary = gtk::Label::new(Some(&view.status.to_string()));
    summary.set_xalign(0.0);
    summary.set_hexpand(true);
    row.append(&summary);
    let selection = gtk::Label::new(view.selection.as_ref().map(ToString::to_string).as_deref());
    selection.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    row.append(&selection);
    (row, selection)
}

impl Browser {
    pub fn show(
        window: &adw::ApplicationWindow,
        state: State,
        tree: Rc<MemFs>,
        icon_size: i32,
    ) -> Result<(), String> {
        let browser = Rc::new(Self {
            window: window.downgrade(),
            state: RefCell::new(state),
            tree,
            icon_size,
        });
        browser.render(window)
    }

    fn view(&self) -> Result<Box<BrowserView>, String> {
        match model::view(&self.state.borrow()).map_err(|e| e.to_string())? {
            WindowView::Browser(v) => Ok(v),
            WindowView::Empty(_) => Err("no path in browser".into()),
        }
    }

    fn key_at(&self, pos: u32) -> Option<model::EntryKey> {
        self.state
            .borrow()
            .entries()
            .get(usize::try_from(pos).ok()?)
            .map(model::Item::key)
    }

    fn dispatch(self: &Rc<Self>, event: Event) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let (mut next, cmd) = model::step(self.state.take(), event);
        match cmd {
            Command::None => {
                self.state.replace(next);
            }
            Command::Open(_, _) => {
                self.state.replace(next);
                let message = Toast {
                    text: Text::new("Sample files cannot be opened."),
                    tone: Tone::Neutral,
                    undo: None,
                };
                if let Some(overlay) = window.content().and_downcast::<gtk::Overlay>() {
                    // Replace the previous toast, including its hidden revealer.
                    if let Some(old) = overlay
                        .last_child()
                        .filter(|w| w.has_css_class("sample-toast"))
                    {
                        overlay.remove_overlay(&old);
                    }
                    let toast = widgets::toast(&message, |_| {}, || {});
                    toast.add_css_class("sample-toast");
                    toast.set_halign(gtk::Align::Center);
                    toast.set_valign(gtk::Align::End);
                    overlay.add_overlay(&toast);
                }
            }
            Command::List(id, path) => {
                let result = model::fixtures::listing(&self.tree, &path);
                let follow;
                (next, follow) = model::step(next, Event::Listed(id, result));
                self.state.replace(next);
                match follow {
                    Command::None => (),
                    Command::List(..) | Command::Open(..) => {
                        tracing::error!("unexpected command after listing")
                    }
                }
                if let Err(reason) = self.render(&window) {
                    tracing::error!(%reason, "cannot show folder");
                }
            }
        }
    }

    fn sidebar(self: &Rc<Self>, controls: &Rc<Controls>) -> gtk::Widget {
        let side = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let this = self.clone();
        let actions = controls.clone();
        let places = widgets::sidebar(
            &controls.places,
            move |id| {
                if let Some(event) = actions.place(id) {
                    this.dispatch(event);
                }
            },
            |_| {},
        );
        let scroll = gtk::ScrolledWindow::builder()
            .vexpand(true)
            .propagate_natural_width(true)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&places)
            .build();
        side.append(&scroll);
        side.append(&widgets::sidebar(&controls.foot, |_| {}, |_| {}));
        side.upcast()
    }

    fn header(self: &Rc<Self>, controls: &Rc<Controls>, grid: &gtk::GridView) -> gtk::Widget {
        let this = self.clone();
        let toolbar = controls.clone();
        let crumbs = controls.clone();
        let grid = grid.clone();
        let navigate = self.clone();
        let window = self.window.clone();
        widgets::header(
            &controls.header,
            move |id| {
                let Ok(id) = CommandId::new(id.as_str()) else {
                    tracing::error!(id = id.as_str(), "invalid header action");
                    return;
                };
                let event = toolbar.event(&this.state.borrow(), &id);
                if let Some(event) = event {
                    this.dispatch(event);
                }
                if id.as_str() == "grid" {
                    grid.grab_focus();
                }
            },
            move |index| {
                if let Some(event) = crumbs.crumb(index) {
                    navigate.dispatch(event);
                }
            },
            move |action| {
                let Some(window) = window.upgrade() else {
                    return;
                };
                match action {
                    WindowAction::Minimize => window.minimize(),
                    WindowAction::Maximize if window.is_maximized() => window.unmaximize(),
                    WindowAction::Maximize => window.maximize(),
                    WindowAction::Close => window.close(),
                }
            },
        )
    }

    fn render(self: &Rc<Self>, window: &adw::ApplicationWindow) -> Result<(), String> {
        let view = self.view()?;
        let controls =
            Rc::new(Controls::new(&self.state.borrow(), &view).map_err(|e| e.to_string())?);
        let (grid, selection) = crate::grid::grid(&view.entries, self.icon_size);
        let (foot, summary) = footer(&view);
        let select = self.clone();
        selection.connect_selected_notify(move |s| {
            let keys = select.key_at(s.selected()).into_iter().collect();
            select.dispatch(Event::Select(keys));
            let message = select.state.borrow().selection_summary();
            summary.set_label(&message.map(|m| m.to_string()).unwrap_or_default());
        });
        let activate = self.clone();
        grid.connect_activate(move |_, pos| {
            if let Some(key) = activate.key_at(pos) {
                activate.dispatch(Event::Activate(key));
            }
        });
        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        content.append(&caption(&view));
        match &view.load {
            model::Load::Failed(error) => {
                tracing::error!(%error, "cannot read sample folder");
                let reason = gtk::Label::new(Some(&error.to_string()));
                reason.set_vexpand(true);
                content.append(&reason);
            }
            model::Load::IdExhausted => return Err("no listing request id available".into()),
            model::Load::Idle | model::Load::Loading(_) => {
                let scroll = gtk::ScrolledWindow::builder()
                    .vexpand(true)
                    .child(&grid)
                    .build();
                content.append(&scroll);
            }
        }
        content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        content.append(&foot);
        let side = self.sidebar(&controls);
        let header = self.header(&controls, &grid);
        let frame = widgets::app_window(Some(&side), &header, content.upcast_ref());
        frame.add_css_class("files");
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let this = self.clone();
        let tiles = grid.clone();
        keys.connect_key_pressed(move |_, key, _, mods| {
            let Some(chord) = chord(key, mods) else {
                return glib::Propagation::Proceed;
            };
            let in_grid = tiles.has_focus() || tiles.focus_child().is_some();
            let Some(id) = controls.resolve(&chord, in_grid) else {
                return glib::Propagation::Proceed;
            };
            let event = controls.event(&this.state.borrow(), id);
            match event {
                Some(Event::Select(keys)) => {
                    let pos = keys
                        .first()
                        .and_then(|key| this.state.borrow().position(key));
                    if let Some(pos) = pos.and_then(|p| u32::try_from(p).ok()) {
                        selection.set_selected(pos);
                        tiles.scroll_to(pos, gtk::ListScrollFlags::FOCUS, None);
                    }
                }
                Some(event) => this.dispatch(event),
                None => (),
            }
            glib::Propagation::Stop
        });
        frame.add_controller(keys);
        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&frame));
        window.set_content(Some(&overlay));
        grid.grab_focus();
        Ok(())
    }
}
