//! The kit reports an action id. Neither GTK close-request nor the buttons
//! can remove a session: only a committed model transition can do that.
use super::{Event, Window, adw, glib, gtk};
use libadwaita::prelude::*;

impl Window {
    pub(super) fn sync_question(&mut self) {
        let question = self.state.close_question();
        if self.dialog.as_ref().map(|(id, _)| *id) == question.map(|(id, _)| id) {
            return;
        }
        if let Some((_, dialog)) = self.dialog.take() {
            dialog.force_close();
        }
        let (Some((id, view)), Some(window)) = (question, self.window.upgrade()) else {
            return;
        };
        let send = self.send.clone();
        let child = alder_ui::widgets::confirm(view, move |action| {
            // Child exit and launch failure are queued outside VTE signals.
            // Deliver the button after any such reports already in the queue.
            let answer = Event::CloseAnswered(id, action.clone());
            let send = send.clone();
            glib::idle_add_local_once(move || send(answer));
        });
        // The kit's last row is Cancel, then the destructive action. Never
        // default to a destructive button, even if the kit layout changes.
        let Some(cancel) = child
            .last_child()
            .and_then(|row| row.first_child())
            .and_downcast::<gtk::Button>()
            .filter(|button| !button.has_css_class("danger"))
        else {
            tracing::error!("cannot find Cancel in Terminal confirmation");
            return;
        };
        let dialog = adw::Dialog::builder()
            .title(view.title().as_str())
            .can_close(false)
            .child(&child)
            .default_widget(&cancel)
            .focus_widget(&cancel)
            .build();
        let send = self.send.clone();
        let action = view.cancel().id.clone();
        dialog.connect_close_attempt(move |_| send(Event::CloseAnswered(id, action.clone())));
        dialog.present(Some(&window));
        self.dialog = Some((id, dialog));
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
        let (window, driver) = build(&app, &options).unwrap();
        window.settings().set_gtk_enable_animations(false);
        driver.borrow_mut().show_fixture(&options).unwrap();
        window.present();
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
