//! What the panel asks of the user's session (not the machine): the notification service's Do not
//! disturb and KWin's Night light. Edge code over GIO. A service that is not there is a reading of
//! "absent", never an error the user sees; every call is short and made when the panel opens or
//! the service says something changed.

use std::cell::Cell;

use alder_shell_model::quick::{NightLight, Playback};
use gtk::gio;
use gtk::glib::Variant;
use gtk::prelude::*;
use gtk4 as gtk;

const TIMEOUT_MS: i32 = 1500;
const NOTIFYD: &str = "dev.alderlinux.Notifyd";
const NOTIFYD_PATH: &str = "/dev/alderlinux/Notifyd";
const KWIN: &str = "org.kde.KWin";
const NIGHT_PATH: &str = "/org/kde/KWin/NightLight";
const NIGHT: &str = "org.kde.KWin.NightLight";
const POWER: &str = "org.kde.Solid.PowerManagement";
const BRIGHTNESS_PATH: &str = "/org/kde/Solid/PowerManagement/Actions/BrightnessControl";
const BRIGHTNESS: &str = "org.kde.Solid.PowerManagement.Actions.BrightnessControl";
const MPRIS_PREFIX: &str = "org.mpris.MediaPlayer2.";
const MPRIS_PATH: &str = "/org/mpris/MediaPlayer2";
const MPRIS_PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const PROPS: &str = "org.freedesktop.DBus.Properties";

pub struct Session {
    conn: gio::DBusConnection,
    /// Our hold on the Night light (KWin's `inhibit` cookie); dropped with the process.
    hold: Cell<Option<u32>>,
}

impl Session {
    pub fn connect() -> Option<Session> {
        let conn = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).ok()?;
        Some(Session {
            conn,
            hold: Cell::new(None),
        })
    }

    /// Whether Do not disturb is on; `None` when the notification service is not running. Asked
    /// with `org.gtk.Actions.Describe`, a plain call, so the answer is the service's own and does
    /// not depend on a GIO action group having filled in yet.
    pub fn dnd(&self) -> Option<bool> {
        let r = self
            .conn
            .call_sync(
                Some(NOTIFYD),
                NOTIFYD_PATH,
                "org.gtk.Actions",
                "Describe",
                Some(&("dnd",).to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                TIMEOUT_MS,
                gio::Cancellable::NONE,
            )
            .ok()?;
        // ((enabled, parameter type, [state]),)
        let description = r.child_value(0);
        let states = description.child_value(2);
        let state = states.child_value(0);
        state.as_variant().unwrap_or(state).get::<bool>()
    }

    pub fn set_dnd(&self, on: bool) {
        let sent = self.conn.call_sync(
            Some(NOTIFYD),
            NOTIFYD_PATH,
            "org.gtk.Actions",
            "SetState",
            // (name, the state as a `v`, no platform data as `a{sv}`).
            Some(
                &(
                    "dnd",
                    on.to_variant(),
                    std::collections::HashMap::<String, Variant>::new(),
                )
                    .to_variant(),
            ),
            None,
            gio::DBusCallFlags::NONE,
            TIMEOUT_MS,
            gio::Cancellable::NONE,
        );
        if let Err(e) = sent {
            tracing::warn!("do not disturb: {e}");
        }
    }

    fn night_prop(&self, name: &str) -> Option<Variant> {
        let r = self
            .conn
            .call_sync(
                Some(KWIN),
                NIGHT_PATH,
                PROPS,
                "Get",
                Some(&(NIGHT, name).to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                TIMEOUT_MS,
                gio::Cancellable::NONE,
            )
            .ok()?;
        r.child_value(0).as_variant()
    }

    fn night_flag(&self, name: &str) -> bool {
        self.night_prop(name)
            .and_then(|v| v.get::<bool>())
            .unwrap_or(false)
    }

    pub fn night_light(&self) -> NightLight {
        if !self.night_flag("available") {
            return NightLight::Absent;
        }
        if !self.night_flag("enabled") {
            return NightLight::Off;
        }
        if self.hold.get().is_some() {
            NightLight::Paused
        } else {
            NightLight::On
        }
    }

    /// Holds the Night light off, or lets it go again. Only a hold of ours is ever let go.
    pub fn set_night_light_paused(&self, pause: bool) {
        let call = |method: &str, args: Option<&Variant>| {
            self.conn
                .call_sync(
                    Some(KWIN),
                    NIGHT_PATH,
                    NIGHT,
                    method,
                    args,
                    None,
                    gio::DBusCallFlags::NONE,
                    TIMEOUT_MS,
                    gio::Cancellable::NONE,
                )
                .ok()
        };
        if pause {
            if self.hold.get().is_none()
                && let Some(r) = call("inhibit", None)
                && let Some(cookie) = r.child_value(0).get::<u32>()
            {
                self.hold.set(Some(cookie));
            }
        } else if let Some(cookie) = self.hold.take() {
            call("uninhibit", Some(&(cookie,).to_variant()));
        }
    }

    fn brightness_call(&self, method: &str, args: Option<&Variant>) -> Option<Variant> {
        self.conn
            .call_sync(
                Some(POWER),
                BRIGHTNESS_PATH,
                BRIGHTNESS,
                method,
                args,
                None,
                gio::DBusCallFlags::NONE,
                TIMEOUT_MS,
                gio::Cancellable::NONE,
            )
            .ok()
    }

    /// The screen brightness in percent; `None` when the power service is not there or the
    /// screen has nothing to set (a desktop monitor).
    pub fn brightness(&self) -> Option<u8> {
        let value = self
            .brightness_call("brightness", None)?
            .child_value(0)
            .get::<i32>()?;
        let max = self
            .brightness_call("brightnessMax", None)?
            .child_value(0)
            .get::<i32>()?;
        alder_shell_model::quick::brightness_percent(value, max)
    }

    pub fn set_brightness(&self, percent: u8) {
        let Some(max) = self
            .brightness_call("brightnessMax", None)
            .and_then(|r| r.child_value(0).get::<i32>())
        else {
            return;
        };
        if let Some(v) = alder_shell_model::quick::brightness_value(percent, max) {
            self.brightness_call("setBrightness", Some(&(v,).to_variant()));
        }
    }

    /// The media players on the session bus, as the player interface reports them.
    pub fn players(&self) -> Vec<alder_shell_model::quick::Player> {
        let call = |dest: &str, path: &str, iface: &str, method: &str, args: Option<&Variant>| {
            self.conn
                .call_sync(
                    Some(dest),
                    path,
                    iface,
                    method,
                    args,
                    None,
                    gio::DBusCallFlags::NONE,
                    TIMEOUT_MS,
                    gio::Cancellable::NONE,
                )
                .ok()
        };
        let Some(names) = call(
            "org.freedesktop.DBus",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "ListNames",
            None,
        ) else {
            return Vec::new();
        };
        let names: Vec<String> = names.child_value(0).get().unwrap_or_default();
        names
            .into_iter()
            .filter(|n| n.starts_with(MPRIS_PREFIX))
            .filter_map(|bus| {
                let get = |name: &str| {
                    call(
                        &bus,
                        MPRIS_PATH,
                        PROPS,
                        "Get",
                        Some(&(MPRIS_PLAYER, name).to_variant()),
                    )
                    .and_then(|r| r.child_value(0).as_variant())
                };
                let playback = Playback::from_status(get("PlaybackStatus")?.str().unwrap_or(""));
                let meta = get("Metadata")?;
                let field = |key: &str| {
                    (0..meta.n_children()).find_map(|i| {
                        let e = meta.child_value(i);
                        (e.child_value(0).str() == Some(key)).then(|| {
                            let v = e.child_value(1);
                            v.as_variant().unwrap_or(v)
                        })
                    })
                };
                let title = field("xesam:title")
                    .and_then(|v| v.str().map(str::to_owned))
                    .unwrap_or_default();
                // The artist is a list of names; the card shows them joined.
                let artist = field("xesam:artist")
                    .and_then(|v| v.get::<Vec<String>>())
                    .map(|a| a.join(", "))
                    .unwrap_or_default();
                let art = field("mpris:artUrl")
                    .and_then(|v| v.str().map(str::to_owned))
                    .unwrap_or_default();
                Some(alder_shell_model::quick::Player {
                    bus,
                    playback,
                    title,
                    artist,
                    art,
                })
            })
            .collect()
    }

    /// Current playback fraction (`0.0..=1.0`) for one MPRIS player, when both `Position` and
    /// `mpris:length` are reported and positive.
    pub fn player_progress(&self, bus: &str) -> Option<f64> {
        let get = |name: &str| {
            self.conn
                .call_sync(
                    Some(bus),
                    MPRIS_PATH,
                    PROPS,
                    "Get",
                    Some(&(MPRIS_PLAYER, name).to_variant()),
                    None,
                    gio::DBusCallFlags::NONE,
                    TIMEOUT_MS,
                    gio::Cancellable::NONE,
                )
                .ok()
                .and_then(|r| r.child_value(0).as_variant())
        };
        let pos = get("Position").and_then(|v| v.get::<i64>())?;
        let meta = get("Metadata")?;
        let len_var = (0..meta.n_children()).find_map(|i| {
            let e = meta.child_value(i);
            (e.child_value(0).str() == Some("mpris:length")).then(|| {
                let v = e.child_value(1);
                v.as_variant().unwrap_or(v)
            })
        })?;
        let len = len_var
            .get::<i64>()
            .or_else(|| len_var.get::<u64>().and_then(|n| i64::try_from(n).ok()))?;
        if len <= 0 || pos < 0 {
            return None;
        }
        Some((pos as f64 / len as f64).clamp(0.0, 1.0))
    }

    /// `PlayPause`, `Next` or `Previous` to one player.
    pub fn player_command(&self, bus: &str, method: &str) {
        let sent = self.conn.call_sync(
            Some(bus),
            MPRIS_PATH,
            MPRIS_PLAYER,
            method,
            None,
            None,
            gio::DBusCallFlags::NONE,
            TIMEOUT_MS,
            gio::Cancellable::NONE,
        );
        if let Err(e) = sent {
            tracing::warn!("media {method} to {bus}: {e}");
        }
    }

    /// Calls `changed` when the notification service or KWin's Night light say something moved.
    pub fn watch(&self, changed: impl Fn() + Clone + 'static) {
        let cb = changed.clone();
        let id = self.conn.subscribe_to_signal(
            Some(NOTIFYD),
            Some("org.gtk.Actions"),
            Some("Changed"),
            Some(NOTIFYD_PATH),
            None,
            gio::DBusSignalFlags::NONE,
            move |_| cb(),
        );
        std::mem::forget(id);
        // A player starting, stopping, or changing what it plays or whether it plays.
        let cb = changed.clone();
        let id = self.conn.subscribe_to_signal(
            None,
            Some(PROPS),
            Some("PropertiesChanged"),
            Some(MPRIS_PATH),
            None,
            gio::DBusSignalFlags::NONE,
            move |_| cb(),
        );
        std::mem::forget(id);
        let cb = changed.clone();
        let id = self.conn.subscribe_to_signal(
            Some("org.freedesktop.DBus"),
            Some("org.freedesktop.DBus"),
            Some("NameOwnerChanged"),
            None,
            Some(MPRIS_PREFIX.trim_end_matches('.')),
            gio::DBusSignalFlags::MATCH_ARG0_NAMESPACE,
            move |_| cb(),
        );
        std::mem::forget(id);
        let cb = changed.clone();
        let id = self.conn.subscribe_to_signal(
            Some(POWER),
            Some(BRIGHTNESS),
            Some("brightnessChanged"),
            Some(BRIGHTNESS_PATH),
            None,
            gio::DBusSignalFlags::NONE,
            move |_| cb(),
        );
        std::mem::forget(id);
        let id = self.conn.subscribe_to_signal(
            Some(KWIN),
            Some(PROPS),
            Some("PropertiesChanged"),
            Some(NIGHT_PATH),
            None,
            gio::DBusSignalFlags::NONE,
            move |_| changed(),
        );
        // Held for the life of the process.
        std::mem::forget(id);
    }
}
