//! The Trash page (#785): the band, the list, the footer and the questions. The model
//! (`alder_files_model::trash`) decides what is shown and what Restore does; this binds it.
use std::{cell::RefCell, rc::Rc};

use alder_fileops::{EntryKind, TrashId};
use alder_fileops_gio::GioFs;
use alder_files_model::{
    State,
    trash::{self, Foot, RowView, Setting, TrashPage, TrashView},
};
use alder_ui::widgets;
use alder_view::{ActionId, Tone};
use libadwaita::{
    self as adw, gio, glib,
    gtk::{self},
    prelude::*,
};

use super::{Browser, Source};

fn local_offset() -> alder_domain::UtcOffset {
    glib::DateTime::now_local()
        .ok()
        .and_then(|d| i32::try_from(d.utc_offset().as_minutes()).ok())
        .and_then(alder_domain::UtcOffset::from_minutes)
        .unwrap_or(alder_domain::UtcOffset::UTC)
}

/// What the page needs to know besides the items.
fn setting(state: &State) -> Setting {
    state.trash_setting(crate::jobs::wall(), local_offset())
}

fn name_cell(row: &RowView, size: i32) -> gtk::Widget {
    let cell = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let icon = match row.kind {
        EntryKind::Folder => {
            let image = gtk::Image::from_icon_name("folder");
            image.set_pixel_size(size);
            image
        }
        EntryKind::File | EntryKind::Link => crate::file_art::row(row.name.as_str()),
    };
    icon.set_valign(gtk::Align::Center);
    cell.append(&icon);
    let name = gtk::Label::new(Some(row.name.as_str()));
    name.add_css_class("files-entry-name");
    name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    cell.append(&name);
    if let Some(note) = &row.note {
        let note = gtk::Label::new(Some(note.as_str()));
        note.add_css_class("files-note");
        note.set_ellipsize(gtk::pango::EllipsizeMode::End);
        cell.append(&note);
    }
    cell.update_property(&[gtk::accessible::Property::Label(row.label.as_str())]);
    cell.upcast()
}

fn from_cell(row: &RowView) -> gtk::Widget {
    let cell = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    if let Some(chip) = &row.chip {
        let chip = widgets::chip(chip);
        chip.add_css_class("files-trash-chip");
        cell.append(&chip);
    }
    let label = gtk::Label::new(Some(row.from.as_str()));
    label.add_css_class("files-detail");
    label.set_xalign(0.0);
    label.set_ellipsize(gtk::pango::EllipsizeMode::Start);
    cell.append(&label);
    cell.upcast()
}

fn detail(text: &str) -> gtk::Widget {
    let label = gtk::Label::new(Some(text));
    label.add_css_class("files-detail");
    label.set_xalign(1.0);
    label.upcast()
}

fn factory(make: impl Fn(&RowView) -> gtk::Widget + 'static) -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_bind(move |_, obj| {
        let Some(item) = obj.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let Some(value) = item.item().and_downcast::<glib::BoxedAnyObject>() else {
            return;
        };
        match value.try_borrow::<RowView>() {
            Ok(row) => item.set_child(Some(&make(&row))),
            Err(error) => tracing::error!(%error, "cannot bind a Trash row"),
        }
    });
    factory
}

/// The rows, as a list that selects several. The columns are the mockup's: name with its note,
/// where it was deleted from, when, how big. The model orders them, so the headers do not sort.
fn list(rows: &[RowView], icon: i32) -> (gtk::ColumnView, gtk::MultiSelection) {
    let store = gio::ListStore::new::<glib::BoxedAnyObject>();
    for row in rows {
        store.append(&glib::BoxedAnyObject::new(row.clone()));
    }
    let selection = gtk::MultiSelection::new(Some(store));
    for (pos, row) in rows.iter().enumerate() {
        if row.selected
            && let Ok(pos) = u32::try_from(pos)
        {
            selection.select_item(pos, false);
        }
    }
    let view = gtk::ColumnView::new(Some(selection.clone()));
    view.add_css_class("files-list");
    view.add_css_class("files-trash-list");
    view.update_property(&[gtk::accessible::Property::Label("Items in the Trash")]);
    let columns: [(&str, bool, gtk::SignalListItemFactory); 4] = [
        ("NAME", true, factory(move |r| name_cell(r, icon))),
        ("DELETED FROM", false, factory(from_cell)),
        (
            "DELETED",
            false,
            factory(|r| detail(&r.deleted.to_string())),
        ),
        ("SIZE", false, factory(|r| detail(&r.size.to_string()))),
    ];
    for (title, expand, make) in columns {
        let column = gtk::ColumnViewColumn::new(Some(title), Some(make));
        column.set_expand(expand);
        view.append_column(&column);
    }
    crate::list::align_column_headers(&view, &[0.0, 0.0, 1.0, 1.0]);
    (view, selection)
}

/// What the footer shows and which buttons are on offer, rewritten in place when the selection
/// changes (the list is not rebuilt under the person's pointer).
struct Foots {
    lead: gtk::Label,
    size: gtk::Label,
    dot: gtk::Label,
    sentence: gtk::Label,
    buttons: gtk::Box,
}

impl Foots {
    fn show(&self, foot: &Foot, has_selection: bool) {
        self.lead.set_label(foot.lead.as_str());
        self.size.set_label(&format!(", {}", foot.size.as_str()));
        let said = foot.sentence.as_ref().map_or("", |s| s.as_str());
        self.sentence.set_label(said);
        self.dot.set_visible(!said.is_empty());
        self.buttons.set_visible(has_selection);
    }
}

impl Browser {
    /// Opens the Trash page: read the items through the port, then show them.
    pub fn open_trash(self: &Rc<Self>) {
        self.reload_trash(|_| ());
    }

    fn load_failed(self: &Rc<Self>, reason: &str) {
        self.toast(&format!("Cannot read the Trash: {reason}."), Tone::Danger);
    }

    pub(super) fn reload_trash(self: &Rc<Self>, then: impl FnOnce(&Rc<Self>) + 'static) {
        match &self.source {
            #[cfg(feature = "fixture")]
            Source::Sample { .. } => match alder_files_model::fixtures::trash() {
                Ok((_, _, page)) => {
                    self.trash.replace(Some(page));
                    self.update(None);
                    then(self);
                }
                Err(error) => self.load_failed(&error.to_string()),
            },
            Source::Live(_) => {
                let setting = setting(&self.state.borrow());
                let weak = Rc::downgrade(self);
                alder_ui::tasks::spawn_local(async move {
                    let loaded = alder_ui::tasks::spawn_blocking(move || {
                        TrashPage::load(&GioFs::new(), setting).map_err(|e| e.to_string())
                    })
                    .await;
                    let Some(this) = weak.upgrade() else { return };
                    match loaded {
                        Ok(Ok(page)) => {
                            this.trash.replace(Some(page));
                            this.update(None);
                            then(&this);
                        }
                        Ok(Err(reason)) => this.load_failed(&reason),
                        Err(_) => this.load_failed("the read was interrupted"),
                    }
                });
            }
        }
    }

    /// Whether the Trash page is what the window shows.
    pub fn in_trash(&self) -> bool {
        self.trash.borrow().is_some()
    }

    /// Draws the page in the window's frame, with the same sidebar and header.
    pub(super) fn render_trash(
        self: &Rc<Self>,
        window: &adw::ApplicationWindow,
        controls: &Rc<alder_files_model::controls::Controls>,
    ) -> Result<(), String> {
        let page = self.trash.borrow().clone().ok_or("no Trash page")?;
        let view = page.view().map_err(|e| e.to_string())?;
        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let this = self.clone();
        let band = widgets::banner(&view.band, move |id| {
            if id.as_str() == trash::EMPTY {
                let ask = this.trash.borrow().as_ref().and_then(TrashPage::ask_empty);
                if let Some(ask) = ask {
                    this.ask_purge(ask);
                }
            }
        });
        band.add_css_class("files-trash-band");
        // The icon square asks to grow; the list is what takes the room.
        band.set_vexpand(false);
        content.append(&band);

        let (listing, selection) = list(&view.rows, self.icons.list);
        let scroll = gtk::ScrolledWindow::builder()
            .vexpand(true)
            .child(&listing)
            .build();
        if page.is_empty() {
            let empty = alder_view::EmptyState {
                icon: alder_view::IconName::new("trash-2").map_err(|e| e.to_string())?,
                title: alder_view::Text::new("The Trash is empty"),
                body: Some(alder_view::Text::new(
                    "What you delete waits here for 30 days before it goes for good.",
                )),
                actions: Vec::new(),
            };
            let empty = widgets::empty_state(&empty, |_| {});
            empty.set_vexpand(true);
            content.append(&empty);
        } else {
            content.append(&scroll);
        }
        content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let (foot, foots) = self.trash_foot(&view);
        content.append(&foot);

        let shown = foots.clone();
        let this = self.clone();
        let source = listing.downgrade();
        selection.connect_selection_changed(move |selection, _, _| {
            if source.upgrade().is_none_or(|w| !w.is_mapped()) {
                return;
            }
            let ids: Vec<TrashId> = {
                let mut state = this.trash.borrow_mut();
                let Some(page) = state.as_mut() else { return };
                let chosen = (0..selection.n_items())
                    .filter(|i| selection.is_selected(*i))
                    .filter_map(|i| page.items().get(usize::try_from(i).ok()?).map(|t| t.id))
                    .collect::<Vec<_>>();
                page.select(chosen.iter().copied());
                chosen
            };
            let again = this.trash.borrow().as_ref().and_then(|p| p.view().ok());
            if let Some(again) = again {
                shown.show(&again.foot, !ids.is_empty());
            }
        });

        let side = self.sidebar(controls);
        let header = self.header(controls);
        let frame = widgets::app_window(Some(&side), &header, content.upcast_ref());
        frame.add_css_class("files");
        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&frame));
        window.set_content(Some(&overlay));
        self.viewport.take();
        listing.grab_focus();
        let shown = self.shown.borrow().clone();
        if let Some(message) = shown {
            self.show_toast(&message);
        }
        self.sync_jobs();
        Ok(())
    }

    fn trash_foot(self: &Rc<Self>, view: &TrashView) -> (gtk::Box, Rc<Foots>) {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        row.add_css_class("files-foot");
        let lead = gtk::Label::new(None);
        lead.add_css_class("files-trash-lead");
        let size = gtk::Label::new(None);
        let dot = gtk::Label::new(Some("·"));
        dot.add_css_class("files-trash-dot");
        let sentence = gtk::Label::new(None);
        sentence.set_ellipsize(gtk::pango::EllipsizeMode::End);
        sentence.set_xalign(0.0);
        sentence.set_hexpand(true);
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        buttons.add_css_class("files-trash-buttons");
        let this = self.clone();
        let act: Rc<dyn Fn(&ActionId)> = Rc::new(move |id| match id.as_str() {
            trash::RESTORE => this.restore_selected(),
            trash::PURGE => {
                let ask = this.trash.borrow().as_ref().and_then(TrashPage::ask_purge);
                if let Some(ask) = ask {
                    this.ask_purge(ask);
                }
            }
            _ => (),
        });
        buttons.append(&widgets::button(&view.restore, true, &act));
        buttons.append(&widgets::button(&view.purge, true, &act));
        for w in [&lead, &size, &dot] {
            row.append(w);
        }
        row.append(&sentence);
        row.append(&buttons);
        let foots = Rc::new(Foots {
            lead,
            size,
            dot,
            sentence,
            buttons,
        });
        foots.show(&view.foot, view.has_selection);
        (row, foots)
    }

    /// "This cannot be undone": the only way anything leaves the Trash for good.
    pub(super) fn ask_purge(self: &Rc<Self>, ask: trash::PurgeAsk) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let Ok(view) = ask.view() else { return };
        let slot = Rc::new(RefCell::new(Some(ask)));
        let this = self.clone();
        alder_ui::dialogs::present_confirm(&window, &view, move |pressed| {
            let ask = slot.borrow_mut().take();
            if let Some(ask) = ask
                && let Some(purge) = ask.answer(pressed)
            {
                this.purge(purge);
            }
        });
    }

    fn purge(self: &Rc<Self>, purge: trash::Purge) {
        if matches!(self.source, Source::Live(_)) {
            let weak = Rc::downgrade(self);
            alder_ui::tasks::spawn_local(async move {
                let done =
                    alder_ui::tasks::spawn_blocking(move || purge.run(&mut GioFs::new())).await;
                let Some(this) = weak.upgrade() else { return };
                let (words, tone) = done.map_or_else(
                    |_| ("The delete was interrupted.".to_owned(), Tone::Danger),
                    |done| done.toast(),
                );
                this.toast(&words, tone);
                this.reload_trash(|_| ());
            });
        } else {
            self.toast("Sample items cannot be deleted.", Tone::Neutral);
        }
    }

    /// Restore (primary): what can go back does; what has no folder asks where.
    pub fn restore_selected(self: &Rc<Self>) {
        let Some(page) = self.trash.borrow().clone() else {
            return;
        };
        let ids = page.selection();
        if ids.is_empty() {
            return;
        }
        if !matches!(self.source, Source::Live(_)) {
            self.toast("Sample items cannot be restored.", Tone::Neutral);
            return;
        }
        let weak = Rc::downgrade(self);
        alder_ui::tasks::spawn_local(async move {
            let done =
                alder_ui::tasks::spawn_blocking(move || page.restore(&mut GioFs::new(), &ids))
                    .await;
            let Some(this) = weak.upgrade() else { return };
            let Ok(report) = done else {
                this.toast("The restore was interrupted.", Tone::Danger);
                return;
            };
            let words_and_tone = report.toast();
            let custom = report
                .failed
                .is_empty()
                .then(|| words_and_tone.as_ref().map(|(words, _)| words.clone()))
                .flatten();
            let undo_toast = this
                .host
                .jobs()
                .record_restore(&report.recorded, custom, crate::jobs::wall())
                .ok()
                .flatten();
            if report.failed.is_empty()
                && let Some(toast) = undo_toast
            {
                this.show_toast(&toast);
            } else if let Some((words, tone)) = words_and_tone {
                this.toast(&words, tone);
            }
            this.sync_jobs();
            let ask = report.ask;
            this.reload_trash(move |this| this.ask_where(ask));
        });
    }

    /// "Where to put it": the item's folder is gone, so the person picks one.
    fn ask_where(self: &Rc<Self>, mut queue: Vec<(TrashId, String)>) {
        if queue.is_empty() {
            return;
        }
        let (id, name) = queue.remove(0);
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let dialog = gtk::FileDialog::new();
        dialog.set_title(&format!("Where should “{name}” go?"));
        dialog.set_accept_label(Some("Restore here"));
        let this = self.clone();
        dialog.select_folder(Some(&window), None::<&gio::Cancellable>, move |chosen| {
            // Cancelled: the item stays in the Trash, and so do the rest of the questions.
            let Some(folder) = chosen
                .ok()
                .and_then(|f| f.path())
                .and_then(|p| alder_fileops_gio::convert::path_of(&p))
            else {
                return;
            };
            let Some(page) = this.trash.borrow().clone() else {
                return;
            };
            let weak = Rc::downgrade(&this);
            alder_ui::tasks::spawn_local(async move {
                let done = alder_ui::tasks::spawn_blocking(move || {
                    page.restore_into_recorded(&mut GioFs::new(), id, &folder)
                        .map_err(|e| e.to_string())
                })
                .await;
                let Some(this) = weak.upgrade() else { return };
                match done {
                    Ok(Ok(item)) => {
                        let text = format!("Restored “{name}” to {}", item.shown);
                        let undo_toast = item.recorded.and_then(|entry| {
                            this.host
                                .jobs()
                                .record_restore(&[entry], Some(text.clone()), crate::jobs::wall())
                                .ok()
                                .flatten()
                        });
                        if let Some(toast) = undo_toast {
                            this.show_toast(&toast);
                        } else {
                            this.toast(&text, Tone::Neutral);
                        }
                        this.sync_jobs();
                    }
                    Ok(Err(reason)) => this.toast(
                        &format!("Could not restore “{name}”: {reason}."),
                        Tone::Danger,
                    ),
                    Err(_) => this.toast("The restore was interrupted.", Tone::Danger),
                }
                this.reload_trash(move |this| this.ask_where(queue));
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{jobs::Host, live::Live};
    use alder_fileops::{FsError, Path, Trash};
    use alder_files_model::{self as model, Event, trash::ACTION_PURGE};
    use std::time::{Duration, Instant};

    fn pump_until(what: &str, done: impl Fn() -> bool) -> Result<(), String> {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !done() {
            if Instant::now() > deadline {
                return Err(format!("timed out waiting for {what}"));
            }
            glib::MainContext::default().iteration(false);
            std::thread::sleep(Duration::from_millis(5));
        }
        Ok(())
    }

    /// The real Trash of a temporary home through the GIO adapter: the page lists it, Restore puts
    /// back what has a folder and keeps what has none, Delete permanently and Empty Trash remove
    /// for good. Run it with `HOME` and `XDG_DATA_HOME` pointing at temporary folders.
    #[test]
    #[ignore = "requires a disposable GTK display and a temporary HOME and XDG_DATA_HOME"]
    fn the_page_restores_and_purges_the_real_trash() -> Result<(), Box<dyn std::error::Error>> {
        let data = std::env::var("XDG_DATA_HOME")?;
        assert!(
            data.contains("alder-trash-test"),
            "refusing to touch {data}"
        );
        let home_dir = std::path::PathBuf::from(std::env::var("HOME")?);
        assert!(home_dir.to_string_lossy().contains("alder-trash-test"));
        adw::init()?;
        let home = alder_fileops_gio::convert::path_of(&home_dir).ok_or("home")?;
        for dir in ["Documents", "Projects", "Scratch"] {
            std::fs::create_dir_all(home_dir.join(dir))?;
        }
        let items = [
            ("Documents", "a.txt"),
            ("Projects", "b.txt"),
            ("Scratch", "c.txt"),
            ("Documents", "d.txt"),
        ];
        let mut fs = GioFs::new();
        for (dir, name) in items {
            std::fs::write(home_dir.join(dir).join(name), name)?;
            fs.trash(
                &home
                    .join(&alder_fileops::Name::new(dir)?)
                    .join(&alder_fileops::Name::new(name)?),
            )?;
        }
        std::fs::remove_dir(home_dir.join("Scratch"))?;
        assert_eq!(fs.count()?, 4);

        let window = adw::ApplicationWindow::builder().build();
        let live = Live::new(home.clone());
        let state = model::step(State::default(), Event::PlacesChanged(live.places())).0;
        let state = model::step(state, Event::NewTab(home.clone())).0;
        let browser = Browser::new(
            window.downgrade(),
            state,
            Source::Live(live),
            crate::style::Style::load()?.icons,
            Host::new(&adw::Application::builder().build()),
        );
        browser.open_trash();
        pump_until("the page", || browser.in_trash())?;
        window.present();
        let page = browser.trash.borrow().clone().ok_or("no page")?;
        let view = page.view()?;
        assert_eq!(view.rows.len(), 4);
        assert!(
            view.band
                .detail
                .as_ref()
                .is_some_and(|d| d.as_str().starts_with("4 items"))
        );
        let id_of = |name: &str| {
            page.items()
                .iter()
                .find(|i| i.original.name().is_some_and(|n| n.as_str() == name))
                .map(|i| i.id)
                .ok_or(format!("no {name}"))
        };
        let from = |name: &str| {
            view.rows
                .iter()
                .find(|r| r.name.as_str() == name)
                .map(|r| r.from.as_str().to_owned())
        };
        assert_eq!(from("b.txt").as_deref(), Some("~/Projects"));

        // Restore a and b, and c whose folder is gone: a and b go back, c waits for an answer.
        let now = [id_of("a.txt")?, id_of("b.txt")?];
        browser
            .trash
            .borrow_mut()
            .as_mut()
            .ok_or("page")?
            .select(now);
        browser.restore_selected();
        pump_until("a and b on disk", || {
            home_dir.join("Documents/a.txt").exists() && home_dir.join("Projects/b.txt").exists()
        })?;
        assert_eq!(
            std::fs::read_to_string(home_dir.join("Documents/a.txt"))?,
            "a.txt"
        );
        pump_until("the page to reload", || {
            browser
                .trash
                .borrow()
                .as_ref()
                .is_some_and(|p| p.len() == 2)
        })?;
        let page = browser.trash.borrow().clone().ok_or("no page")?;
        assert!(
            page.view()?
                .band
                .detail
                .as_ref()
                .is_some_and(|d| d.as_str().starts_with("2 items")),
        );

        // Delete permanently: nothing happens until the dialog's confirm answers.
        let c = page
            .items()
            .iter()
            .find(|i| i.original.name().is_some_and(|n| n.as_str() == "c.txt"))
            .map(|i| i.id)
            .ok_or("no c")?;
        browser
            .trash
            .borrow_mut()
            .as_mut()
            .ok_or("page")?
            .select([c]);
        let ask = browser
            .trash
            .borrow()
            .as_ref()
            .and_then(TrashPage::ask_purge)
            .ok_or("ask")?;
        assert_eq!(GioFs::new().count()?, 2, "asking deletes nothing");
        let purge = ask
            .answer(&ActionId::new(ACTION_PURGE)?)
            .ok_or("a delete")?;
        browser.purge(purge);
        pump_until("c to go", || GioFs::new().count().is_ok_and(|n| n == 1))?;

        // Empty Trash.
        pump_until("the page", || {
            browser
                .trash
                .borrow()
                .as_ref()
                .is_some_and(|p| p.len() == 1)
        })?;
        let ask = browser
            .trash
            .borrow()
            .as_ref()
            .and_then(TrashPage::ask_empty)
            .ok_or("ask")?;
        let purge = ask
            .answer(&ActionId::new(trash::ACTION_EMPTY)?)
            .ok_or("a delete")?;
        browser.purge(purge);
        pump_until("the Trash to be empty", || {
            GioFs::new().count().is_ok_and(|n| n == 0)
        })?;
        pump_until("the empty page", || {
            browser
                .trash
                .borrow()
                .as_ref()
                .is_some_and(TrashPage::is_empty)
        })?;
        browser.render(&window, None)?;

        // Anywhere else leaves the page.
        browser.dispatch(Event::GoTo(home));
        assert!(!browser.in_trash());
        assert_eq!(
            GioFs::new().restore(TrashId::new(u64::MAX)),
            Err(FsError::NotInTrash(TrashId::new(u64::MAX)))
        );
        let _ = Path::root();
        window.close();
        Ok(())
    }
}
