//! `alder-notifyd`: owns `org.freedesktop.Notifications` on the session bus and draws the toasts
//! as a layer-shell surface.
//!
//! The RFC splits the service and the presenter into two processes so the presenter can be killed
//! without losing the bus name. Today they are one process with the seam kept: [`bus`] only parses
//! and answers, [`toasts`] only draws, and everything in between is
//! `alder_shell_model::notify::Notifications`, which decides. Splitting is moving [`State`] behind
//! Alder's own interface.

mod bus;
mod centre;
mod store;
mod toasts;

use std::cell::RefCell;
use std::collections::HashMap;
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
    pub centre: Option<Rc<centre::Centre>>,
    /// Wall-clock second each notification arrived (the model has only a monotonic clock).
    pub times: HashMap<u32, i64>,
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
            tracing::warn!(error = %e, "could not emit NotificationClosed");
        }
    }
}

/// Seconds since the epoch: what the centre's ages and the saved history are measured in.
pub(crate) fn wall_secs() -> i64 {
    glib::real_time() / 1_000_000
}

fn emit_reply(state: &State, id: NotificationId, text: &str) {
    let Some(conn) = &state.conn else { return };
    let r = conn.emit_signal(
        None,
        bus::PATH,
        bus::IFACE,
        "NotificationReplied",
        Some(&(id.get(), text).to_variant()),
    );
    if let Err(e) = r {
        tracing::warn!(error = %e, "could not emit NotificationReplied");
    }
}

/// The user cleared everything in the centre.
pub(crate) fn clear_all(shared: &Shared) {
    let closed = shared.borrow_mut().model.clear_all(now());
    emit_closed(&shared.borrow(), &closed);
    refresh(shared);
}

fn emit_action(state: &State, id: NotificationId, key: &str) {
    let Some(conn) = &state.conn else { return };
    let r = conn.emit_signal(
        None,
        bus::PATH,
        bus::IFACE,
        "ActionInvoked",
        Some(&(id.get(), key).to_variant()),
    );
    if let Err(e) = r {
        tracing::warn!(error = %e, "could not emit ActionInvoked");
    }
}

/// Redraw and re-arm the expiry timer after any change.
///
/// No borrow of the state is held while widgets change (#1452): GTK calls our handlers from
/// inside those changes (a card removed from under the pointer says the pointer left it), and they
/// borrow the state. So the widgets are drawn from a copy.
pub(crate) fn refresh(shared: &Shared) {
    let (model, times, toasts, centre) = {
        let mut st = shared.borrow_mut();
        let State { model, times, .. } = &mut *st;
        times.retain(|id, _| NotificationId::new(*id).is_some_and(|id| model.get(id).is_some()));
        (
            st.model.clone(),
            st.times.clone(),
            st.toasts.clone(),
            st.centre.clone(),
        )
    };
    if let Some(t) = toasts {
        t.render(&model, shared);
    }
    if let Some(c) = centre {
        c.update(&model, &times, shared);
    }
    {
        let st = shared.borrow();
        store::save(&st.model, &st.times);
    }
    rearm(shared);
}

/// Set the timer for the next toast to expire. Draws nothing.
pub(crate) fn rearm(shared: &Shared) {
    let mut st = shared.borrow_mut();
    if let Some(id) = st.timer.take() {
        id.remove();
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

/// What the user did with a notification.
#[derive(Clone, Copy)]
pub(crate) enum Answer<'a> {
    Invoke(&'a str),
    Reply(&'a str),
    Dismiss,
}

/// One click on a notification: it is gone, and its app is told. Only the click that closes it
/// tells the app, so a second click on a card not yet redrawn says nothing.
pub(crate) fn answer(shared: &Shared, id: NotificationId, answer: Answer<'_>) {
    let closed = shared
        .borrow_mut()
        .model
        .close(id, CloseReason::Dismissed, now());
    let Some(closed) = closed else { return };
    {
        let st = shared.borrow();
        match answer {
            Answer::Invoke(key) => emit_action(&st, id, key),
            Answer::Reply(text) => emit_reply(&st, id, text),
            Answer::Dismiss => {}
        }
        emit_closed(&st, &[closed]);
    }
    refresh(shared);
}

fn activate(app: &gtk::Application) {
    let shared: Shared = Rc::new(RefCell::new(State {
        model: Notifications::new(),
        conn: None,
        toasts: None,
        centre: None,
        times: HashMap::new(),
        timer: None,
    }));
    {
        let mut st = shared.borrow_mut();
        let State { model, times, .. } = &mut *st;
        store::load(model, times);
    }
    let blur = alder_ui::blur_enabled();
    alder_ui::install_stylesheet(blur);
    shared.borrow_mut().toasts = Some(toasts::Toasts::new(app));
    let centre = centre::Centre::new(app, &shared);
    let toggle = gio::SimpleAction::new("toggle", None);
    let (c, s) = (centre.clone(), shared.clone());
    toggle.connect_activate(move |_, _| c.toggle(&s));
    app.add_action(&toggle);
    for a in centre.actions() {
        app.add_action(a);
    }
    shared.borrow_mut().centre = Some(centre);
    refresh(&shared);
    bus::own(&shared);
    // The bus callbacks hold `shared` clones; keep one alive with the application.
    let keep = shared.clone();
    app.connect_shutdown(move |_| drop(keep.clone()));
}

/// The application id, which is also the journal identifier (`journalctl --user -t`).
const APP_ID: &str = "dev.alderlinux.Notifyd";

#[tauten::startup]
fn main() -> glib::ExitCode {
    // Logging comes first, so everything after it can be diagnosed.
    // It fails only if a logger is already installed, which a fresh process cannot have.
    let _sink = alder_log::init(&alder_domain::AppId::new(APP_ID));
    let app = gtk::Application::builder().application_id(APP_ID).build();
    app.connect_activate(activate);
    // No window is shown until a toast arrives; keep the process alive.
    let hold = app.hold();
    let code = app.run();
    drop(hold);
    code
}
