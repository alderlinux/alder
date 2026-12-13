//! A window owns its model. Switching tabs never re-creates a buffer or its undo history.
use crate::{
    chrome::{self, SendEvent},
    commands::{Action, Commands},
    find::Find,
    guides,
    outline::OutlinePane,
};
use alder_apps::{FakeApps, open::FakeLauncher};
use alder_editor_model::{
    self as model, Caret, Command, DocumentId, Event, SaveState, State, Tab, WindowView,
};
use alder_theme_bridges::{
    Mode,
    sourceview::{STYLES_DIR, scheme_id},
};
use alder_tokens::Tokens;
use alder_ui::widgets;
use groves_core::{fake::FakeGroves, location::Roots, port::Groves};
use libadwaita::{self as adw, glib, gtk, prelude::*};
use sourceview5::{
    Buffer, LanguageManager, StyleSchemeManager, View,
    prelude::{BufferExt, ViewExt},
};
use std::{cell::RefCell, collections::BTreeMap, num::NonZeroU32, rc::Rc};

struct Handoff {
    roots: Option<Roots>,
    groves: Box<dyn Groves>,
    apps: FakeApps,
    launcher: FakeLauncher,
}

/// The single Groves factory. The desktop service is unavailable until #441.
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
            apps,
            launcher: FakeLauncher::new(),
        };
    }
    Handoff {
        roots: None,
        groves: Box::new(FakeGroves::unavailable()),
        apps: FakeApps::default(),
        launcher: FakeLauncher::new(),
    }
}

struct Window {
    handoff: Handoff,
    state: RefCell<State>,
    shown: RefCell<Vec<Tab>>,
    header: chrome::Tabs,
    find: Rc<Find>,
    outline: Rc<OutlinePane>,
    #[cfg(feature = "fixture")]
    project: Option<(gtk::Box, model::fixtures::Project)>,
    strip: gtk::Box,
    position: gtk::Label,
    stack: gtk::Stack,
    empty: gtk::Widget,
    messages: adw::ToastOverlay,
    pages: RefCell<BTreeMap<DocumentId, gtk::ScrolledWindow>>,
    tokens: Tokens,
    #[cfg(feature = "fixture")]
    seed: Option<(DocumentId, &'static str)>,
}

pub fn present(app: &adw::Application, options: &super::Options) -> Result<(), String> {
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
    let header = chrome::Tabs::new(&window, &show, &outline.preview.toggle, &find.toggle)
        .map_err(|e| e.to_string())?;
    let strip = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    strip.add_css_class("editor-strip");
    let position = gtk::Label::new(None);
    position.add_css_class("position");
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let stack = gtk::Stack::builder().vexpand(true).build();
    let WindowView::Empty(empty) = model::view(&State::default()).map_err(|e| e.to_string())?
    else {
        return Err("expected empty window".into());
    };
    let empty = adw::StatusPage::builder()
        .icon_name(empty.icon.as_str())
        .title(empty.title.as_str())
        .description("Use + or Ctrl+N to start a document. Saving is not available yet.")
        .build()
        .upcast::<gtk::Widget>();
    stack.add_child(&empty);
    content.append(&strip);
    let split = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    split.set_homogeneous(true);
    let source = gtk::Overlay::new();
    source.set_child(Some(&stack));
    source.add_overlay(&outline.guides);
    source.add_overlay(&find.outline);
    split.append(&source);
    split.append(&outline.preview.root);
    let editing = gtk::Overlay::new();
    editing.set_child(Some(&split));
    editing.add_overlay(&find.panel);
    content.append(&editing);
    let messages = adw::ToastOverlay::new();
    messages.set_child(Some(&content));
    window.set_content(Some(&widgets::app_window(
        Some(side.upcast_ref()),
        header.handle.upcast_ref(),
        messages.upcast_ref(),
    )));
    // Start with room for a page of text. GTK and the compositor can still shrink it.
    let page = tokens.app("pal-width").ok_or("missing palette width")?;
    window.set_default_size(
        (page + tokens.app("sidebar-width").ok_or("missing sidebar width")?) as i32,
        page as i32,
    );
    let driver = Rc::new(Window {
        handoff: handoff(options),
        state: RefCell::new(options.state.clone()),
        shown: RefCell::default(),
        header,
        find,
        outline,
        #[cfg(feature = "fixture")]
        project: options.project.clone().map(|project| (folder, project)),
        strip,
        position,
        stack,
        empty,
        messages,
        pages: RefCell::default(),
        tokens,
        #[cfg(feature = "fixture")]
        seed: options.state.current().zip(options.fixture_text),
    });
    let send = driver.sender();
    driver
        .header
        .add
        .connect_clicked(move |_| send(Event::NewUntitled));
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let parent = window.downgrade();
    let ui = driver.clone();
    let send = driver.sender();
    keys.connect_key_pressed(move |_, key, _, modifiers| {
        if parent
            .upgrade()
            .is_none_or(|w| w.visible_dialog().is_some())
        {
            return glib::Propagation::Proceed;
        }
        if key == gtk::gdk::Key::Escape && ui.find.toggle.is_active() {
            ui.find.toggle.set_active(false);
            return glib::Propagation::Stop;
        }
        let action = commands.resolve(key, modifiers, &ui.shown.borrow());
        if let Some(action) = action {
            match action {
                Action::Document(event) => send(event),
                Action::Find => ui.find.open(false),
                Action::Replace => ui.find.open(true),
            }
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    window.add_controller(keys);
    driver.render(true);
    #[cfg(feature = "fixture")]
    if let Some(find) = options.find {
        driver.find.seed(find);
    }
    window.connect_close_request(move |window| {
        if window.visible_dialog().is_some() {
            return glib::Propagation::Stop;
        }
        if !has_unsaved(&driver.shown.borrow()) {
            return glib::Propagation::Proceed;
        }
        confirm_discard(window);
        glib::Propagation::Stop
    });
    window.present();
    Ok(())
}

fn has_unsaved(tabs: &[Tab]) -> bool {
    tabs.iter().any(|tab| tab.status != SaveState::Saved)
}

fn confirm_discard(window: &adw::ApplicationWindow) {
    let dialog = adw::AlertDialog::new(
        Some("Discard all unsaved changes?"),
        Some(
            "Saving and keeping drafts are not available yet. Closing Editor will permanently discard all unsaved changes in every tab.",
        ),
    );
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("discard", "Discard All");
    dialog.set_response_appearance("discard", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    let weak = window.downgrade();
    dialog.connect_response(Some("discard"), move |_, _| {
        if let Some(window) = weak.upgrade() {
            window.destroy();
        }
    });
    dialog.present(Some(window));
}

// No save or draft backend yet. Never acknowledge a write or a keep without one.
fn apply(state: State, event: Event) -> (State, Option<&'static str>) {
    let unavailable = Some("Saving is not available yet. Copy your text before closing Editor.");
    if matches!(event, Event::SaveRequested(_)) {
        // Don't start a write just to fail it: that would mark even a clean file edited.
        return (state, unavailable);
    }
    let (state, command) = model::step(state, event);
    match command {
        Command::None => (state, None),
        Command::Keep(id, req) => (
            model::step(state, Event::KeepFailed(id, req)).0,
            Some("This tab is still open. Editor cannot keep unsaved changes yet."),
        ),
        Command::ChooseDestination(_) => (state, unavailable),
        Command::Write { id, request, .. } => (
            model::step(state, Event::SaveFailed(id, request)).0,
            unavailable,
        ),
        Command::Reload(id, req) => (
            model::step(state, Event::ReloadFailed(id, req)).0,
            Some("Reloading is not available yet."),
        ),
        Command::IdExhausted => (state, Some("No more document identifiers are available.")),
    }
}

impl Window {
    fn sender(self: &Rc<Self>) -> SendEvent {
        let target = Rc::downgrade(self);
        Rc::new(move |event| {
            let Some(ui) = target.upgrade() else { return };
            let focus = matches!(
                event,
                Event::Select(_) | Event::Close(_) | Event::NewUntitled
            );
            if let Event::TextChanged(id) = &event {
                ui.outline.changed(*id);
            }
            let (state, message) = apply(ui.state.take(), event);
            ui.state.replace(state);
            if let Some(message) = message {
                ui.messages.add_toast(adw::Toast::new(message));
            }
            ui.render(focus);
        })
    }

    fn render(self: &Rc<Self>, focus: bool) {
        let (tabs, strip) = match model::view(&self.state.borrow()) {
            Ok(WindowView::Documents { tabs, strip }) => (tabs, Some(strip)),
            Ok(WindowView::Empty(_)) => (Vec::new(), None),
            Err(error) => {
                tracing::error!(%error, "cannot display Editor");
                return;
            }
        };
        if let Some(strip) = &strip {
            self.position.set_label(&format!(
                "Ln {}, Col {}",
                strip.caret.line, strip.caret.column
            ));
        }
        let changed = *self.shown.borrow() != tabs;
        if changed {
            self.header.show(&tabs, &self.sender());
            #[cfg(feature = "fixture")]
            if let Some((folder, project)) = &self.project
                && let Err(error) = chrome::folder(folder, project, &tabs, self.sender())
            {
                tracing::error!(%error, "cannot display example project");
            }
            self.pages.borrow_mut().retain(|id, page| {
                if tabs.iter().any(|t| t.id == *id) {
                    return true;
                }
                self.stack.remove(page);
                false
            });
            self.shown.replace(tabs);
        }
        self.strip.set_visible(strip.is_some());
        let Some((id, strip)) = self.state.borrow().current().zip(strip) else {
            self.find.front(None);
            self.outline.clear();
            self.stack.set_visible_child(&self.empty);
            return;
        };
        if changed {
            let folder = self.handoff.roots.as_ref().and_then(|roots| {
                let list = self.handoff.groves.list().ok()?;
                self.state.borrow().current_folder(roots, &list)
            });
            chrome::strip(&self.strip, &strip, &self.position, folder.as_ref());
            if let Some(folder) = folder {
                let button = chrome::code_button();
                let weak = Rc::downgrade(self);
                button.connect_clicked(move |_| {
                    let Some(ui) = weak.upgrade() else { return };
                    if ui.state.borrow().current() != Some(id) {
                        return;
                    }
                    let ports = &ui.handoff;
                    let message = match folder.open_in_code(
                        ports.groves.as_ref(),
                        &ports.apps,
                        &ports.launcher,
                    ) {
                        Ok(()) => "Example request recorded. VS Code was not opened.",
                        Err(error) => error.message(),
                    };
                    ui.messages.add_toast(adw::Toast::new(message));
                });
                self.strip.append(&button);
            }
        }
        if !focus {
            self.outline.follow(strip.caret);
            return;
        }
        let page = self
            .pages
            .borrow_mut()
            .entry(id)
            .or_insert_with(|| {
                #[cfg(not(feature = "fixture"))]
                let text = "";
                #[cfg(feature = "fixture")]
                let text = self
                    .seed
                    .filter(|(target, _)| *target == id)
                    .map_or("", |(_, text)| text);
                let view = source(&self.tokens, id, text, &strip, self.sender());
                let page = gtk::ScrolledWindow::builder().child(&view).build();
                guides::watch_scroll(&page, &self.outline.guides);
                self.find.watch(&view, &page);
                self.stack.add_child(&page);
                page
            })
            .clone();
        self.stack.set_visible_child(&page);
        let Some(view) = page.child().and_downcast::<View>() else {
            return;
        };
        self.find.front(Some(&view));
        match strip.language {
            model::Language::Markdown | model::Language::Rust | model::Language::Toml => {
                self.outline.show(id, &view, &strip)
            }
            model::Language::Shell | model::Language::Plain => self.outline.clear(),
        }
        view.grab_focus();
    }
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

fn definition(language: model::Language) -> Option<sourceview5::Language> {
    use model::Language;
    let id = match language {
        Language::Markdown => "markdown",
        Language::Rust => "rust",
        Language::Toml => "toml",
        Language::Shell => "sh",
        Language::Plain => return None,
    };
    LanguageManager::default().language(id)
}

pub(super) fn source(
    tokens: &Tokens,
    id: DocumentId,
    text: &str,
    strip: &model::Strip,
    send: SendEvent,
) -> View {
    let buffer = Buffer::new(None);
    let language = definition(strip.language);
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
    let view = View::with_buffer(&buffer);
    view.add_css_class("editor-source");
    view.set_monospace(true);
    if matches!(
        strip.language,
        model::Language::Rust | model::Language::Toml
    ) {
        view.set_tab_width(guides::WIDTH);
        view.set_insert_spaces_instead_of_tabs(true);
        buffer.set_highlight_matching_brackets(true);
    }
    view.set_show_line_numbers(true);
    view.set_highlight_current_line(true);
    view.set_left_margin(tokens.space("8").unwrap_or_default() as i32);
    view.set_top_margin(tokens.app("banner-pad-end").unwrap_or_default() as i32);
    let gap = tokens.app("crumb-gap").unwrap_or_default() as i32;
    view.set_pixels_above_lines(gap / 2);
    view.set_pixels_below_lines(gap / 2);
    let settings = view.settings();
    style(&buffer, &settings);
    let weak = buffer.downgrade();
    let changed = settings.connect_gtk_application_prefer_dark_theme_notify(move |settings| {
        if let Some(buffer) = weak.upgrade() {
            style(&buffer, settings);
        }
    });
    view.add_weak_ref_notify_local(move || settings.disconnect(changed));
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
        assert!(definition(model::Language::Plain).is_none());
        assert_eq!(definition(model::Language::Toml).unwrap().id(), "toml");
        assert_eq!(definition(model::Language::Shell).unwrap().id(), "sh");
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

    #[test]
    fn ordinary_windows_have_no_grove_or_launcher_fallback() {
        let options = crate::parse(&[]).unwrap();
        let ports = handoff(&options);
        assert!(ports.roots.is_none());
        assert!(matches!(
            ports.groves.list(),
            Err(groves_core::port::PortError::Unavailable(_))
        ));
        assert!(ports.launcher.launched().is_empty());
    }

    #[test]
    fn unavailable_persistence_never_loses_or_acknowledges_edits() {
        let (state, note) = model::fixtures::lisbon().unwrap();
        let (clean, message) = apply(state.clone(), Event::SaveRequested(note));
        assert!(message.is_some());
        assert_eq!(clean, state);
        let WindowView::Documents { tabs, .. } = model::view(&state).unwrap() else {
            panic!("no tabs")
        };
        assert!(has_unsaved(&tabs)); // Includes background tabs.
        let (mut edited, _) = apply(state, Event::TextChanged(note));
        for event in [
            Event::SaveRequested(note),
            Event::Close(note),
            Event::Close(note),
        ] {
            let (next, message) = apply(edited.clone(), event);
            assert!(message.is_some());
            assert_eq!(model::view(&next), model::view(&edited));
            edited = next;
        }
    }
}
