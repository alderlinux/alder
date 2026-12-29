//! The kit reports an action id. Neither GTK close-request nor the buttons
//! can remove a session: only a committed model transition can do that.
use super::{Event, Window, glib, gtk};
use libadwaita::prelude::*;

impl Window {
    pub(super) fn sync_question(&mut self) {
        let question = self.state.close_question();
        if self.dialog.as_ref().map(|(id, _)| *id) == question.map(|(id, _)| id) {
            return;
        }
        let dismissed = self.dialog.take().map(|(_, dialog)| dialog.force_close());
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let Some((id, view)) = question else {
            // The dialog is gone: Cancel, Escape or an answered question. Once it has
            // handed focus back (after this call), whatever opened it (the header
            // Close button) would keep it and typing would not reach the shell.
            if dismissed.is_some()
                && let Some(target) = self.focus_target()
            {
                let header = self.header.handle.clone();
                let weak = window.downgrade();
                glib::idle_add_local_once(move || {
                    let held = weak
                        .upgrade()
                        .and_then(|w| gtk::prelude::GtkWindowExt::focus(&w));
                    if held.is_none_or(|w| w == header || w.is_ancestor(&header)) {
                        target.grab_focus();
                    }
                });
            }
            return;
        };
        let send = self.send.clone();
        let dialog = alder_ui::dialogs::present_confirm(&window, view, move |action| {
            // Child exit and launch failure are queued outside VTE signals.
            // Deliver the button after any such reports already in the queue.
            let answer = Event::CloseAnswered(id, action.clone());
            let send = send.clone();
            glib::idle_add_local_once(move || send(answer));
        });
        self.dialog = Some((id, dialog));
    }

    pub(super) fn sync_start_question(&mut self) {
        let question = self.state.start_question();
        if self.start_dialog.as_ref().map(|(id, _)| *id) == question.map(|(id, _)| id) {
            return;
        }
        let dismissed = self
            .start_dialog
            .take()
            .map(|(_, dialog)| dialog.force_close());
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let Some((id, view)) = question else {
            if dismissed.is_some()
                && let Some(target) = self.focus_target()
            {
                let header = self.header.handle.clone();
                let weak = window.downgrade();
                glib::idle_add_local_once(move || {
                    let held = weak
                        .upgrade()
                        .and_then(|w| gtk::prelude::GtkWindowExt::focus(&w));
                    if held.is_none_or(|w| w == header || w.is_ancestor(&header)) {
                        target.grab_focus();
                    }
                });
            }
            return;
        };
        let send = self.send.clone();
        let dialog = alder_ui::dialogs::present_confirm(&window, view, move |action| {
            let answer = Event::StartAnswered(id, action.clone());
            let send = send.clone();
            glib::idle_add_local_once(move || send(answer));
        });
        self.start_dialog = Some((id, dialog));
    }
}

#[cfg(all(test, feature = "fixture"))]
mod tests {
    use super::super::*;
    use libadwaita::gio;
    use std::os::unix::process::ExitStatusExt;

    // Run alone with a private display and bus. No PTY, Groves or live session.
    #[test]
    fn close_requests_wait_for_the_dialog_and_cancel_pending_lookup() {
        if std::env::var("ALDER_TEST_TERMINAL_CLOSE").as_deref() != Ok("1") {
            return;
        }
        adw::init().unwrap();
        let app = adw::Application::builder()
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.register(gio::Cancellable::NONE).unwrap();
        let options = crate::parse(&["--fixture".into(), "close-running".into()]).unwrap();
        let (window, driver) = build(&app, &options, false).unwrap();
        window.settings().set_gtk_enable_animations(false);
        driver.borrow_mut().show_fixture(&options).unwrap();
        window.present();
        // A click on the header's Close button leaves focus there while the dialog asks.
        fn find(widget: &gtk::Widget) -> Option<gtk::Button> {
            if let Some(button) = widget.downcast_ref::<gtk::Button>()
                && button.tooltip_text().as_deref() == Some("Close window")
            {
                return Some(button.clone());
            }
            let mut child = widget.first_child();
            while let Some(next) = child {
                if let Some(found) = find(&next) {
                    return Some(found);
                }
                child = next.next_sibling();
            }
            None
        }
        let header_close = find(window.upcast_ref()).expect("header Close button");
        header_close.grab_focus();
        assert_eq!(RootExt::focus(&window), Some(header_close.clone().upcast()));
        let drain = || {
            let context = glib::MainContext::default();
            while context.iteration(false) {}
        };
        drain();
        driver.borrow_mut().start_opening(
            model::Placement::Tab,
            groves::Task::new(std::future::pending()),
        );
        window.close();
        drain();
        assert!(window.is_visible());
        assert!(driver.borrow().opening.is_none());
        let dialog = window.visible_dialog().unwrap();
        // The dialog hands focus back to whatever opened it when it closes, as an active window does.
        let opener = header_close.clone();
        dialog.connect_closed(move |_| {
            opener.grab_focus();
        });
        let cancel = dialog
            .default_widget()
            .unwrap()
            .downcast::<gtk::Button>()
            .unwrap();
        assert!(!cancel.has_css_class("danger"));
        assert_eq!(dialog.focus(), dialog.default_widget());
        let close = |dialog: &adw::Dialog| {
            dialog
                .child()
                .unwrap()
                .last_child()
                .unwrap()
                .last_child()
                .unwrap()
                .downcast::<gtk::Button>()
                .unwrap()
        };
        let stale = close(&dialog);
        assert!(stale.has_css_class("danger"));
        cancel.emit_clicked();
        drain();
        assert!(window.visible_dialog().is_none());
        assert_eq!(driver.borrow().sessions.len(), 5);
        assert_eq!(RootExt::focus(&window), driver.borrow().focus_target());

        window.close();
        drain();
        // A dismissal (e.g. Escape) is also Cancel.
        window.visible_dialog().unwrap().close();
        drain();
        assert!(driver.borrow().state.close_question().is_none());
        window.close();
        drain();
        stale.emit_clicked();
        drain();
        let dialog = window.visible_dialog().unwrap();
        assert_eq!(driver.borrow().sessions.len(), 5);
        // The exit signal arrived first, but hasn't advanced the model yet.
        let pane = driver.borrow().state.focused().unwrap();
        let exited = Report::Exited(std::process::ExitStatus::from_raw(0));
        listener(Rc::downgrade(&driver), pane)(exited);
        close(&dialog).emit_clicked();
        drain();
        assert!(window.visible_dialog().is_none());
        assert_eq!(driver.borrow().sessions.len(), 4);
        assert!(window.is_visible());
        window.close();
        drain();
        close(&window.visible_dialog().unwrap()).emit_clicked();
        drain();
        assert!(!window.is_visible());
        assert!(driver.borrow().state.focused().is_none());
    }
}
