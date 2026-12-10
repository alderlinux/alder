//! `alder-notifyd`: owns `org.freedesktop.Notifications` on the session bus and draws the toasts
//! as a layer-shell surface.
//!
//! The RFC splits the service and the presenter into two processes so the presenter can be killed
//! without losing the bus name. Today they are one process with the seam kept: [`bus`] only parses
//! and answers, [`toasts`] only draws, and everything in between is
//! `alder_shell_model::notify::Notifications`, which decides. Splitting is moving [`State`] behind
//! Alder's own interface.

mod bus;
mod toasts;

use std::cell::RefCell;
use std::rc::Rc;

use alder_shell_model::notify::{CloseReason, Closed, Millis, NotificationId, Notifications};
use gtk::prelude::*;
use gtk::{gio, glib};
use gtk4 as gtk;

/// Everything the service holds. Single-threaded: the GLib main loop drives the bus, the timer and
/// the UI, so there are no locks.
pub(crate) struct State {
    pub model: Notifications,
    pub conn: Option<gio::DBusConnection>,
    pub toasts: Option<toasts::Toasts>,
    timer: Option<glib::SourceId>,
}

pub(crate) type Shared = Rc<RefCell<State>>;

/// Milliseconds on the monotonic clock. The model never reads a clock; this is the only reader.
pub(crate) fn now() -> Millis {
    Millis(u64::try_from(glib::monotonic_time() / 1000).unwrap_or(0))
}

/// Tell the bus a notification closed.
pub(crate) fn emit_closed(state: &State, closed: &[Closed]) {
    let Some(conn) = &state.conn else { return };
    for c in closed {
        let r = conn.emit_signal(
            None,
            bus::PATH,
            bus::IFACE,
            "NotificationClosed",
            Some(&(c.id.get(), c.reason as u32).to_variant()),
        );
        if let Err(e) = r {
            eprintln!("NotificationClosed: {e}");
        }
    }
}

pub(crate) fn emit_action(state: &State, id: NotificationId, key: &str) {
    let Some(conn) = &state.conn else { return };
    let r = conn.emit_signal(
        None,
        bus::PATH,
        bus::IFACE,
        "ActionInvoked",
        Some(&(id.get(), key).to_variant()),
    );
    if let Err(e) = r {
        eprintln!("ActionInvoked: {e}");
    }
}

/// Redraw and re-arm the expiry timer after any change.
pub(crate) fn refresh(shared: &Shared) {
    let mut st = shared.borrow_mut();
    if let Some(id) = st.timer.take() {
        id.remove();
    }
    if let Some(t) = &st.toasts {
        t.render(&st.model, shared);
    }
    if let Some(deadline) = st.model.next_deadline() {
        let wait = deadline.0.saturating_sub(now().0);
        let shared2 = shared.clone();
        st.timer = Some(glib::timeout_add_local_once(
            std::time::Duration::from_millis(wait),
            move || {
                shared2.borrow_mut().timer = None;
                let closed = shared2.borrow_mut().model.tick(now());
                emit_closed(&shared2.borrow(), &closed);
                refresh(&shared2);
            },
        ));
    }
}

/// The user dismissed a toast (the close button, or a click on it).
pub(crate) fn dismiss(shared: &Shared, id: NotificationId) {
    let closed = shared
        .borrow_mut()
        .model
        .close(id, CloseReason::Dismissed, now());
    if let Some(c) = closed {
        emit_closed(&shared.borrow(), &[c]);
    }
    refresh(shared);
}

fn activate(app: &gtk::Application) {
    let shared: Shared = Rc::new(RefCell::new(State {
        model: Notifications::new(),
        conn: None,
        toasts: None,
        timer: None,
    }));
    let blur = alder_ui::blur_enabled();
    alder_ui::install_stylesheet(blur);
    shared.borrow_mut().toasts = Some(toasts::Toasts::new(app, blur));
    bus::own(&shared);
    // The bus callbacks hold `shared` clones; keep one alive with the application.
    let keep = shared.clone();
    app.connect_shutdown(move |_| drop(keep.clone()));
}

fn main() -> glib::ExitCode {
    let app = gtk::Application::builder()
        .application_id("org.alder.Notifyd")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(activate);
    // No window is shown until a toast arrives; keep the process alive.
    let hold = app.hold();
    let code = app.run();
    drop(hold);
    code
}
