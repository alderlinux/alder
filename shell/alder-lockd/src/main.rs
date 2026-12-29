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

fn call(
    system: &gio::DBusConnection,
    path: &str,
    iface: &str,
    method: &str,
    args: Option<&glib::Variant>,
) -> Result<glib::Variant, glib::Error> {
    system.call_sync(
        Some(LOGIND),
        path,
        iface,
        method,
        args,
        None,
        gio::DBusCallFlags::NONE,
        5000,
        gio::Cancellable::NONE,
    )
}

/// This session's object path. A user service runs under `user@.service`, outside the session's
/// scope, so logind cannot find it from our PID. `$XDG_SESSION_ID` (imported into the user manager
/// by the session script) names it; failing that, the user's graphical (`Display`) session.
fn our_session_path(system: &gio::DBusConnection) -> Result<String, glib::Error> {
    let manager = "/org/freedesktop/login1";
    let manager_iface = "org.freedesktop.login1.Manager";
    if let Ok(id) = std::env::var("XDG_SESSION_ID") {
        let reply = call(
            system,
            manager,
            manager_iface,
            "GetSession",
            Some(&(id,).to_variant()),
        )?;
        return Ok(reply.child_value(0).get::<String>().unwrap_or_default());
    }
    let uid = std::fs::metadata("/proc/self")
        .map(|m| std::os::unix::fs::MetadataExt::uid(&m))
        .unwrap_or(0);
    let user = call(
        system,
        manager,
        manager_iface,
        "GetUser",
        Some(&(uid,).to_variant()),
    )?
    .child_value(0)
    .get::<String>()
    .unwrap_or_default();
    let display = call(
        system,
        &user,
        "org.freedesktop.DBus.Properties",
        "Get",
        Some(&("org.freedesktop.login1.User", "Display").to_variant()),
    )?;
    // Properties.Get returns (v); the variant holds the struct (so): session id and path.
    let boxed = display.child_value(0).as_variant();
    let (_id, path) = boxed
        .and_then(|v| v.get::<(String, String)>())
        .unwrap_or_default();
    Ok(path)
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
        Ok(_) => tracing::info!("locked through KWin"),
        Err(e) => tracing::warn!("ScreenSaver.Lock failed: {e}"),
    }
}

#[tauten::startup]
fn main() -> std::process::ExitCode {
    // Logging comes first, so everything after it can be diagnosed. It fails only if a logger is
    // already installed, which a fresh process cannot have.
    let _sink = alder_log::init(&alder_domain::AppId::new("dev.alderlinux.Lockd"));
    let (system, session) = match (
        gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE),
        gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE),
    ) {
        (Ok(a), Ok(b)) => (a, b),
        (a, b) => {
            tracing::error!("cannot reach the buses: {:?} {:?}", a.err(), b.err());
            return std::process::ExitCode::FAILURE;
        }
    };
    let ours = match our_session_path(&system) {
        Ok(p) => p,
        Err(e) => {
            tracing::error!("logind does not know this session: {e}");
            return std::process::ExitCode::FAILURE;
        }
    };
    if ours.is_empty() {
        tracing::warn!("this user has no graphical session on logind");
        return std::process::ExitCode::FAILURE;
    }
    tracing::info!("bridging Lock on {ours}");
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
