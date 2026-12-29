//! A session owns just one entry (including its selection and input method). Replace the
//! kit's result list, not that entry, when a worker replies or the selection changes.
use super::{Commands, Window, model};
use alder_editor_model::quick_open::{self as quick, Files, Open, QueryKind, Results, Target};
use alder_fileops::{RecentsError, Search};
use alder_fileops_gio::search::LocalSearch;
use alder_fileops_gio::{GioFs, GioRecents};
use alder_ui::widgets;
use alder_view::{ActionId, Keycap};
use groves_core::location::Roots;
use libadwaita::{gio, glib, gtk, gtk::gdk, prelude::*};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

pub(super) struct Session {
    panel: gtk::Box,
    field: gtk::Entry,
    scroll: gtk::ScrolledWindow,
    status: gtk::Label,
    roots: Roots,
    files: RefCell<Files>,
    results: RefCell<Results>,
    waiting_outline: Cell<bool>,
}

impl Window {
    pub(super) fn open_quick(self: &Rc<Self>, query: &str) {
        if self.focus.active() {
            self.toggle_focus();
        }
        self.find.toggle.set_active(false);
        if let Err(error) = self.start_quick(query) {
            tracing::error!(%error, "cannot display Quick open");
            self.toast("Quick open is unavailable.");
        }
    }

    fn start_quick(self: &Rc<Self>, query: &str) -> Result<(), String> {
        let delay = self
            .tokens
            .duration("fast")
            .ok_or("missing fast duration")?;
        let roots = self.handoff.roots.clone().unwrap_or_else(|| {
            let home = glib::home_dir();
            Roots {
                groves: home.join("Groves"),
                home,
            }
        });
        let files = Files::new(roots.clone(), self.handoff.groves.as_ref());
        let mut initial = quick::results(
            query,
            &self.state.borrow(),
            &files,
            &self.commands.keys,
            None,
            0,
        )
        .map_err(|e| e.to_string())?;
        // The kit binds Enter and arrows to the selection at construction. Those bindings
        // must not carry a stale selection; capture navigation against the latest results.
        initial.view.selected = None;
        let weak = Rc::downgrade(self);
        let dismiss = weak.clone();
        let panel = widgets::palette(
            &initial.view,
            move |query| {
                let Some(ui) = weak.upgrade() else { return };
                let session = ui.quick.borrow().clone();
                if let Some(session) = session
                    && session.field.text() == query
                {
                    session.query(&ui, query);
                }
            },
            |_| {},
            |_| {},
            move || {
                if let Some(ui) = dismiss.upgrade() {
                    ui.close_quick();
                }
            },
        )
        .downcast::<gtk::Box>()
        .map_err(|widget| format!("unexpected palette type: {}", widget.type_()))?;
        let field = panel
            .first_child()
            .and_downcast::<gtk::Entry>()
            .ok_or("missing palette field")?;
        let list = field.next_sibling().ok_or("missing palette list")?;
        panel.remove(&list);
        panel.remove(&field);
        let header = gtk::Overlay::new();
        field.set_icon_from_icon_name(gtk::EntryIconPosition::Primary, Some("search-symbolic"));
        field.set_position(-1);
        header.set_child(Some(&field));
        let prefixes = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        prefixes.add_css_class("prefixes");
        prefixes.set_halign(gtk::Align::End);
        prefixes.set_can_target(false);
        for (prefix, name) in [("@", "symbols"), (":", "line"), (">", "commands")] {
            prefixes.append(&widgets::keycap(
                &Keycap::new(prefix).map_err(|e| e.to_string())?,
            ));
            prefixes.append(&gtk::Label::new(Some(name)));
        }
        header.add_overlay(&prefixes);
        panel.prepend(&header);
        let scroll = gtk::ScrolledWindow::builder()
            .propagate_natural_height(true)
            .max_content_height(self.tokens.shell("panel-width") as i32)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .build();
        panel.insert_child_after(&scroll, Some(&header));
        let status = gtk::Label::builder().wrap(true).xalign(0.0).build();
        status.add_css_class("alder-pcap");
        panel.insert_child_after(&status, Some(&scroll));
        panel.add_css_class("editor-quick");
        panel.set_halign(gtk::Align::Center);
        panel.set_valign(gtk::Align::Start);
        let session = Rc::new(Session {
            panel,
            field,
            scroll,
            status,
            roots,
            files: RefCell::new(files),
            results: RefCell::new(initial),
            waiting_outline: Cell::default(),
        });
        let weak = Rc::downgrade(self);
        let current = Rc::downgrade(&session);
        session.field.connect_activate(move |_| {
            if let (Some(ui), Some(session)) = (weak.upgrade(), current.upgrade()) {
                session.choose(&ui, None, Open::Here);
            }
        });
        self.quick.replace(Some(session.clone()));
        self.overlay.add_overlay(&session.panel);
        if let Some(content) = self.overlay.child() {
            content.set_can_target(false);
        }
        session.field.grab_focus_without_selecting();
        session.query(self, query);
        session.read_recents(self);
        let weak = Rc::downgrade(self);
        let current = Rc::downgrade(&session);
        glib::timeout_add_local(delay, move || {
            let (Some(ui), Some(session)) = (weak.upgrade(), current.upgrade()) else {
                return glib::ControlFlow::Break;
            };
            let changed = session.files.borrow_mut().poll();
            if changed || session.waiting_outline.get() {
                session.refresh(&ui);
            }
            glib::ControlFlow::Continue
        });
        Ok(())
    }

    pub(super) fn close_quick(&self) {
        if let Some(session) = self.quick.take() {
            self.overlay.remove_overlay(&session.panel);
            if let Some(content) = self.overlay.child() {
                content.set_can_target(true);
            }
            if let Some(view) = self.front() {
                view.grab_focus();
            }
        }
    }

    pub(super) fn quick_key(
        self: &Rc<Self>,
        key: gdk::Key,
        modifiers: gdk::ModifierType,
    ) -> glib::Propagation {
        use gdk::Key;
        let Some(session) = self.quick.borrow().clone() else {
            return glib::Propagation::Proceed;
        };
        match key {
            Key::Up | Key::Down => {
                session.results.borrow_mut().step(key == Key::Down);
                session.draw(self);
            }
            Key::Return | Key::KP_Enter if modifiers.contains(gdk::ModifierType::CONTROL_MASK) => {
                session.choose(self, None, Open::Beside)
            }
            Key::Escape => self.close_quick(),
            Key::Tab | Key::ISO_Left_Tab => (),
            _ => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    }

    fn open_quick_file(self: &Rc<Self>, _file: model::File) -> Result<(), String> {
        #[cfg(feature = "fixture")]
        if let Some(example) = &self.example {
            let error = "Could not open this example.";
            let loaded = alder_fileops::save::load(&example.fs, &_file.path).map_err(|reason| {
                tracing::error!(%reason, "cannot load example");
                error
            })?;
            let text = String::from_utf8(loaded.bytes).map_err(|reason| {
                tracing::error!(%reason, "invalid example encoding");
                error
            })?;
            let (state, command) =
                model::step(self.state.take(), model::Event::Open(_file, loaded.stamp));
            self.state.replace(state);
            if command != model::Command::None {
                return Err(error.into());
            }
            let current = self.state.borrow().current();
            if let Some(id) = current {
                self.seeds.borrow_mut().insert(id, text);
            }
            self.render(true);
            return Ok(());
        }
        self.open_file(_file)
    }
}

impl Session {
    fn read_recents(self: &Rc<Self>, ui: &Rc<Window>) {
        #[cfg(feature = "fixture")]
        if ui.fixture {
            self.files.borrow_mut().recent = Some(
                ui.example
                    .as_ref()
                    .map_or(Ok(Vec::new()), |e| quick::recent_files(&e.recents, &e.fs)),
            );
            self.refresh(ui);
            return;
        }
        let weak = Rc::downgrade(ui);
        let current = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let answer =
                gio::spawn_blocking(|| quick::recent_files(&GioRecents::new(), &GioFs::new()))
                    .await;
            if let (Some(ui), Some(session)) = (weak.upgrade(), current.upgrade()) {
                session.files.borrow_mut().recent =
                    Some(answer.unwrap_or(Err(RecentsError::Unavailable)));
                session.refresh(&ui);
            }
        });
    }

    fn query(self: &Rc<Self>, ui: &Rc<Window>, query: &str) {
        let mut files = self.files.borrow_mut();
        files.begin(query, |q| {
            #[cfg(feature = "fixture")]
            if ui.fixture {
                let empty = alder_fileops::MemFs::new();
                let fs = ui.example.as_ref().map_or(&empty, |e| &e.fs);
                return alder_fileops::MemSearch::new(fs, self.roots.clone()).search(q);
            }
            LocalSearch::on_session_bus(self.roots.clone()).search(q)
        });
        files.poll();
        drop(files);
        self.refresh(ui);
    }

    fn refresh(self: &Rc<Self>, ui: &Rc<Window>) {
        let query = self.field.text();
        let lines = ui
            .front()
            .and_then(|v| u32::try_from(v.buffer().line_count()).ok())
            .unwrap_or_default();
        let result = ui.outline.with_current(|outline, pending| {
            self.waiting_outline
                .set(pending && matches!(quick::parse(&query), QueryKind::Symbols(_)));
            quick::results(
                &query,
                &ui.state.borrow(),
                &self.files.borrow(),
                &ui.commands.keys,
                outline,
                lines,
            )
        });
        match result {
            Ok(mut results) => {
                results.keep_selection(&self.results.borrow());
                self.results.replace(results);
                self.draw(ui);
            }
            Err(error) => {
                tracing::error!(%error, "cannot update Quick open");
                self.results.borrow_mut().view.selected = None;
                self.scroll.set_visible(false);
                self.message("Cannot display results.");
            }
        }
    }

    fn message(&self, text: &str) {
        self.status.set_label(text);
        self.status.set_visible(!text.is_empty());
    }

    fn draw(self: &Rc<Self>, ui: &Rc<Window>) {
        let (message, kit) = {
            let results = self.results.borrow();
            let weak = Rc::downgrade(ui);
            let current = Rc::downgrade(self);
            let kit = widgets::palette(
                &results.view,
                |_| {},
                |_| {},
                move |id| {
                    if let (Some(ui), Some(session)) = (weak.upgrade(), current.upgrade()) {
                        session.choose(&ui, Some(id), Open::Here);
                    }
                },
                || {},
            );
            (results.message().to_owned(), kit)
        };
        self.message(&message);
        let Some(list) = kit.first_child().and_then(|field| field.next_sibling()) else {
            return;
        };
        let Ok(kit) = kit.downcast::<gtk::Box>() else {
            return;
        };
        kit.remove(&list);
        self.scroll.set_visible(list.is_visible());
        self.scroll.set_child(Some(&list));
        // Scroll only after GTK has allocated the new rows, including group headings.
        let scroll = self.scroll.downgrade();
        list.add_tick_callback(move |list, _| {
            if list.height() == 0 {
                return glib::ControlFlow::Continue;
            }
            let mut child = list.first_child();
            while let Some(row) = child {
                if row.has_css_class("on")
                    && let Some(scroll) = scroll.upgrade()
                    && let Some(rect) = row.compute_bounds(list)
                {
                    scroll
                        .vadjustment()
                        .clamp_page(rect.y().into(), (rect.y() + rect.height()).into());
                    break;
                }
                child = row.next_sibling();
            }
            glib::ControlFlow::Break
        });
    }

    fn choose(self: &Rc<Self>, ui: &Rc<Window>, id: Option<&ActionId>, mode: Open) {
        if !ui
            .quick
            .borrow()
            .as_ref()
            .is_some_and(|s| Rc::ptr_eq(s, self))
        {
            return;
        }
        let results = self.results.borrow();
        let Some(id) = id.or(results.view.selected.as_ref()).cloned() else {
            return;
        };
        let Some(target) = results.activate(&id, mode) else {
            return;
        };
        drop(results);
        let result = target.and_then(|target| {
            match target {
                Target::Tab(id) => {
                    ui.close_quick();
                    ui.sender()(model::Event::Select(id));
                }
                Target::File(file) => {
                    ui.close_quick();
                    if let Err(message) = ui.open_quick_file(file) {
                        ui.toast(&message);
                    }
                }
                Target::Jump(at) => {
                    let error = "Position unavailable.";
                    let view = ui.front().ok_or(error)?;
                    crate::outline::jump(&view, at).ok_or(error)?;
                    ui.close_quick();
                }
                Target::Command(id) => {
                    let action = Commands::action(id.as_str(), &ui.shown.borrow())
                        .ok_or("Open a document first.")?;
                    ui.close_quick();
                    ui.run(action);
                }
            }
            Ok(())
        });
        if let Err(message) = result {
            self.results.borrow_mut().refuse(id, message);
            self.draw(ui);
        }
    }
}

#[cfg(all(test, feature = "fixture"))]
mod tests {
    use super::*;
    use gdk::{Key, ModifierType as Mods};
    use libadwaita as adw;

    // Leave the fake's events queued until the test chooses to poll them, like a slow walk.
    fn delay_file(session: &Session, name: &str) {
        use alder_fileops::{FileSpec, MemFs, MemSearch};
        let path = session.roots.home.join(name);
        let fs = MemFs::build()
            .file(path.to_str().unwrap(), FileSpec::text("note"))
            .finish()
            .unwrap();
        session
            .files
            .borrow_mut()
            .begin(&session.field.text(), |q| {
                MemSearch::new(&fs, session.roots.clone()).search(q)
            });
        assert!(session.files.borrow().pending());
    }

    #[test]
    #[ignore = "requires a disposable GTK display"]
    fn enter_during_file_search_does_not_close_the_saved_document() {
        gtk::test_synced(|| {
            let app = adw::Application::new(
                Some("dev.alderlinux.Editor.DelayedSearchTest"),
                gio::ApplicationFlags::NON_UNIQUE,
            );
            app.register(gio::Cancellable::NONE).unwrap();
            sourceview5::init();
            let options = crate::parse(&["--fixture".into(), "lisbon".into()]).unwrap();
            let (window, ui) = super::super::build(&app, &options).unwrap();
            window.present();
            let note = ui.front().unwrap();
            let original = ui.state.borrow().clone();
            ui.open_quick("close");
            let session = ui.quick.borrow().clone().unwrap();
            delay_file(&session, "close.txt");
            session.refresh(&ui);
            session.field.emit_activate();
            assert_eq!(*ui.state.borrow(), original);
            assert_eq!(ui.front().unwrap(), note);
            assert!(ui.quick.borrow().is_some());
            assert!(session.files.borrow_mut().poll());
            session.refresh(&ui);
            let results = session.results.borrow();
            let selected = results.view.selected.as_ref().unwrap();
            assert!(
                matches!(results.activate(selected, Open::Here), Some(Ok(Target::File(file))) if file.path.name().unwrap().as_str() == "close.txt")
            );
            drop(results);
            assert_eq!(*ui.state.borrow(), original);
            session.files.borrow_mut().recent = None;
            session.field.set_text(">close");
            session.field.emit_activate();
            assert!(ui.quick.borrow().is_none());
            assert!(
                !ui.shown
                    .borrow()
                    .iter()
                    .any(|tab| Some(tab.id) == original.current())
            );
            window.destroy();
        });
    }

    #[test]
    #[ignore = "requires a disposable GTK display"]
    fn quick_open_navigates_and_never_substitutes_an_unsupported_open() {
        gtk::test_synced(|| {
            let app = adw::Application::new(
                Some("dev.alderlinux.Editor.QuickOpenTest"),
                gio::ApplicationFlags::NON_UNIQUE,
            );
            app.register(gio::Cancellable::NONE).unwrap();
            sourceview5::init();
            let options = crate::parse(&["--fixture".into(), "quick-open".into()]).unwrap();
            let (window, ui) = super::super::build(&app, &options).unwrap();
            window.present();
            let note = ui.front().unwrap();
            let initial = ui.state.borrow().clone();
            let session = ui.quick.borrow().clone().unwrap();
            let key = |key, mods| assert_eq!(ui.quick_key(key, mods), glib::Propagation::Stop);
            let recents = session.files.borrow_mut().recent.take();
            session.refresh(&ui);
            key(Key::Down, Mods::empty());
            key(Key::Return, Mods::CONTROL_MASK);
            assert!(session.status.text().contains("beside"));
            session.files.borrow_mut().recent = recents;
            session.refresh(&ui);
            assert!(session.status.text().contains("beside"));
            assert_eq!(*ui.state.borrow(), initial);
            assert_eq!(ui.front().unwrap(), note);
            session.field.emit_activate();
            assert!(ui.quick.borrow().is_none());
            let buffer = ui.front().unwrap().buffer();
            assert!(
                buffer
                    .text(&buffer.start_iter(), &buffer.end_iter(), true)
                    .starts_with("[workspace]")
            );
            ui.open_quick("");
            let second = ui.quick.borrow().clone().unwrap();
            second.field.set_text("Lisbon");
            second.field.emit_activate();
            assert_eq!(ui.front().unwrap(), note);
            ui.open_quick(":9999");
            let line = ui.quick.borrow().clone().unwrap();
            line.field.emit_activate();
            assert!(ui.quick.borrow().is_some());
            line.field.set_text(":6");
            line.field.emit_activate();
            assert_eq!(
                note.buffer()
                    .iter_at_mark(&note.buffer().get_insert())
                    .line(),
                5
            );
            ui.open_quick(":1");
            let stale = ui.quick.borrow().clone().unwrap();
            note.buffer().insert_at_cursor("more");
            assert!(ui.quick.borrow().is_none());
            stale.field.emit_activate();
            assert_eq!(
                note.buffer()
                    .iter_at_mark(&note.buffer().get_insert())
                    .line(),
                5
            );
            ui.open_quick(">new");
            key(Key::Escape, Mods::empty());
            assert_eq!(ui.front().unwrap(), note);
            assert!(ui.quick.borrow().is_none());
            window.destroy();

            let options = crate::parse(&["--fixture".into(), "lisbon".into()]).unwrap();
            let (window, ui) = super::super::build(&app, &options).unwrap();
            window.present();
            let note = ui.front().unwrap();
            note.buffer().insert_at_cursor("keep");
            let original = ui.state.borrow().clone();
            ui.open_quick("example");
            let session = ui.quick.borrow().clone().unwrap();
            let path =
                alder_fileops::Path::parse(session.roots.home.join("example.md").to_str().unwrap())
                    .unwrap();
            session.files.borrow_mut().recent = Some(Ok(vec![path]));
            session.field.set_text("example.md");
            delay_file(&session, "another-example.md");
            session.refresh(&ui);
            let selected = session.results.borrow().view.selected.clone();
            session.field.emit_activate();
            assert!(session.status.text().contains("from disk"));
            assert!(session.files.borrow_mut().poll());
            session.refresh(&ui);
            assert!(session.status.text().contains("from disk"));
            assert_eq!(session.results.borrow().view.selected, selected);
            assert_eq!(
                ui.quick_key(Key::Down, Mods::empty()),
                glib::Propagation::Stop
            );
            assert!(session.status.text().contains("from disk")); // already last
            assert_eq!(
                ui.quick_key(Key::Up, Mods::empty()),
                glib::Propagation::Stop
            );
            assert!(!session.status.text().contains("from disk"));
            session.field.emit_activate();
            assert!(session.status.text().contains("from disk"));
            session.field.set_text(":6");
            assert!(!session.status.text().contains("from disk"));
            assert_eq!(*ui.state.borrow(), original);
            assert_eq!(ui.front().unwrap(), note);
            let buffer = note.buffer();
            assert!(buffer.can_undo());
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
}
