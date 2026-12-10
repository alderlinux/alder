//! `alder-lockd`: `loginctl lock-session` emits logind's `Lock` signal on the session object and,
//! on Plasma, plasmashell's session side turns it into a locked screen. There is no plasmashell
//! here (Phase 0 findings), so nothing answered. This bridges it: when `Lock` arrives for this
//! session, call KWin's `org.freedesktop.ScreenSaver.Lock`, which starts the locker.
//!
//! No policy lives here. When to lock (idle, lid, sleep) is decided elsewhere and arrives as
//! logind's `Lock`.

use gio::prelude::*;

const LOGIND: &str = "org.freedesktop.login1";
const SESSION_IFACE: &str = "org.freedesktop.login1.Session";

/// What a logind signal asks of us. Pure, so it is tested without a bus.
#[derive(Debug, PartialEq, Eq)]
enum Action {
    Lock,
}

/// `Lock` on our own session object is a request to lock; anything else is not ours.
fn action_for(signal: &str, object_path: &str, our_session: &str) -> Option<Action> {
    (signal == "Lock" && object_path == our_session).then_some(Action::Lock)
}

fn our_session_path(system: &gio::DBusConnection) -> Result<String, glib::Error> {
    let reply = system.call_sync(
        Some(LOGIND),
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
        "GetSessionByPID",
        Some(&(std::process::id(),).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        5000,
        gio::Cancellable::NONE,
    )?;
    Ok(reply.child_value(0).get::<String>().unwrap_or_default())
}

fn lock(session: &gio::DBusConnection) {
    let r = session.call_sync(
        Some("org.freedesktop.ScreenSaver"),
        "/ScreenSaver",
        "org.freedesktop.ScreenSaver",
        "Lock",
        None,
        None,
        gio::DBusCallFlags::NONE,
        5000,
        gio::Cancellable::NONE,
    );
    match r {
        Ok(_) => eprintln!("alder-lockd: locked through KWin"),
        Err(e) => eprintln!("alder-lockd: ScreenSaver.Lock failed: {e}"),
    }
}

fn main() -> std::process::ExitCode {
    let (system, session) = match (
        gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE),
        gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE),
    ) {
        (Ok(a), Ok(b)) => (a, b),
        (a, b) => {
            eprintln!(
                "alder-lockd: cannot reach the buses: {:?} {:?}",
                a.err(),
                b.err()
            );
            return std::process::ExitCode::FAILURE;
        }
    };
    let ours = match our_session_path(&system) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("alder-lockd: logind does not know this session: {e}");
            return std::process::ExitCode::FAILURE;
        }
    };
    eprintln!("alder-lockd: bridging Lock on {ours}");
    let _sub = system.subscribe_to_signal(
        Some(LOGIND),
        Some(SESSION_IFACE),
        None,
        None,
        None,
        gio::DBusSignalFlags::NONE,
        move |sig| {
            if action_for(sig.signal_name, sig.object_path, &ours) == Some(Action::Lock) {
                lock(&session);
            }
        },
    );
    glib::MainLoop::new(None, false).run();
    std::process::ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_lock_on_our_session_locks() {
        let ours = "/org/freedesktop/login1/session/_32";
        assert_eq!(action_for("Lock", ours, ours), Some(Action::Lock));
        assert_eq!(action_for("Unlock", ours, ours), None);
        assert_eq!(
            action_for("Lock", "/org/freedesktop/login1/session/_33", ours),
            None
        );
    }
}
