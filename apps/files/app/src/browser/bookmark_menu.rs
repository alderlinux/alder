//! Bookmarks in the window (#1236): following GTK's file, Ctrl+D, and a bookmark's own menu
//! (open in a new tab, rename, move up or down, remove). The lines and the rules for editing
//! them are the model's; the file is [`crate::bookmarks`].
use super::*;
use alder_files_model::bookmarks::{Bookmark, BookmarkFile};
use alder_view::RowId;

impl Browser {
    /// Shows the file's bookmarks now, and again whenever it changes or the window is brought
    /// forward (a bookmark's folder may have been plugged in, or another program may have
    /// created the file's folder, which no monitor can see).
    pub(super) fn follow_bookmarks(self: &Rc<Self>) {
        if self.source.live().is_none() {
            return;
        }
        self.reload_bookmarks();
        let weak = Rc::downgrade(self);
        if let Some(window) = self.window.upgrade() {
            let again = weak.clone();
            window.connect_is_active_notify(move |window| {
                if window.is_active()
                    && let Some(this) = again.upgrade()
                {
                    this.reload_bookmarks();
                }
            });
        }
        let file = adw::gio::File::for_path(crate::bookmarks::file());
        match file.monitor_file(
            adw::gio::FileMonitorFlags::NONE,
            adw::gio::Cancellable::NONE,
        ) {
            Ok(monitor) => {
                monitor.connect_changed(move |_, _, _, _| {
                    if let Some(this) = weak.upgrade() {
                        this.reload_bookmarks();
                    }
                });
                self.bookmark_watch.replace(Some(monitor));
            }
            Err(error) => tracing::warn!(%error, "cannot watch the bookmarks file"),
        }
    }

    /// Reads the file and looks at each folder off the main thread; only the newest answer
    /// is used, and an unchanged list redraws nothing.
    pub(super) fn reload_bookmarks(self: &Rc<Self>) {
        let ticket = self.bookmark_ticket.get().wrapping_add(1);
        self.bookmark_ticket.set(ticket);
        let weak = Rc::downgrade(self);
        alder_ui::tasks::spawn_local(async move {
            let Ok(list) = alder_ui::tasks::spawn_blocking(crate::bookmarks::load).await else {
                return;
            };
            let Some(this) = weak.upgrade() else { return };
            if this.bookmark_ticket.get() != ticket
                || this.state.borrow().bookmarks() == list.as_slice()
            {
                return;
            }
            this.dispatch(Event::BookmarksChanged(list));
            if this.state.borrow().current().is_some() {
                this.update(this.anchor());
            }
        });
    }

    fn edit_bookmarks(self: &Rc<Self>, edit: impl FnOnce(&mut BookmarkFile) -> bool) {
        if self.source.live().is_none() {
            self.toast("Sample files cannot be changed.", Tone::Neutral);
            return;
        }
        match crate::bookmarks::change(edit) {
            Ok(_) => self.reload_bookmarks(),
            Err(error) => {
                tracing::warn!(%error, "cannot write the bookmarks file");
                self.toast("Bookmarks could not be saved.", Tone::Danger);
            }
        }
    }

    /// Whether the folder in view is bookmarked.
    pub(super) fn bookmarked_here(&self) -> bool {
        let state = self.state.borrow();
        state
            .current()
            .is_some_and(|here| state.bookmarks().iter().any(|b| &b.path == here))
    }

    /// Ctrl+D and the folder menu: bookmark the folder in view, or take its bookmark away.
    pub(super) fn toggle_bookmark(self: &Rc<Self>) {
        let Some(here) = self.state.borrow().current().cloned() else {
            return;
        };
        if self.in_trash() {
            return;
        }
        let name = here
            .name()
            .map_or_else(|| "File System".to_owned(), ToString::to_string);
        if self.bookmarked_here() {
            self.edit_bookmarks(|file| file.remove_path(&here));
            self.toast(&format!("Removed “{name}” from Bookmarks."), Tone::Neutral);
        } else {
            self.edit_bookmarks(|file| file.add(&here));
            self.toast(&format!("Added “{name}” to Bookmarks."), Tone::Ok);
        }
    }

    /// A bookmark row's context menu. False for any other row.
    pub(super) fn bookmark_menu(self: &Rc<Self>, row: &RowId, anchor: &gtk::Widget) -> bool {
        let Some(index) = row
            .as_str()
            .strip_prefix("bm-")
            .and_then(|n| n.parse::<usize>().ok())
        else {
            return false;
        };
        let (mark, count) = {
            let state = self.state.borrow();
            let Some(mark) = state.bookmarks().get(index).cloned() else {
                return false;
            };
            (mark, state.bookmarks().len())
        };
        let popover = gtk::Popover::new();
        popover.set_parent(anchor);
        popover.set_has_arrow(false);
        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        type Act = Box<dyn Fn(&Rc<Browser>)>;
        let (a, b, d) = (mark.clone(), mark.clone(), mark.clone());
        let items: Vec<(&str, bool, Act)> = vec![
            (
                "Open in New Tab",
                !mark.missing,
                Box::new(move |this| this.dispatch(Event::NewTab(a.path.clone()))),
            ),
            (
                "Rename…",
                true,
                Box::new(move |this| this.ask_bookmark_name(b.clone())),
            ),
            (
                "Move Up",
                index > 0,
                Box::new({
                    let uri = mark.uri.clone();
                    move |this| this.edit_bookmarks(|f| f.move_by(&uri, true))
                }),
            ),
            (
                "Move Down",
                index.saturating_add(1) < count,
                Box::new({
                    let uri = mark.uri.clone();
                    move |this| this.edit_bookmarks(|f| f.move_by(&uri, false))
                }),
            ),
            (
                "Remove from Bookmarks",
                true,
                Box::new(move |this| {
                    this.edit_bookmarks(|f| f.remove(&d.uri));
                }),
            ),
        ];
        let mut first: Option<gtk::Button> = None;
        for (text, enabled, act) in items {
            let item = gtk::Button::with_label(text);
            item.set_has_frame(false);
            item.set_sensitive(enabled);
            if let Some(label) = item.child().and_downcast::<gtk::Label>() {
                label.set_xalign(0.0);
            }
            let (this, popover) = (self.clone(), popover.clone());
            item.connect_clicked(move |_| {
                popover.popdown();
                act(&this);
            });
            if enabled && first.is_none() {
                first = Some(item.clone());
            }
            column.append(&item);
        }
        popover.set_child(Some(&column));
        popover.connect_closed(|p| {
            let p = p.clone();
            glib::idle_add_local_once(move || p.unparent());
        });
        popover.popup();
        // Open on the first thing that is safe, never on Remove.
        if let Some(first) = first {
            glib::idle_add_local_once(move || {
                first.grab_focus();
            });
        }
        true
    }

    fn ask_bookmark_name(self: &Rc<Self>, mark: Bookmark) {
        let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
        body.add_css_class("alder-db");
        let entry = gtk::Entry::new();
        entry.set_text(&mark.title);
        entry.set_placeholder_text(Some(
            mark.path
                .name()
                .map_or("File System", alder_fileops::Name::as_str),
        ));
        entry.select_region(0, -1);
        body.append(&entry);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        row.add_css_class("alder-da");
        row.set_halign(gtk::Align::End);
        let shown: Rc<RefCell<Option<adw::Dialog>>> = Rc::default();
        let (this, closer, typed) = (self.clone(), shown.clone(), entry.clone());
        let uri = mark.uri.clone();
        let own = mark.path.name().map(ToString::to_string);
        let finish: Rc<dyn Fn(&alder_view::ActionId)> = Rc::new(move |pressed| {
            let dialog = closer.borrow_mut().take();
            if let Some(dialog) = dialog {
                dialog.force_close();
            }
            if pressed.as_str() == "bookmark-rename-ok" {
                // The folder's own name is no name: the line goes back to a bare URI.
                let text = typed.text();
                let own = own.as_deref().unwrap_or_default();
                let text = if text.trim() == own {
                    String::new()
                } else {
                    text.to_string()
                };
                this.edit_bookmarks(|f| f.rename(&uri, &text));
            }
        });
        let ok = finish.clone();
        entry.connect_activate(move |_| {
            if let Ok(id) = alder_view::ActionId::new("bookmark-rename-ok") {
                ok(&id);
            }
        });
        for (id, text, label, emphasis) in [
            (
                "bookmark-rename-cancel",
                "Cancel",
                "Cancel the rename",
                alder_view::Emphasis::Plain,
            ),
            (
                "bookmark-rename-ok",
                "Rename",
                "Rename the bookmark",
                alder_view::Emphasis::Primary,
            ),
        ] {
            let (Ok(id), Ok(label)) =
                (alder_view::ActionId::new(id), alder_view::Label::new(label))
            else {
                continue;
            };
            let mut action = alder_view::Action::new(id, Text::new(text), label);
            action.emphasis = emphasis;
            row.append(&widgets::button(&action, false, &finish));
        }
        body.append(&row);
        *shown.borrow_mut() = self.dialog(&format!("Rename “{}”", mark.title), body.upcast_ref());
        entry.grab_focus();
    }
}
