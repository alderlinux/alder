//! The one notification about a mistake in `appearance.toml`: it names the file and the line, has
//! an action that opens Settings, and goes away when the file is good again.

use std::cell::Cell;

use alder_config::Diagnostic;
use gio::prelude::*;

/// What the notification says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Text {
    pub summary: String,
    pub body: String,
}

/// The notification for these mistakes, or `None` when there are none. The first mistake is
/// named (file and line); the others are counted.
pub fn describe(file: &str, mistakes: &[Diagnostic]) -> Option<Text> {
    let first = mistakes.first()?;
    let more = match mistakes.len() {
        1 => String::new(),
        n => format!(" (and {} more)", n.saturating_sub(1)),
    };
    Some(Text {
        summary: "Appearance settings were not applied".to_owned(),
        body: format!(
            "{file}, line {}: {}{more}. The look stays as it was.",
            first.line,
            first.message()
        ),
    })
}

const NOTIFICATIONS: &str = "org.freedesktop.Notifications";
const NOTIFICATIONS_PATH: &str = "/org/freedesktop/Notifications";
const OPEN_SETTINGS: &str = "open-settings";

/// The notification on the bus, if one is shown.
pub struct Notice {
    shown: std::rc::Rc<Cell<u32>>,
    last: Option<Text>,
    conn: Option<gio::DBusConnection>,
}

impl Notice {
    pub fn new() -> Notice {
        let conn = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).ok();
        let shown: std::rc::Rc<Cell<u32>> = std::rc::Rc::default();
        if let Some(conn) = &conn {
            let id = shown.clone();
            let subscription = conn.subscribe_to_signal(
                Some(NOTIFICATIONS),
                Some(NOTIFICATIONS),
                Some("ActionInvoked"),
                Some(NOTIFICATIONS_PATH),
                None,
                gio::DBusSignalFlags::NONE,
                move |signal| {
                    let got = signal.parameters.get::<(u32, String)>();
                    if let Some((n, key)) = got
                        && n == id.get()
                        && key == OPEN_SETTINGS
                    {
                        crate::service::open_settings();
                    }
                },
            );
            // Held for the life of the process.
            std::mem::forget(subscription);
        }
        Notice {
            shown,
            last: None,
            conn,
        }
    }

    /// Show `text`, replacing the notification already shown; `None` withdraws it.
    pub fn show(&mut self, text: Option<Text>) {
        if self.last == text {
            return;
        }
        let Some(conn) = self.conn.clone() else {
            return;
        };
        match &text {
            Some(t) => {
                let replaces = self.shown.get();
                let args = (
                    "Appearance",
                    replaces,
                    "preferences-desktop-theme",
                    t.summary.as_str(),
                    t.body.as_str(),
                    vec![OPEN_SETTINGS, "Open Settings"],
                    std::collections::HashMap::<String, glib::Variant>::new(),
                    0i32,
                );
                let id = self.shown.clone();
                conn.call(
                    Some(NOTIFICATIONS),
                    NOTIFICATIONS_PATH,
                    NOTIFICATIONS,
                    "Notify",
                    Some(&args.to_variant()),
                    None,
                    gio::DBusCallFlags::NONE,
                    2000,
                    gio::Cancellable::NONE,
                    move |reply| match reply {
                        Ok(v) => {
                            if let Some((n,)) = v.get::<(u32,)>() {
                                id.set(n);
                            }
                        }
                        Err(e) => tracing::warn!("notification: {e}"),
                    },
                );
            }
            None => {
                let id = self.shown.replace(0);
                if id != 0 {
                    conn.call(
                        Some(NOTIFICATIONS),
                        NOTIFICATIONS_PATH,
                        NOTIFICATIONS,
                        "CloseNotification",
                        Some(&(id,).to_variant()),
                        None,
                        gio::DBusCallFlags::NONE,
                        2000,
                        gio::Cancellable::NONE,
                        |reply| {
                            if let Err(e) = reply {
                                tracing::warn!("closing the notification: {e}");
                            }
                        },
                    );
                }
            }
        }
        self.last = text;
    }
}

impl Default for Notice {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alder_config::{Reason, Source};

    fn mistake(line: u32) -> Diagnostic {
        Diagnostic {
            source: Source::User,
            line,
            column: 1,
            key: Some("style".into()),
            reason: Reason::UnknownValue {
                found: "neon".into(),
                allowed: vec!["light".into(), "dark".into()],
            },
        }
    }

    #[test]
    fn no_mistakes_no_notification() {
        assert_eq!(describe("/h/appearance.toml", &[]), None);
    }

    #[test]
    fn the_notification_names_the_file_and_the_line() {
        let t = describe("/h/appearance.toml", &[mistake(3), mistake(5)]).expect("a notice");
        assert!(
            t.body.starts_with(
                "/h/appearance.toml, line 3: style: \"neon\" is not one of: light, dark"
            )
        );
        assert!(t.body.contains("and 1 more"));
    }
}
