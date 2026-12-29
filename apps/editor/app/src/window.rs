//! A window owns its model. Switching tabs never re-creates a buffer or its undo history.
#[cfg(test)]
mod display_tests;
mod quick_open;

use crate::{
    chrome::{self, SendEvent},
    commands::{Action, Commands},
    files::{self, Decoded, Watches},
    find::Find,
    focus::{self, Focus},
    guides,
    outline::OutlinePane,
    persist::{self, Clock, Outcome, Persist},
};
#[cfg(feature = "fixture")]
use alder_apps::open::FakeLauncher;
use alder_apps::{Apps, open::Launcher};
use alder_apps_gio::{Dirs, GioApps, GioLauncher};
use alder_config::ConfigStore;
use alder_editor_model::{
    self as model, Caret, Command, DocumentId, Event, Pane, SaveState, State, Tab, WindowView,
    drafts::Store, settings,
};
use alder_fileops::Path;
use alder_fileops_gio::GioFs;
use alder_theme_bridges::{
    Mode,
    sourceview::{STYLES_DIR, scheme_id},
};
use alder_tokens::Tokens;
use alder_ui::widgets;
use alder_view::{
    Action as ViewAction, ActionId, Banner, Confirm, Emphasis, IconName, Label, Text, Toast, Tone,
};
use groves_core::{fake::FakeGroves, location::Roots, port::Groves};
use libadwaita::{self as adw, glib, gtk, prelude::*};
use sourceview5::{
    Buffer, LanguageManager, StyleSchemeManager, View,
    prelude::{BufferExt, ViewExt},
};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    num::NonZeroU32,
    rc::Rc,
    time::Duration,
};

/// How often the watches are looked at. Events arrive on the adapter's own thread.
const DISK_POLL: Duration = Duration::from_millis(250);

struct Handoff {
    roots: Option<Roots>,
    groves: Box<dyn Groves>,
    apps: Box<dyn Apps>,
    launcher: Box<dyn Launcher>,
    fixture: bool,
}

/// The single Groves/launcher factory: fixture ports for named examples, or live `groves-client`
/// and `alder-apps-gio` ports (degrading gracefully when no Groves daemon is running).
fn handoff(_options: &super::Options) -> Handoff {
    #[cfg(feature = "fixture")]
    if let Some(model::fixtures::Script {
        roots,
        groves,
        apps,
    }) = _options.script.clone()
    {
        return Handoff {
            roots: Some(roots),
            groves: Box::new(groves),
            apps: Box::new(apps),
            launcher: Box::new(FakeLauncher::new()),
            fixture: true,
        };
    }
    let home = glib::home_dir();
    let roots = Roots {
        groves: home.join("Groves"),
        home,
    };
    let groves: Box<dyn Groves> = match groves_client::GroveClient::connect(roots.clone()) {
        Ok(client) => Box::new(client),
        Err(error) => {
            tracing::debug!(%error, "Groves service unavailable; grove handoffs disabled");
            Box::new(FakeGroves::unavailable())
        }
    };
    Handoff {
        roots: Some(roots),
        groves,
        apps: Box::new(GioApps::new(Dirs::from_environment())),
        launcher: Box::new(GioLauncher::new(|| None)),
        fixture: false,
    }
}

pub(crate) struct Window {
    handoff: Handoff,
    fs: RefCell<GioFs>,
    watches: RefCell<Watches>,
    persist: RefCell<Persist>,
    /// Documents kept for a newer Editor.
    newer: usize,
    /// Text a new page starts with.
    seeds: RefCell<BTreeMap<DocumentId, String>>,
    /// Set while Editor itself replaces a buffer's text: those edits are not the user's.
    installing: Cell<bool>,
    banner: gtk::Box,
    commands: Commands,
    overlay: gtk::Overlay,
    quick: RefCell<Option<Rc<quick_open::Session>>>,
    #[cfg(feature = "fixture")]
    example: Option<model::fixtures::QuickOpen>,
    #[cfg(feature = "fixture")]
    fixture: bool,
    state: RefCell<State>,
    shown: RefCell<Vec<Tab>>,
    header: chrome::Tabs,
    side: gtk::Box,
    focus: Rc<Focus>,
    find: Rc<Find>,
    outline: Rc<OutlinePane>,
    #[cfg(feature = "fixture")]
    project: Option<(gtk::Box, model::fixtures::Project)>,
    strip: gtk::Box,
    position: gtk::Label,
    paned: gtk::Paned,
    left_pane: gtk::Box,
    right_pane: gtk::Box,
    left_header: chrome::PaneHeader,
    right_header: chrome::PaneHeader,
    left_overlay: gtk::Overlay,
    right_overlay: gtk::Overlay,
    left_stack: gtk::Stack,
    right_stack: gtk::Stack,
    split_toggle: gtk::ToggleButton,
    syncing_split: Cell<bool>,
    split_positioned: Cell<bool>,
    last_focused: Cell<Option<(Pane, DocumentId, bool)>>,
    empty: gtk::Widget,
    toasts: gtk::Box,
    buffers: RefCell<BTreeMap<DocumentId, Buffer>>,
    left_pages: RefCell<BTreeMap<DocumentId, gtk::ScrolledWindow>>,
    right_pages: RefCell<BTreeMap<DocumentId, gtk::ScrolledWindow>>,
    tokens: Tokens,
}

pub fn present(app: &adw::Application, options: &super::Options) -> Result<Rc<Window>, String> {
    let (window, driver) = build(app, options)?;
    window.present();
    Ok(driver)
}

fn build(
    app: &adw::Application,
    options: &super::Options,
) -> Result<(adw::ApplicationWindow, Rc<Window>), String> {
    let commands = Commands::new().map_err(|e| e.to_string())?;
    let tokens = Tokens::load()?;
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Editor")
        .build();
    chrome::install_style(&WidgetExt::display(&window), &tokens)?;
    register_schemes();
    let outline = OutlinePane::new(&tokens)?;
    let folder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    folder.append(&chrome::no_project().map_err(|e| e.to_string())?);
    let (side, show) = chrome::sidebar(&outline.root, &folder);
    let find = Find::new(&tokens);
    let split_toggle = chrome::split_button();
    let header = chrome::Tabs::new(
        &window,
        &show,
        &outline.preview.toggle,
        &split_toggle,
        &find.toggle,
    )
    .map_err(|e| e.to_string())?;
    let strip = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    strip.add_css_class("editor-strip");
    let position = gtk::Label::new(None);
    position.add_css_class("position");
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let left_stack = gtk::Stack::builder().vexpand(true).build();
    let right_stack = gtk::Stack::builder().vexpand(true).build();
    let WindowView::Empty(mut empty) = model::view(&State::default()).map_err(|e| e.to_string())?
    else {
        return Err("expected empty window".into());
    };
    empty.body = Some(Text::new(
        "Use + or Ctrl+N to start a document, or Ctrl+O to open a file.",
    ));
    let empty = widgets::empty_state(&empty, |_| {});
    empty.set_vexpand(true);
    left_stack.add_child(&empty);
    let focus = Focus::new(&window, &content, &outline.words)?;
    content.append(&focus.top);
    let banner = gtk::Box::new(gtk::Orientation::Vertical, 0);
    banner.set_visible(false);
    // The banner's icon asks to expand vertically and the request climbs to this box; without
    // this the banner takes a share of the free height and leaves a gap above the text.
    banner.set_vexpand(false);
    content.append(&banner);
    content.append(&strip);
    let split = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    split.set_homogeneous(true);
    let left_overlay = gtk::Overlay::new();
    left_overlay.set_vexpand(true);
    left_overlay.set_child(Some(&left_stack));
    left_overlay.add_overlay(&outline.guides);
    left_overlay.add_overlay(&find.outline);
    left_overlay.add_overlay(&focus.veil);
    let right_overlay = gtk::Overlay::new();
    right_overlay.set_vexpand(true);
    right_overlay.set_child(Some(&right_stack));
    let left_header = chrome::PaneHeader::new();
    let right_header = chrome::PaneHeader::new();
    let left_pane = gtk::Box::new(gtk::Orientation::Vertical, 0);
    left_pane.add_css_class("editor-pane");
    left_pane.add_css_class("on");
    left_pane.append(&left_header.root);
    left_pane.append(&left_overlay);
    let right_pane = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .visible(false)
        .build();
    right_pane.add_css_class("editor-pane");
    right_pane.append(&right_header.root);
    right_pane.append(&right_overlay);
    let paned = gtk::Paned::builder()
        .orientation(gtk::Orientation::Horizontal)
        .hexpand(true)
        .vexpand(true)
        .resize_start_child(true)
        .resize_end_child(true)
        .shrink_start_child(false)
        .shrink_end_child(false)
        .start_child(&left_pane)
        .end_child(&right_pane)
        .build();
    paned.add_css_class("editor-paned");
    focus.column.set_child(Some(&paned));
    split.append(&focus.column);
    split.append(&outline.preview.root);
    let editing = gtk::Overlay::new();
    editing.set_child(Some(&split));
    editing.add_overlay(&find.panel);
    content.append(&editing);
    content.append(&focus.pill);
    let toasts = gtk::Box::new(
        gtk::Orientation::Vertical,
        tokens.space("2").unwrap_or(8.0).round() as i32,
    );
    toasts.set_halign(gtk::Align::Center);
    toasts.set_valign(gtk::Align::End);
    toasts.set_margin_bottom(tokens.space("4").unwrap_or(16.0).round() as i32);
    toasts.set_visible(false);
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&widgets::app_window(
        Some(side.upcast_ref()),
        header.handle.upcast_ref(),
        content.upcast_ref(),
    )));
    overlay.add_overlay(&toasts);
    window.set_content(Some(&overlay));
    // Start with room for a page of text. GTK and the compositor can still shrink it.
    let page = tokens.app("pal-width").ok_or("missing palette width")?;
    window.set_default_size(
        (page + tokens.app("sidebar-width").ok_or("missing sidebar width")?) as i32,
        page as i32,
    );
    #[cfg(feature = "fixture")]
    let is_fixture = options.fixture_text.is_some();
    #[cfg(not(feature = "fixture"))]
    let is_fixture = false;
    let mut fs = GioFs::new();
    let mut notices = Vec::new();
    // A fixture shows a named state: it neither reads nor writes the person's drafts.
    let mut persist = if is_fixture {
        Persist::still()
    } else {
        Persist::new(None)
    };
    let mut state = options.state.clone();
    let mut seeds = BTreeMap::new();
    let mut newer = 0;
    if !is_fixture {
        match persist::state_root(&glib_state_home()) {
            Ok(root) => persist = Persist::new(Some(Store::new(root))),
            Err(error) => {
                tracing::error!(%error, "no state folder");
                notices.push("Editor cannot keep drafts. Save your work to files.".to_owned());
            }
        }
        let restored = persist.restore(&mut fs, read_settings(), clock());
        state = restored.state;
        seeds = restored.texts;
        notices.extend(restored.messages);
        newer = restored.newer;
    }
    #[cfg(feature = "fixture")]
    {
        seeds.extend(
            state
                .current()
                .into_iter()
                .zip(options.fixture_text.map(str::to_owned)),
        );
        for (&id, &text) in &options.extra_texts {
            seeds.insert(id, text.to_owned());
        }
    }
    #[cfg(feature = "fixture")]
    if let (Some((why, unsaved)), Some(id), Some(text)) =
        (&options.failed, state.current(), options.fixture_text)
    {
        let kept = text.lines().count().saturating_sub(*unsaved);
        let saved: Vec<_> = text.lines().take(kept).collect();
        persist.pretend_failed(id, why.clone(), &saved.join("\n"));
    }
    let driver = Rc::new(Window {
        handoff: handoff(options),
        fs: RefCell::new(fs),
        watches: RefCell::default(),
        persist: RefCell::new(persist),
        newer,
        seeds: RefCell::new(seeds),
        installing: Cell::new(false),
        banner,
        commands,
        overlay,
        quick: RefCell::default(),
        #[cfg(feature = "fixture")]
        example: options.quick_open.clone(),
        #[cfg(feature = "fixture")]
        fixture: options.fixture_text.is_some(),
        state: RefCell::new(state),
        shown: RefCell::default(),
        header,
        side,
        focus,
        find,
        outline,
        #[cfg(feature = "fixture")]
        project: options.project.clone().map(|project| (folder, project)),
        strip,
        position,
        paned,
        left_pane,
        right_pane,
        left_header,
        right_header,
        left_overlay,
        right_overlay,
        left_stack,
        right_stack,
        split_toggle,
        syncing_split: Cell::new(false),
        split_positioned: Cell::new(false),
        last_focused: Cell::new(None),
        empty,
        toasts,
        buffers: RefCell::default(),
        left_pages: RefCell::default(),
        right_pages: RefCell::default(),
        tokens,
    });
    let settings = driver.overlay.settings();
    let ui_scheme = Rc::downgrade(&driver);
    let scheme_changed =
        settings.connect_gtk_application_prefer_dark_theme_notify(move |settings| {
            if let Some(ui) = ui_scheme.upgrade() {
                for buffer in ui.buffers.borrow().values() {
                    style(buffer, settings);
                }
            }
        });
    driver
        .overlay
        .add_weak_ref_notify_local(move || settings.disconnect(scheme_changed));
    driver.left_header.connect(Pane::Left, driver.sender());
    driver.right_header.connect(Pane::Right, driver.sender());
    let ui_split = Rc::downgrade(&driver);
    driver.split_toggle.connect_toggled(move |_| {
        let Some(ui) = ui_split.upgrade() else {
            return;
        };
        if !ui.syncing_split.get() {
            ui.sender()(Event::SplitToggle);
        }
    });
    let weak = Rc::downgrade(&driver);
    glib::timeout_add_local(DISK_POLL, move || {
        let Some(ui) = weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        ui.poll_disk();
        ui.tick();
        glib::ControlFlow::Continue
    });
    let send = driver.sender();
    driver
        .header
        .add
        .connect_clicked(move |_| send(Event::NewUntitled));
    let toggle = adw::gio::SimpleAction::new("focus-mode", None);
    let parent = window.downgrade();
    let ui = Rc::downgrade(&driver);
    toggle.connect_activate(move |_, _| {
        if parent
            .upgrade()
            .is_some_and(|w| w.visible_dialog().is_none())
            && let Some(ui) = ui.upgrade()
        {
            ui.close_quick();
            ui.toggle_focus();
        }
    });
    window.add_action(&toggle);
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let parent = window.downgrade();
    let ui = driver.clone();
    keys.connect_key_pressed(move |_, key, _, modifiers| {
        if parent
            .upgrade()
            .is_none_or(|w| w.visible_dialog().is_some())
        {
            return glib::Propagation::Proceed;
        }
        if ui.quick.borrow().is_some() {
            return ui.quick_key(key, modifiers);
        }
        if key == gtk::gdk::Key::Escape && ui.focus.active() {
            toggle.activate(None);
            return glib::Propagation::Stop;
        }
        if key == gtk::gdk::Key::Escape && ui.find.toggle.is_active() {
            ui.find.toggle.set_active(false);
            return glib::Propagation::Stop;
        }
        let action = ui.commands.resolve(key, modifiers, &ui.shown.borrow());
        if let Some(action) = action {
            ui.run(action);
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    window.add_controller(keys);
    driver.watch_restored();
    driver.render(true);
    for notice in notices {
        driver.toast(&notice);
    }
    // Leaving the window is a good moment to write: nothing waits on the timer then.
    let ui = Rc::downgrade(&driver);
    window.connect_is_active_notify(move |window| {
        if !window.is_active()
            && let Some(ui) = ui.upgrade()
        {
            ui.flush();
        }
    });
    #[cfg(feature = "fixture")]
    if let Some(find) = options.find {
        driver.find.seed(find);
    }
    #[cfg(feature = "fixture")]
    if let Some(example) = &driver.example {
        driver.open_quick(example.query);
    }
    let ui = driver.clone();
    window.connect_close_request(move |window| {
        if window.visible_dialog().is_some() {
            return glib::Propagation::Stop;
        }
        ui.close_quick();
        if ui.quit() {
            return glib::Propagation::Proceed;
        }
        confirm_discard(window);
        glib::Propagation::Stop
    });
    Ok((window, driver))
}

fn clock() -> Clock {
    let wall = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    Clock {
        now: u64::try_from(glib::monotonic_time() / 1000).unwrap_or(0),
        wall: u64::try_from(wall).unwrap_or(0),
    }
}

/// `$XDG_STATE_HOME`, or `~/.local/state`.
fn glib_state_home() -> std::path::PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| glib::home_dir().join(".local/state"))
}

fn read_settings() -> settings::Settings {
    let (config, _) = alder_config_gio::Store::open().get(&settings::SCHEMA);
    settings::Settings {
        save_as_you_type: config.bool(&settings::SAVE_AS_YOU_TYPE),
        keep_untitled: config.bool(&settings::KEEP_UNTITLED),
    }
}

fn confirm_discard(window: &adw::ApplicationWindow) {
    let Ok(confirm_action) = ActionId::new("discard").and_then(|id| {
        Ok(ViewAction::new(
            id,
            Text::new("Discard All"),
            Label::new("Discard All")?,
        ))
    }) else {
        return;
    };
    let Ok(cancel_action) = ActionId::new("cancel").and_then(|id| {
        Ok(ViewAction::new(
            id,
            Text::new("Cancel"),
            Label::new("Cancel")?,
        ))
    }) else {
        return;
    };
    let Ok(view) = Confirm::new(
        Text::new("Discard unsaved changes?"),
        Text::new(
            "Editor could not save or keep some of your changes. Closing now loses them. Cancel, then save them to a file.",
        ),
        confirm_action.with_emphasis(Emphasis::Danger),
        cancel_action,
    ) else {
        return;
    };
    let weak = window.downgrade();
    alder_ui::dialogs::present_confirm(window, &view, move |id| {
        if id.as_str() == "discard"
            && let Some(window) = weak.upgrade()
        {
            window.destroy();
        }
    });
}

impl Window {
    pub(super) fn toast(&self, message: &str) {
        let slot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let weak_slot = slot.downgrade();
        let weak_box = self.toasts.downgrade();
        let view = Toast {
            text: Text::new(message),
            tone: Tone::Neutral,
            undo: None,
        };
        slot.append(&widgets::toast(
            &view,
            |_| {},
            move || {
                if let (Some(container), Some(slot)) = (weak_box.upgrade(), weak_slot.upgrade()) {
                    container.remove(&slot);
                    if container.first_child().is_none() {
                        container.set_visible(false);
                    }
                }
            },
        ));
        self.toasts.append(&slot);
        self.toasts.set_visible(true);
    }

    fn classify_file(&self, path: Path) -> model::File {
        let location = self.handoff.roots.as_ref().and_then(|roots| {
            let folder = model::GroveFolder::locate(&path, roots)?;
            let list = self.handoff.groves.list().ok()?;
            folder.chip(&list)
        });
        model::File { path, location }
    }
    fn run(self: &Rc<Self>, action: Action) {
        match action {
            Action::Focus => self.toggle_focus(),
            Action::Document(event) => self.sender()(event),
            Action::QuickOpen => self.open_quick(""),
            Action::Open => self.choose_files(),
            Action::Find | Action::Replace => {
                if self.focus.active() {
                    self.toggle_focus();
                }
                self.find.open(action == Action::Replace);
            }
        }
    }

    /// Runs one event and everything it makes the driver do, in one turn. Writes, drafts,
    /// reloads and their acknowledgements happen here, so a late callback never meets a changed
    /// document.
    fn apply(self: &Rc<Self>, state: State, event: Event) -> (State, Vec<String>) {
        let (state, out) = self.persist.borrow_mut().perform(
            &mut *self.fs.borrow_mut(),
            state,
            event,
            &|id| self.text_of(id),
            clock(),
        );
        self.finish(state, out)
    }

    /// What is left of an outcome needs the window.
    fn finish(self: &Rc<Self>, mut state: State, out: Outcome) -> (State, Vec<String>) {
        let mut messages = out.messages;
        // A watch does not outlive its place: the next save that lands watches again.
        self.watches
            .borrow_mut()
            .retain(|id| !out.lost.contains(&id));
        for (id, path) in out.saved {
            self.watch(id, &path);
        }
        for command in out.rest {
            match command {
                Command::ChooseDestination(id) => self.choose_destination(id),
                Command::Reload(id, request) => {
                    let event = match self.read_again(&state, id, request) {
                        Ok(stamp) => Event::Reloaded(id, request, stamp),
                        Err(message) => {
                            messages.extend(message);
                            Event::ReloadFailed(id, request)
                        }
                    };
                    let (next, more) = self.apply(state, event);
                    state = next;
                    messages.extend(more);
                }
                Command::None
                | Command::Write { .. }
                | Command::Keep(..)
                | Command::DropDraft(_)
                | Command::IdExhausted => (),
            }
        }
        (state, messages)
    }

    /// The autosave timer: saves or drafts what is due, and remembers the tabs.
    fn tick(self: &Rc<Self>) {
        let (state, out) = self.persist.borrow_mut().tick(
            &mut *self.fs.borrow_mut(),
            self.state.take(),
            &|id| self.text_of(id),
            clock(),
        );
        let changed = !out.saved.is_empty()
            || !out.lost.is_empty()
            || !out.messages.is_empty()
            || !out.rest.is_empty();
        let (state, messages) = self.finish(state, out);
        self.persist
            .borrow_mut()
            .save_session(&mut *self.fs.borrow_mut(), &state);
        let shown = state_tabs(&state) != *self.shown.borrow();
        self.state.replace(state);
        for message in messages {
            self.toast(&message);
        }
        if changed || shown {
            self.render(false);
        }
    }

    /// Writes everything now. `true` when every change is in a file or a draft.
    fn flush(self: &Rc<Self>) -> bool {
        let (state, safe) = self.persist.borrow_mut().flush(
            &mut *self.fs.borrow_mut(),
            self.state.take(),
            &|id| self.text_of(id),
            clock(),
        );
        self.state.replace(state);
        self.render(false);
        safe
    }

    /// Closing the window keeps everything; `false` when something could not be kept.
    fn quit(self: &Rc<Self>) -> bool {
        #[cfg(feature = "fixture")]
        if self.fixture {
            return true;
        }
        if !self.flush() {
            return false;
        }
        let state = self
            .persist
            .borrow_mut()
            .quit(&mut *self.fs.borrow_mut(), self.state.take());
        self.state.replace(state);
        true
    }

    /// Closing an untitled tab throws its text away, so it is asked about; anything else is
    /// saved or kept by the model.
    fn confirm_close(self: &Rc<Self>, id: DocumentId) -> Option<Event> {
        let untitled = self.state.borrow().untitled_number(id);
        let Some(number) = untitled else {
            return Some(Event::Close(id));
        };
        if self.text_of(id).is_none_or(|t| t.is_empty()) {
            return Some(Event::Discard(id));
        }
        let Ok(confirm_action) = ActionId::new("discard").and_then(|id| {
            Ok(ViewAction::new(
                id,
                Text::new("Discard"),
                Label::new("Discard")?,
            ))
        }) else {
            return Some(Event::Close(id));
        };
        let Ok(cancel_action) = ActionId::new("cancel").and_then(|id| {
            Ok(ViewAction::new(
                id,
                Text::new("Cancel"),
                Label::new("Cancel")?,
            ))
        }) else {
            return Some(Event::Close(id));
        };
        let Ok(view) = Confirm::new(
            Text::new(format!("Discard Untitled {number}?")),
            Text::new("It has no file. Cancel, then press Ctrl+S to save it."),
            confirm_action.with_emphasis(Emphasis::Danger),
            cancel_action,
        ) else {
            return Some(Event::Close(id));
        };
        let send = self.sender();
        alder_ui::dialogs::present_confirm(&self.overlay, &view, move |action| {
            if action.as_str() == "discard" {
                send(Event::Discard(id));
            }
        });
        None
    }

    /// The document's file is now `path`: watch it.
    fn watch(&self, id: DocumentId, path: &Path) {
        let watched = self
            .watches
            .borrow_mut()
            .set(&mut *self.fs.borrow_mut(), id, path);
        if let Err(error) = watched {
            tracing::warn!(%error, "cannot watch the file; changes on disk will not be noticed");
        }
    }

    fn watch_restored(&self) {
        let paths: Vec<_> = self
            .persist
            .borrow()
            .docs
            .iter()
            .filter_map(|(&id, m)| Some((id, m.path.clone()?)))
            .collect();
        for (id, path) in paths {
            self.watch(id, &path);
        }
    }

    fn text_of(&self, id: DocumentId) -> Option<String> {
        let buffer = self.buffers.borrow().get(&id)?.clone();
        Some(
            buffer
                .text(&buffer.start_iter(), &buffer.end_iter(), true)
                .into(),
        )
    }

    /// Reads the file again off the buffer, and installs it only if the model still wants it.
    fn read_again(
        &self,
        state: &State,
        id: DocumentId,
        request: model::RequestId,
    ) -> Result<alder_fileops::Stamp, Option<String>> {
        let path = self
            .persist
            .borrow()
            .docs
            .get(&id)
            .and_then(|m| m.path.clone());
        let Some(path) = path else { return Err(None) };
        let opened = alder_fileops::save::load(&*self.fs.borrow(), &path).map_err(|error| {
            Some(match error {
                alder_fileops::FsError::NotFound(_) => {
                    "The file is no longer there. Edit the text to be offered to save it again."
                        .to_owned()
                }
                _ => "Could not read the file again.".to_owned(),
            })
        })?;
        let Decoded::Text { text, eol } = files::decode(&opened.bytes) else {
            return Err(Some(
                "The file is no longer valid UTF-8, so it was not reloaded.".to_owned(),
            ));
        };
        let buffer = self.buffers.borrow().get(&id).cloned();
        let (Some(buffer), true) = (buffer, state.is_reloading(id, request)) else {
            return Err(None);
        };
        let at = buffer.cursor_position();
        self.installing.set(true);
        buffer.begin_irreversible_action();
        buffer.set_text(&text);
        buffer.end_irreversible_action();
        buffer.place_cursor(&buffer.iter_at_offset(at.min(buffer.char_count())));
        self.installing.set(false);
        self.persist
            .borrow_mut()
            .reloaded(id, opened.bytes, &opened.stamp, eol);
        self.outline.changed(id);
        Ok(opened.stamp)
    }

    /// Looks at every watched file that something happened to.
    fn poll_disk(self: &Rc<Self>) {
        let seen = self.watches.borrow().poll();
        for seen in seen {
            // A callback of a watch that was replaced (Save As, close) is not news.
            if !self.watches.borrow().is_current(&seen) {
                continue;
            }
            let Some(disk) = files::observe(&*self.fs.borrow(), &seen.path) else {
                continue;
            };
            self.sender()(Event::ChangedOnDisk(seen.id, disk));
        }
    }

    /// Opens one file in the focused pane.
    pub(crate) fn open_file(self: &Rc<Self>, file: model::File) -> Result<(), String> {
        self.open_file_in(file, false)
    }

    /// Opens one file in the focused pane (`beside = false`) or the opposite split pane
    /// (`beside = true`), routing through the single document identity and persistence path.
    pub(super) fn open_file_in(
        self: &Rc<Self>,
        file: model::File,
        beside: bool,
    ) -> Result<(), String> {
        let name = file
            .path
            .name()
            .map_or("the file", |n| n.as_str())
            .to_owned();
        // Taken out first: in an `if let` the borrow would last through the body, and
        // selecting takes the state (#1480).
        let open = self.state.borrow().id_of(&file.path);
        if let Some(id) = open {
            self.sender()(if beside {
                Event::SelectBeside(id)
            } else {
                Event::Select(id)
            });
            return Ok(());
        }
        let (state, opened) = self.persist.borrow_mut().open_in(
            &mut *self.fs.borrow_mut(),
            self.state.take(),
            file.clone(),
            beside,
        );
        self.state.replace(state);
        let (id, text) = opened.map_err(|error| match error {
            alder_fileops::FsError::NotFound(_) => format!("{name} does not exist."),
            alder_fileops::FsError::PermissionDenied(_) => {
                format!("{name} cannot be read: permission denied.")
            }
            alder_fileops::FsError::NotAFile(_) => format!("{name} is not a file."),
            _ => format!("{name} could not be read."),
        })?;
        self.seeds.borrow_mut().insert(id, text);
        self.watch(id, &file.path);
        self.close_quick();
        if self.focus.active() {
            self.toggle_focus();
        }
        self.render(true);
        Ok(())
    }

    /// Opens what the command line, the desktop or a chooser handed over.
    pub(crate) fn open_paths(self: &Rc<Self>, paths: &[std::path::PathBuf]) {
        for path in paths {
            let result =
                files::real_path(path).and_then(|real| self.open_file(self.classify_file(real)));
            if let Err(message) = result {
                let name = path
                    .file_name()
                    .map_or_else(|| "file".into(), |n| n.to_string_lossy());
                let message = if message.contains(&*name) {
                    message
                } else {
                    format!("{name}: {message}")
                };
                self.toast(&message);
            }
        }
    }

    fn parent(&self) -> Option<gtk::Window> {
        self.overlay.root().and_downcast::<gtk::Window>()
    }

    /// Ctrl+O: the file chooser (the portal's, when the session has one).
    fn choose_files(self: &Rc<Self>) {
        let dialog = gtk::FileDialog::new();
        dialog.set_title("Open");
        let weak = Rc::downgrade(self);
        dialog.open_multiple(
            self.parent().as_ref(),
            adw::gio::Cancellable::NONE,
            move |picked| {
                let (Some(ui), Ok(list)) = (weak.upgrade(), picked) else {
                    return;
                };
                let paths: Vec<_> = (0..list.n_items())
                    .filter_map(|i| list.item(i).and_downcast::<adw::gio::File>())
                    .filter_map(|f| f.path())
                    .collect();
                ui.open_paths(&paths);
            },
        );
    }

    /// The banner's offer: the document moves to a new file in Documents. Nothing there is
    /// replaced, and the file that could not be written is left as it is.
    fn save_copy(self: &Rc<Self>, id: DocumentId, name: &str) {
        let folder = glib::user_special_dir(glib::UserDirectory::Documents)
            .unwrap_or_else(|| glib::home_dir().join("Documents"));
        let file = std::fs::create_dir_all(&folder)
            .map_err(|e| e.to_string())
            .and_then(|()| files::real_path(&folder))
            .and_then(|folder| files::free_name(&*self.fs.borrow(), &folder, name));
        match file {
            Ok(path) => self.sender()(Event::SaveAs(id, self.classify_file(path))),
            Err(error) => self.toast(&format!("Could not use Documents: {error}.")),
        }
    }

    /// Save as: for a document with no file yet, or one whose file cannot be written.
    fn choose_destination(self: &Rc<Self>, id: DocumentId) {
        let dialog = gtk::FileDialog::new();
        dialog.set_title("Save as");
        let name = self
            .persist
            .borrow()
            .docs
            .get(&id)
            .and_then(|m| m.path.as_ref()?.name().map(|n| n.as_str().to_owned()));
        dialog.set_initial_name(Some(name.as_deref().unwrap_or("Untitled.txt")));
        let weak = Rc::downgrade(self);
        dialog.save(
            self.parent().as_ref(),
            adw::gio::Cancellable::NONE,
            move |picked| {
                let (Some(ui), Ok(file)) = (weak.upgrade(), picked) else {
                    return;
                };
                // The folder's links are resolved, as an opened file's are.
                let Some(path) = file.path().as_deref().and_then(files::destination) else {
                    ui.toast("Editor can only save to a local file.");
                    return;
                };
                ui.sender()(Event::SaveAs(id, ui.classify_file(path)));
            },
        );
    }

    /// The banner under the tabs: a file that changed under unsaved edits, or one that is
    /// read-only. It never replaces or reloads anything by itself.
    fn show_banner(self: &Rc<Self>, current: Option<(DocumentId, &model::Strip)>) {
        while let Some(child) = self.banner.first_child() {
            self.banner.remove(&child);
        }
        let Some(view) = current.and_then(|(id, strip)| {
            let read_only = self.read_only(id);
            banner_for(strip, read_only).map(|b| (id, b))
        }) else {
            let failed = current.and_then(|(id, strip)| {
                // Before the page is built, its text is the one it will be seeded with.
                let text = self
                    .text_of(id)
                    .or_else(|| self.seeds.borrow().get(&id).cloned())
                    .unwrap_or_default();
                let banner = self.persist.borrow().failed_banner(
                    &self.state.borrow(),
                    id,
                    strip.name.as_str(),
                    &text,
                )?;
                Some((id, strip.name.as_str(), banner))
            });
            if let Some((id, name, banner)) = failed {
                self.show_failed(id, name, &banner);
                return;
            }
            if let Some(banner) = newer_banner(self.newer) {
                self.banner.append(&widgets::banner(&banner, |_| ()));
                self.banner.set_visible(!self.focus.active());
                return;
            }
            self.banner.set_visible(false);
            return;
        };
        let (id, view) = view;
        let send = self.sender();
        self.banner.append(&widgets::banner(&view, move |action| {
            if action.as_str() == "overwrite" {
                send(Event::Overwrite(id));
            }
        }));
        self.banner.set_visible(!self.focus.active());
    }

    fn show_failed(self: &Rc<Self>, id: DocumentId, name: &str, banner: &Banner) {
        let weak = Rc::downgrade(self);
        let name = name.to_owned();
        self.banner.append(&widgets::banner(banner, move |action| {
            let Some(ui) = weak.upgrade() else { return };
            match action.as_str() {
                model::failed::SAVE_AS => ui.choose_destination(id),
                model::failed::SAVE_COPY => ui.save_copy(id, &name),
                _ => (),
            }
        }));
        self.banner.set_visible(!self.focus.active());
    }

    fn read_only(&self, id: DocumentId) -> bool {
        self.persist
            .borrow()
            .docs
            .get(&id)
            .is_some_and(|m| m.read_only)
    }

    fn front(&self) -> Option<View> {
        let pane = {
            let state = self.state.borrow();
            if state.is_split() {
                state.focused_pane()
            } else {
                Pane::Left
            }
        };
        self.pane_view(pane)
    }

    fn pane_view(&self, pane: Pane) -> Option<View> {
        let stack = match pane {
            Pane::Left => &self.left_stack,
            Pane::Right => &self.right_stack,
        };
        stack
            .visible_child()
            .and_downcast::<gtk::ScrolledWindow>()?
            .child()
            .and_downcast::<View>()
    }

    fn toggle_focus(&self) {
        let Some(view) = self.front() else { return };
        let active = !self.focus.active();
        let (is_split, focused_pane) = {
            let state = self.state.borrow();
            (state.is_split(), state.focused_pane())
        };
        // Remember keyboard focus before hiding any children; restore it only
        // once all previously visible children (including Find) are back.
        if active {
            self.focus.remember(&view, &self.side);
        }
        self.header.handle.set_visible(!active);
        self.strip.set_visible(!active);
        if is_split {
            self.left_header.root.set_visible(!active);
            self.right_header.root.set_visible(!active);
            self.left_pane
                .set_visible(!active || focused_pane == Pane::Left);
            self.right_pane
                .set_visible(!active || focused_pane == Pane::Right);
        }
        self.outline.preview.suspend(active || is_split);
        self.outline.guides.set_visible(!active);
        self.find.suspend(active);
        self.focus.toggle(&view, &self.side, &self.tokens);
    }

    fn sender(self: &Rc<Self>) -> SendEvent {
        let target = Rc::downgrade(self);
        Rc::new(move |event| {
            let Some(ui) = target.upgrade() else { return };
            if ui.installing.get() {
                return;
            }
            let event = match event {
                Event::Close(id) => match ui.confirm_close(id) {
                    Some(event) => event,
                    None => return,
                },
                other => other,
            };
            let focus = matches!(
                event,
                Event::Select(_)
                    | Event::SelectBeside(_)
                    | Event::OpenBeside(..)
                    | Event::SplitToggle
                    | Event::FocusPane(_)
                    | Event::ClosePane(_)
                    | Event::Close(_)
                    | Event::Discard(_)
                    | Event::NewUntitled
            );
            // A position selected from an old outline must not jump into another revision.
            if focus || matches!(event, Event::TextChanged(_)) {
                ui.close_quick();
            }
            // Never leave a hidden tab switch or close in focus mode. Saving
            // still goes through the ordinary unavailable-backend guard.
            if focus && ui.focus.active() {
                ui.toggle_focus();
            }
            if let Event::TextChanged(id) = &event {
                ui.outline.changed(*id);
                if ui.focus.active() && ui.state.borrow().current() == Some(*id) {
                    ui.focus.edited();
                }
            }
            let (state, messages) = ui.apply(ui.state.take(), event);
            ui.state.replace(state);
            for message in messages {
                ui.toast(&message);
            }
            ui.render(focus);
        })
    }

    fn ensure_buffer(self: &Rc<Self>, id: DocumentId, strip: &model::Strip) -> Buffer {
        if let Some(buffer) = self.buffers.borrow().get(&id).cloned() {
            return buffer;
        }
        let text = self.seeds.borrow_mut().remove(&id).unwrap_or_default();
        let buffer = create_buffer(id, &text, strip, self.sender());
        style(&buffer, &self.overlay.settings());
        self.buffers.borrow_mut().insert(id, buffer.clone());
        buffer
    }

    fn ensure_page(
        self: &Rc<Self>,
        pane: Pane,
        id: DocumentId,
        strip: &model::Strip,
    ) -> gtk::ScrolledWindow {
        let existing = match pane {
            Pane::Left => self.left_pages.borrow().get(&id).cloned(),
            Pane::Right => self.right_pages.borrow().get(&id).cloned(),
        };
        if let Some(page) = existing {
            return page;
        }
        let buffer = self.ensure_buffer(id, strip);
        let view = view_for_buffer(&self.tokens, &buffer, strip, self.read_only(id));
        let focus_ctrl = gtk::EventControllerFocus::new();
        let weak = Rc::downgrade(self);
        focus_ctrl.connect_enter(move |_| {
            let Some(ui) = weak.upgrade() else { return };
            let needs_focus = {
                let state = ui.state.borrow();
                state.is_split() && state.focused_pane() != pane
            };
            if needs_focus {
                ui.sender()(Event::FocusPane(pane));
            }
        });
        view.add_controller(focus_ctrl);
        let page = gtk::ScrolledWindow::builder().child(&view).build();
        guides::watch_scroll(&page, &self.outline.guides);
        guides::watch_scroll(&page, &self.focus.veil);
        self.find.watch(&view, &page);
        match pane {
            Pane::Left => {
                self.left_stack.add_child(&page);
                self.left_pages.borrow_mut().insert(id, page.clone());
            }
            Pane::Right => {
                self.right_stack.add_child(&page);
                self.right_pages.borrow_mut().insert(id, page.clone());
            }
        }
        page
    }

    fn attach_overlays(&self, focused: Pane) {
        let (target, other) = match focused {
            Pane::Left => (&self.left_overlay, &self.right_overlay),
            Pane::Right => (&self.right_overlay, &self.left_overlay),
        };
        attach_overlay(&self.outline.guides, target, other);
        attach_overlay(&self.find.outline, target, other);
        attach_overlay(&self.focus.veil, target, other);
    }

    fn render(self: &Rc<Self>, focus: bool) {
        let (tabs, strip, split) = match model::view(&self.state.borrow()) {
            Ok(WindowView::Documents { tabs, strip, split }) => (tabs, Some(strip), split),
            Ok(WindowView::Empty(_)) => (Vec::new(), None, None),
            Err(error) => {
                tracing::error!(%error, "cannot display Editor");
                return;
            }
        };
        if let Some(strip) = &strip {
            self.focus.status.set_label(chrome::save_status(strip));
            if self.focus.active() {
                self.focus.veil.queue_draw();
            }
            self.position.set_label(&format!(
                "Ln {}, Col {}",
                strip.caret.line, strip.caret.column
            ));
        }
        let is_split = split.is_some();
        self.split_toggle.set_sensitive(strip.is_some());
        self.syncing_split.set(true);
        self.split_toggle.set_active(is_split);
        if is_split {
            self.split_toggle.add_css_class("on");
        } else {
            self.split_toggle.remove_css_class("on");
        }
        self.syncing_split.set(false);

        let changed = *self.shown.borrow() != tabs;
        if changed {
            self.header.show(&tabs, &self.sender());
            #[cfg(feature = "fixture")]
            if let Some((folder, project)) = &self.project
                && let Err(error) = chrome::folder(folder, project, &tabs, self.sender())
            {
                tracing::error!(%error, "cannot display example project");
            }
            let open = |id: DocumentId| tabs.iter().any(|t| t.id == id);
            self.left_pages.borrow_mut().retain(|id, page| {
                if open(*id) {
                    return true;
                }
                self.left_stack.remove(page);
                false
            });
            self.right_pages.borrow_mut().retain(|id, page| {
                if open(*id) {
                    return true;
                }
                self.right_stack.remove(page);
                false
            });
            self.buffers.borrow_mut().retain(|id, _| open(*id));
            self.persist.borrow_mut().retain(open);
            self.watches.borrow_mut().retain(open);
            self.seeds.borrow_mut().retain(|id, _| open(*id));
            self.shown.replace(tabs);
        }
        self.strip
            .set_visible(strip.is_some() && !self.focus.active());
        let current = self.state.borrow().current();
        let Some((id, strip)) = current.zip(strip) else {
            self.last_focused.set(None);
            self.split_positioned.set(false);
            self.left_header.root.set_visible(false);
            self.right_header.root.set_visible(false);
            self.left_pane.set_visible(true);
            self.left_pane.add_css_class("on");
            self.right_pane.set_visible(false);
            self.right_pane.remove_css_class("on");
            self.outline.preview.suspend(self.focus.active());
            self.find.front(None);
            self.outline.clear();
            self.show_banner(None);
            self.left_stack.set_visible_child(&self.empty);
            return;
        };
        let focused_pane = split.as_ref().map_or(Pane::Left, |s| s.focused().pane);
        let target_key = Some((focused_pane, id, is_split));
        let target_changed = self.last_focused.replace(target_key) != target_key;

        self.show_banner(Some((id, &strip)));
        if changed || target_changed {
            let folder = self.handoff.roots.as_ref().and_then(|roots| {
                let list = self.handoff.groves.list().ok()?;
                self.state.borrow().current_folder(roots, &list)
            });
            let detected = (strip.language == model::Language::Plain)
                .then(|| definition_for(&strip))
                .flatten()
                .map(|lang| lang.name());
            chrome::strip(
                &self.strip,
                &strip,
                &self.position,
                folder.as_ref(),
                detected.as_deref(),
                is_split,
            );
            if let Some(folder) = folder {
                let button = chrome::code_button();
                let weak = Rc::downgrade(self);
                button.connect_clicked(move |_| {
                    let Some(ui) = weak.upgrade() else { return };
                    if ui.state.borrow().current() != Some(id) {
                        return;
                    }
                    let ports = &ui.handoff;
                    let result = if ports.fixture {
                        folder.open_in_code(
                            ports.groves.as_ref(),
                            ports.apps.as_ref(),
                            ports.launcher.as_ref(),
                        )
                    } else {
                        let token = alder_ui::activation_token();
                        let launcher = GioLauncher::new(move || token.clone());
                        folder.open_in_code(ports.groves.as_ref(), ports.apps.as_ref(), &launcher)
                    };
                    match result {
                        Ok(()) if ports.fixture => {
                            ui.toast("Example request recorded. VS Code was not opened.");
                        }
                        Ok(()) => (),
                        Err(error) => ui.toast(error.message()),
                    }
                });
                self.strip.append(&button);
            }
        }

        let focus_active = self.focus.active();
        self.outline.preview.suspend(focus_active || is_split);
        if let Some(split_view) = &split {
            self.left_header.update(&split_view.left);
            self.right_header.update(&split_view.right);
            self.left_header.root.set_visible(!focus_active);
            self.right_header.root.set_visible(!focus_active);
            let left_on = split_view.left.focused;
            self.left_pane.set_visible(!focus_active || left_on);
            self.right_pane.set_visible(!focus_active || !left_on);
            if left_on || focus_active {
                self.left_pane.add_css_class("on");
            } else {
                self.left_pane.remove_css_class("on");
            }
            if !left_on || focus_active {
                self.right_pane.add_css_class("on");
            } else {
                self.right_pane.remove_css_class("on");
            }
            let left_strip = self.state.borrow().strip_of(split_view.left.id);
            if let Some(left_strip) = left_strip {
                let page = self.ensure_page(Pane::Left, split_view.left.id, &left_strip);
                self.left_stack.set_visible_child(&page);
            }
            let right_strip = self.state.borrow().strip_of(split_view.right.id);
            if let Some(right_strip) = right_strip {
                let page = self.ensure_page(Pane::Right, split_view.right.id, &right_strip);
                self.right_stack.set_visible_child(&page);
            }
            if !self.split_positioned.get() && !focus_active {
                self.split_positioned.set(true);
                let paned = self.paned.downgrade();
                self.paned.add_tick_callback(move |_, _| {
                    let Some(paned) = paned.upgrade() else {
                        return glib::ControlFlow::Break;
                    };
                    let width = paned.width();
                    if width <= 0 {
                        return glib::ControlFlow::Continue;
                    }
                    paned.set_position(width / 2);
                    glib::ControlFlow::Break
                });
            }
        } else {
            self.split_positioned.set(false);
            self.left_header.root.set_visible(false);
            self.right_header.root.set_visible(false);
            self.left_pane.set_visible(true);
            self.left_pane.add_css_class("on");
            self.right_pane.set_visible(false);
            self.right_pane.remove_css_class("on");
            if focus || target_changed {
                let page = self.ensure_page(Pane::Left, id, &strip);
                self.left_stack.set_visible_child(&page);
            }
        }

        // A Save As can change the extension: the language follows the confirmed name.
        if let Some(buffer) = self.buffers.borrow().get(&id).cloned() {
            let wanted = definition_for(&strip);
            if buffer.language().map(|l| l.id()) != wanted.as_ref().map(|l| l.id()) {
                buffer.set_language(wanted.as_ref());
                buffer.set_highlight_syntax(wanted.is_some());
                buffer.set_highlight_matching_brackets(
                    wanted.is_some() && strip.language != model::Language::Markdown,
                );
            }
        }

        if !focus && !target_changed {
            self.outline.follow(strip.caret);
            return;
        }
        self.attach_overlays(focused_pane);
        let Some(view) = self.front() else {
            return;
        };
        self.find.front(Some(&view));
        if strip.language.supports_outline() {
            self.outline.show(id, &view, &strip);
        } else {
            self.outline.clear();
        }
        if focus && !view.has_focus() {
            view.grab_focus();
        }
    }
}

fn attach_overlay(widget: &impl IsA<gtk::Widget>, target: &gtk::Overlay, other: &gtk::Overlay) {
    if widget.parent().as_ref() == Some(other.upcast_ref()) {
        other.remove_overlay(widget);
    }
    if widget.parent().as_ref() != Some(target.upcast_ref()) {
        target.add_overlay(widget);
    }
}

fn state_tabs(state: &State) -> Vec<Tab> {
    match model::view(state) {
        Ok(WindowView::Documents { tabs, .. }) => tabs,
        _ => Vec::new(),
    }
}

/// The kit's banner for drafts an older Editor leaves alone (R8).
fn newer_banner(count: usize) -> Option<Banner> {
    (count > 0).then(|| Banner {
        tone: Tone::Info,
        icon: IconName::new("history").ok(),
        title: Text::new(format!(
            "{count} document{} kept for a newer Editor",
            if count == 1 { " is" } else { "s are" }
        )),
        detail: Some(Text::new(
            "Nothing was changed. They open again in the newer version.",
        )),
        actions: Vec::new(),
    })
}

fn banner_for(strip: &model::Strip, read_only: bool) -> Option<Banner> {
    let action = |id: &str, text: &str| {
        Some(ViewAction::new(
            ActionId::new(id).ok()?,
            Text::new(text),
            Label::new(text).ok()?,
        ))
    };
    if read_only {
        return Some(Banner {
            tone: Tone::Info,
            icon: IconName::new("languages").ok(),
            title: Text::new(format!("{} is not valid UTF-8", strip.name.as_str())),
            detail: Some(Text::new(
                "Opened read-only so nothing is damaged. Choosing an encoding is not available yet.",
            )),
            actions: Vec::new(),
        });
    }
    if strip.status != SaveState::Conflicted {
        return None;
    }
    Some(Banner {
        tone: Tone::Info,
        icon: IconName::new("refresh-ccw").ok(),
        title: Text::new(format!(
            "{} changed on disk while you were editing it",
            strip.name.as_str()
        )),
        detail: Some(Text::new(
            "Nothing was overwritten and nothing was reloaded. Overwrite replaces the version on disk with yours. Comparing the two versions is not available yet.",
        )),
        actions: vec![
            action("disk", "Use the disk\u{2019}s version")?.disabled(),
            action("overwrite", "Overwrite")?.with_emphasis(alder_view::Emphasis::Danger),
        ],
    })
}

pub(super) fn register_schemes() {
    let manager = StyleSchemeManager::default();
    // The installed schemes normally come through XDG_DATA_DIRS.
    let installed = format!("/usr/share/{STYLES_DIR}");
    if !manager.search_path().iter().any(|path| path == &installed) {
        manager.append_search_path(&installed);
    }
    #[cfg(any(debug_assertions, feature = "fixture", test))]
    manager.prepend_search_path(&format!(
        "{}/../../../image/rootfs/usr/share/{STYLES_DIR}",
        env!("CARGO_MANIFEST_DIR")
    ));
}

fn definition_for(strip: &model::Strip) -> Option<sourceview5::Language> {
    let manager = LanguageManager::default();
    if let Some(id) = strip.language.sourceview_id() {
        return manager.language(id);
    }
    let filename = strip.filename()?;
    let (content_type, uncertain) = adw::gio::content_type_guess(Some(filename), None);
    let mime = (!uncertain).then_some(content_type.as_str());
    manager
        .guess_language(Some(filename), mime)
        .or_else(|| model::sourceview_hint(filename).and_then(|id| manager.language(id)))
}

fn create_buffer(id: DocumentId, text: &str, strip: &model::Strip, send: SendEvent) -> Buffer {
    let buffer = Buffer::new(None);
    let language = definition_for(strip);
    buffer.set_language(language.as_ref());
    buffer.set_highlight_syntax(language.is_some());
    let caret = strip.caret;
    buffer.set_text(text);
    buffer.set_enable_undo(true);
    if let (Ok(line), Ok(column)) = (
        i32::try_from(caret.line.get() - 1),
        i32::try_from(caret.column.get() - 1),
    ) && let Some(iter) = buffer.iter_at_line_offset(line, column)
    {
        buffer.place_cursor(&iter);
    }
    if language.is_some() && strip.language != model::Language::Markdown {
        buffer.set_highlight_matching_brackets(true);
    }
    let edits = send.clone();
    buffer.connect_changed(move |_| edits(Event::TextChanged(id)));
    buffer.connect_cursor_position_notify(move |buffer| {
        let at = buffer.iter_at_mark(&buffer.get_insert());
        let one_based =
            |offset| NonZeroU32::MIN.saturating_add(u32::try_from(offset).unwrap_or_default());
        send(Event::Caret(
            id,
            Caret {
                line: one_based(at.line()),
                column: one_based(at.line_offset()),
            },
        ));
    });
    buffer
}

fn view_for_buffer(
    tokens: &Tokens,
    buffer: &Buffer,
    strip: &model::Strip,
    read_only: bool,
) -> View {
    let view = View::with_buffer(buffer);
    view.add_css_class("editor-source");
    focus::layout(&view, tokens, false);
    if matches!(
        strip.language,
        model::Language::Rust | model::Language::Toml
    ) {
        view.set_tab_width(guides::WIDTH);
        view.set_insert_spaces_instead_of_tabs(true);
    }
    if read_only {
        view.set_editable(false);
    }
    view
}

#[cfg(test)]
pub(super) fn source(
    tokens: &Tokens,
    id: DocumentId,
    text: &str,
    strip: &model::Strip,
    send: SendEvent,
) -> View {
    let buffer = create_buffer(id, text, strip, send);
    let view = view_for_buffer(tokens, &buffer, strip, false);
    let settings = view.settings();
    style(&buffer, &settings);
    let weak = buffer.downgrade();
    let changed = settings.connect_gtk_application_prefer_dark_theme_notify(move |settings| {
        if let Some(buffer) = weak.upgrade() {
            style(&buffer, settings);
        }
    });
    view.add_weak_ref_notify_local(move || settings.disconnect(changed));
    view
}

fn style(buffer: &Buffer, settings: &gtk::Settings) {
    let mode = if settings.is_gtk_application_prefer_dark_theme() {
        Mode::Dark
    } else {
        Mode::Light
    };
    let id = scheme_id(mode);
    if let Some(scheme) = StyleSchemeManager::default().scheme(id) {
        buffer.set_style_scheme(Some(&scheme));
    } else {
        tracing::warn!(id, "GtkSourceView scheme not found");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_highlight(buffer: &Buffer, mode: Mode, language: &str, first_style: &str) {
        let scheme = buffer.style_scheme().unwrap();
        assert_eq!(scheme.id().as_str(), scheme_id(mode));
        assert_eq!(buffer.language().unwrap().id().as_str(), language);
        assert!(buffer.is_highlight_syntax());
        buffer.ensure_highlight(&buffer.start_iter(), &buffer.end_iter());
        let colour = scheme.style(first_style).unwrap().foreground().unwrap();
        let expected = gtk::gdk::RGBA::parse(colour).unwrap();
        assert!(
            buffer
                .start_iter()
                .tags()
                .iter()
                .any(|tag| tag.foreground_rgba() == Some(expected)),
            "{language}: no {first_style} tag in {mode:?}"
        );
    }

    #[test]
    #[ignore = "requires a disposable GTK display"]
    fn source_seeds_before_listening_and_reports_only_its_own_edits() {
        gtk::test_synced(check_source);
    }

    fn check_source() {
        sourceview5::init();
        register_schemes();
        let (state, id) = model::fixtures::lisbon().unwrap();
        let WindowView::Documents { strip, .. } = model::view(&state).unwrap() else {
            panic!("no strip")
        };
        let events = Rc::new(RefCell::new(Vec::new()));
        let sink = events.clone();
        let view = source(
            &Tokens::load().unwrap(),
            id,
            model::fixtures::LISBON_TEXT,
            &strip,
            Rc::new(move |event| sink.borrow_mut().push(event)),
        );
        let buffer = view.buffer().downcast::<Buffer>().unwrap();
        let (rust_state, rust_id) = model::fixtures::rust_code().unwrap();
        let WindowView::Documents {
            strip: rust_strip, ..
        } = model::view(&rust_state).unwrap()
        else {
            panic!("no Rust strip")
        };
        let sink = events.clone();
        let rust = source(
            &Tokens::load().unwrap(),
            rust_id,
            model::fixtures::RUST_CODE_TEXT,
            &rust_strip,
            Rc::new(move |event| sink.borrow_mut().push(event)),
        );
        let code = rust.buffer().downcast::<Buffer>().unwrap();
        assert!(code.is_highlight_matching_brackets());
        assert_eq!(rust.tab_width(), guides::WIDTH);
        assert!(rust.is_insert_spaces_instead_of_tabs());
        let cursor = code.iter_at_mark(&code.get_insert());
        assert_eq!((cursor.line(), cursor.line_offset()), (26, 76));
        // The kit sets this property when the window scheme changes. Exercise live
        // buffers in both directions without reseeding or touching the undo stack.
        let settings = view.settings();
        let previous = settings.is_gtk_application_prefer_dark_theme();
        for mode in [Mode::Light, Mode::Dark, Mode::Light] {
            settings.set_gtk_application_prefer_dark_theme(mode == Mode::Dark);
            assert_highlight(&buffer, mode, "markdown", "markdown:header");
            assert_highlight(&code, mode, "rust", "def:keyword");
        }
        settings.set_gtk_application_prefer_dark_theme(previous);
        let named_strip = |name: &str, lang: model::Language, untitled: bool| model::Strip {
            location: None,
            name: Text::new(name),
            language: lang,
            caret: Caret::default(),
            status: SaveState::Saved,
            untitled,
            autosaved: false,
            failed: false,
        };
        assert!(definition_for(&named_strip("Untitled 1", model::Language::Plain, true)).is_none());
        assert_eq!(
            definition_for(&named_strip("Cargo.toml", model::Language::Toml, false))
                .unwrap()
                .id(),
            "toml"
        );
        assert_eq!(
            definition_for(&named_strip("setup.sh", model::Language::Shell, false))
                .unwrap()
                .id(),
            "sh"
        );
        for (file, expected) in [
            ("app.py", "python3"),
            ("index.ts", "typescript"),
            ("app.js", "js"),
            ("data.json", "json"),
            ("config.yaml", "yaml"),
            ("main.go", "go"),
            ("main.c", "c"),
            ("Containerfile", "docker"),
        ] {
            let lang = definition_for(&named_strip(file, model::Language::Plain, false))
                .unwrap_or_else(|| panic!("expected GtkSourceView language for {file}"));
            assert_eq!(lang.id(), expected, "{file}");
        }
        assert!(!code.can_undo());
        assert!(events.borrow().is_empty());
        assert!(view.shows_line_numbers() && view.is_highlight_current_line());
        assert!(!buffer.can_undo());
        let at = buffer.iter_at_mark(&buffer.get_insert());
        assert_eq!((at.line(), at.line_offset()), (19, 24));
        buffer.insert_at_cursor("é");
        assert!(events.borrow().contains(&Event::TextChanged(id)));
        assert!(events.borrow().contains(&Event::Caret(
            id,
            Caret {
                line: strip.caret.line,
                column: strip.caret.column.saturating_add(1),
            }
        )));
        buffer.undo();
        assert_eq!(
            buffer
                .text(&buffer.start_iter(), &buffer.end_iter(), true)
                .as_str(),
            model::fixtures::LISBON_TEXT
        );
    }

    #[cfg(feature = "fixture")]
    #[test]
    #[ignore = "requires a disposable GTK display"]
    fn focus_mode_round_trips_the_live_view_and_restores_only_the_prior_chrome() {
        gtk::test_synced(|| {
            let app = adw::Application::new(None, adw::gio::ApplicationFlags::NON_UNIQUE);
            app.register(adw::gio::Cancellable::NONE).unwrap();
            sourceview5::init();
            let options = crate::parse(&["--fixture".into(), "lisbon".into()]).unwrap();
            let (window, ui) = build(&app, &options).unwrap();
            window.present();
            let wait = |done: &dyn Fn() -> bool| {
                let deadline =
                    std::time::Instant::now() + ui.tokens.duration("toast-life").unwrap();
                while !done() {
                    assert!(std::time::Instant::now() < deadline, "focus did not settle");
                    glib::MainContext::default().iteration(false);
                    std::thread::yield_now();
                }
            };
            let toggle = || WidgetExt::activate_action(&window, "win.focus-mode", None).unwrap();
            let view = ui.front().unwrap();
            let buffer = view.buffer().downcast::<Buffer>().unwrap();
            let preview = &ui.outline.preview;
            wait(&|| {
                view.width() > 0 && preview.root.child().is_some() && preview.root.width() > 0
            });
            // Let the compositor's initial configure and preview allocation settle before
            // snapshotting the pre-focus width.
            let settled = Cell::new((window.width(), view.width()));
            let steady_since = Cell::new(std::time::Instant::now());
            wait(&|| {
                let now = (window.width(), view.width());
                if now != settled.get() {
                    settled.set(now);
                    steady_since.set(std::time::Instant::now());
                    return false;
                }
                steady_since.get().elapsed() >= std::time::Duration::from_millis(120)
            });
            let selection = || {
                buffer
                    .selection_bounds()
                    .map(|(a, b)| (a.offset(), b.offset()))
            };
            buffer.select_range(&buffer.iter_at_offset(10), &buffer.iter_at_offset(4));
            let scheme = buffer.style_scheme();
            let old_width = view.width();
            toggle();
            wait(&|| view.width() != old_width);
            assert!(ui.focus.active() && view.is_focus());
            assert_eq!(ui.outline.words.text(), "169 words");
            assert_eq!(ui.focus.status.text(), "Saved");
            assert!(!ui.header.handle.is_visible() && !ui.strip.is_visible());
            assert!(!ui.side.is_visible() && !preview.root.is_visible());
            assert!(!view.shows_line_numbers() && !view.is_highlight_current_line());
            assert_eq!(view.wrap_mode(), gtk::WrapMode::WordChar);
            assert_eq!(selection(), Some((4, 10)));
            assert!(buffer.is_highlight_syntax() && !buffer.can_undo());
            assert_eq!(buffer.style_scheme(), scheme);
            toggle();
            wait(&|| view.width() == old_width);
            assert_eq!(selection(), Some((4, 10)));
            assert!(ui.side.is_visible() && preview.root.is_visible());
            assert!(view.shows_line_numbers() && view.is_highlight_current_line());
            assert_eq!(view.wrap_mode(), gtk::WrapMode::None);

            ui.side.set_visible(false);
            preview.toggle.set_active(false);
            ui.find.open(true);
            let before = gtk::prelude::GtkWindowExt::focus(&window);
            assert!(before.is_some() && ui.find.panel.is_visible());
            toggle();
            assert!(view.is_focus() && !ui.find.panel.is_visible());
            buffer.place_cursor(&buffer.end_iter());
            buffer.insert_at_cursor("\nword ");
            wait(&|| ui.outline.words.text() == "170 words");
            assert_eq!(ui.focus.status.text(), "Not saved");
            assert!(!ui.strip.is_visible() && !preview.root.is_visible());
            let cursor = buffer.cursor_position();
            toggle();
            assert_eq!(gtk::prelude::GtkWindowExt::focus(&window), before);
            assert!(ui.find.panel.is_visible() && ui.strip.is_visible());
            assert!(!ui.side.is_visible() && !preview.root.is_visible());
            assert_eq!(ui.front().as_ref(), Some(&view));
            assert_eq!(view.buffer(), buffer.clone().upcast::<gtk::TextBuffer>());
            assert_eq!(buffer.cursor_position(), cursor);
            assert_eq!(buffer.style_scheme(), scheme);
            buffer.undo();
            assert_eq!(
                buffer
                    .text(&buffer.start_iter(), &buffer.end_iter(), true)
                    .as_str(),
                model::fixtures::LISBON_TEXT
            );
            window.destroy();
        });
    }

    #[test]
    fn live_windows_wire_roots_and_degrade_cleanly_without_a_daemon() {
        let options = crate::parse(&[]).unwrap();
        let ports = handoff(&options);
        assert!(ports.roots.is_some());
        assert!(!ports.fixture);
        // Without a live Groves daemon in the test container, list() returns Unavailable cleanly.
        let _ = ports.groves.list();
    }

    #[test]
    #[ignore = "requires a disposable GTK display"]
    fn definition_for_resolves_builtin_and_sourceview_languages() {
        gtk::test_synced(|| {
            sourceview5::init();
            let named_strip = |name: &str, lang: model::Language, untitled: bool| model::Strip {
                location: None,
                name: Text::new(name),
                language: lang,
                caret: Caret::default(),
                status: SaveState::Saved,
                untitled,
                autosaved: false,
                failed: false,
            };
            assert!(
                definition_for(&named_strip("Untitled 1", model::Language::Plain, true)).is_none()
            );
            assert!(definition_for(&named_strip("notes", model::Language::Plain, false)).is_none());
            for (file, lang, expected) in [
                ("README.md", model::Language::Markdown, "markdown"),
                ("main.rs", model::Language::Rust, "rust"),
                ("Cargo.toml", model::Language::Toml, "toml"),
                ("setup.sh", model::Language::Shell, "sh"),
                ("app.py", model::Language::Plain, "python3"),
                ("index.ts", model::Language::Plain, "typescript"),
                ("app.js", model::Language::Plain, "js"),
                ("data.json", model::Language::Plain, "json"),
                ("config.yaml", model::Language::Plain, "yaml"),
                ("main.go", model::Language::Plain, "go"),
                ("main.c", model::Language::Plain, "c"),
                ("Containerfile", model::Language::Plain, "docker"),
            ] {
                let resolved = definition_for(&named_strip(file, lang, false))
                    .unwrap_or_else(|| panic!("expected GtkSourceView language for {file}"));
                assert_eq!(resolved.id(), expected, "{file}");
            }
        });
    }

    #[cfg(feature = "fixture")]
    #[test]
    #[ignore = "requires a disposable GTK display"]
    fn split_view_supports_focus_switching_shared_buffers_undo_close_and_unsaved_safety() {
        gtk::test_synced(|| {
            let app = adw::Application::new(
                Some("dev.alderlinux.Editor.SplitViewTest"),
                adw::gio::ApplicationFlags::NON_UNIQUE,
            );
            app.register(adw::gio::Cancellable::NONE).unwrap();
            sourceview5::init();
            let options = crate::parse(&["--fixture".into(), "split-view".into()]).unwrap();
            let (window, ui) = build(&app, &options).unwrap();
            window.present();

            // Initial 17o split state: Left=model.rs (focused), Right=event.rs (dimmed).
            assert!(ui.state.borrow().is_split());
            let (model_id, event_id, focused) = ui.state.borrow().split_panes().unwrap();
            assert_eq!(focused, Pane::Left);
            assert!(ui.left_pane.has_css_class("on"));
            assert!(!ui.right_pane.has_css_class("on"));
            assert!(ui.left_header.root.is_visible());
            assert!(ui.right_header.root.is_visible());
            assert!(ui.right_pane.is_visible());

            let left_view = ui.pane_view(Pane::Left).unwrap();
            let right_view = ui.pane_view(Pane::Right).unwrap();
            assert_ne!(left_view.buffer(), right_view.buffer());

            // Editing in Left pane updates only model.rs.
            left_view.buffer().insert_at_cursor("// left edit\n");
            assert!(ui.text_of(model_id).unwrap().contains("// left edit"));
            assert!(!ui.text_of(event_id).unwrap().contains("// left edit"));
            left_view.buffer().undo();
            assert!(!ui.text_of(model_id).unwrap().contains("// left edit"));

            // Switch focus to Right pane: copper header class + strip + active tab move right.
            ui.sender()(Event::FocusPane(Pane::Right));
            assert_eq!(ui.state.borrow().focused_pane(), Pane::Right);
            assert_eq!(ui.state.borrow().current(), Some(event_id));
            assert!(!ui.left_pane.has_css_class("on"));
            assert!(ui.right_pane.has_css_class("on"));
            assert_eq!(ui.front().unwrap(), right_view);

            // Editing in Right pane updates only event.rs; undo/redo work cleanly.
            right_view.buffer().insert_at_cursor("// right edit\n");
            assert!(ui.text_of(event_id).unwrap().contains("// right edit"));
            assert!(!ui.text_of(model_id).unwrap().contains("// right edit"));
            right_view.buffer().undo();
            assert!(!ui.text_of(event_id).unwrap().contains("// right edit"));
            right_view.buffer().redo();
            assert!(ui.text_of(event_id).unwrap().contains("// right edit"));
            right_view.buffer().undo();

            // Opening the SAME file in both panes shares one Buffer so edits & undo stay in step.
            ui.sender()(Event::SelectBeside(event_id));
            assert_eq!(
                ui.state.borrow().split_panes(),
                Some((event_id, event_id, Pane::Left))
            );
            let shared_left = ui.pane_view(Pane::Left).unwrap();
            let shared_right = ui.pane_view(Pane::Right).unwrap();
            assert_ne!(shared_left, shared_right);
            assert_eq!(shared_left.buffer(), shared_right.buffer());
            shared_left.buffer().insert_at_cursor("// synced\n");
            let right_text = shared_right.buffer().text(
                &shared_right.buffer().start_iter(),
                &shared_right.buffer().end_iter(),
                true,
            );
            assert!(right_text.contains("// synced"));
            shared_right.buffer().undo();
            let left_text = shared_left.buffer().text(
                &shared_left.buffer().start_iter(),
                &shared_left.buffer().end_iter(),
                true,
            );
            assert!(!left_text.contains("// synced"));
            shared_left.buffer().redo();
            assert!(ui.text_of(event_id).unwrap().contains("// synced"));
            shared_right.buffer().undo();

            // Unsaved-close safety in BOTH panes (untitled doc with text prompts to discard).
            ui.sender()(Event::NewUntitled);
            let untitled = ui.state.borrow().current().unwrap();
            ui.front()
                .unwrap()
                .buffer()
                .insert_at_cursor("unsaved note");
            assert_eq!(
                ui.state.borrow().split_panes(),
                Some((untitled, event_id, Pane::Left))
            );
            // Closing untitled in Left pane opens discard confirm dialog instead of dropping it.
            ui.sender()(Event::Close(untitled));
            assert!(window.visible_dialog().is_some());
            assert!(ui.state.borrow().is_split());
            assert_eq!(ui.text_of(untitled).as_deref(), Some("unsaved note"));
            // Cancel the dialog -> split view and text remain intact.
            window.visible_dialog().unwrap().force_close();
            while glib::MainContext::default().iteration(false) {}
            assert!(window.visible_dialog().is_none());
            assert!(ui.state.borrow().is_split());
            assert_eq!(ui.text_of(untitled).as_deref(), Some("unsaved note"));

            // Put untitled in Right pane too and verify unsaved-close safety there as well.
            ui.sender()(Event::FocusPane(Pane::Right));
            ui.sender()(Event::Select(untitled));
            assert_eq!(ui.state.borrow().focused_pane(), Pane::Right);
            ui.sender()(Event::Close(untitled));
            assert!(window.visible_dialog().is_some());
            window.visible_dialog().unwrap().force_close();
            while glib::MainContext::default().iteration(false) {}
            assert_eq!(ui.text_of(untitled).as_deref(), Some("unsaved note"));

            // Closing a pane via its header button exits split view and keeps all tabs intact.
            ui.sender()(Event::Select(event_id));
            ui.sender()(Event::FocusPane(Pane::Left));
            ui.sender()(Event::Select(model_id));
            ui.right_header.close.emit_clicked();
            assert!(!ui.state.borrow().is_split());
            assert_eq!(ui.state.borrow().current(), Some(model_id));
            assert!(!ui.right_pane.is_visible());
            assert!(!ui.left_header.root.is_visible());
            assert!(ui.text_of(untitled).as_deref() == Some("unsaved note"));
            assert!(ui.shown.borrow().len() == 3);

            window.destroy();
        });
    }
}
