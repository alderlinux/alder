//! What the panel asks of the user's session (not the machine): the notification service's Do not
//! disturb and KWin's Night light. Edge code over GIO. A service that is not there is a reading of
//! "absent", never an error the user sees; every call is short and made when the panel opens or
//! the service says something changed.

use std::cell::Cell;

use alder_shell_model::quick::NightLight;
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
const PROPS: &str = "org.freedesktop.DBus.Properties";

pub struct Session {
    conn: gio::DBusConnection,
    notifyd: gio::DBusActionGroup,
    /// Our hold on the Night light (KWin's `inhibit` cookie); dropped with the process.
    hold: Cell<Option<u32>>,
}

impl Session {
    pub fn connect() -> Option<Session> {
        let conn = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).ok()?;
        let notifyd = gio::DBusActionGroup::get(&conn, Some(NOTIFYD), NOTIFYD_PATH);
        Some(Session {
            conn,
            notifyd,
            hold: Cell::new(None),
        })
    }

    /// Whether Do not disturb is on; `None` when the notification service is not running.
    pub fn dnd(&self) -> Option<bool> {
        // Listing asks the service once, so the state below is its answer and not a guess.
        let known = self.notifyd.list_actions();
        if !known.iter().any(|a| a.as_str() == "dnd") {
            return None;
        }
        self.notifyd
            .action_state("dnd")
            .and_then(|v| v.get::<bool>())
    }

    pub fn set_dnd(&self, on: bool) {
        self.notifyd.change_action_state("dnd", &on.to_variant());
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

    /// Calls `changed` when the notification service or KWin's Night light say something moved.
    pub fn watch(&self, changed: impl Fn() + Clone + 'static) {
        let cb = changed.clone();
        self.notifyd
            .connect_action_state_changed(None, move |_, _, _| cb());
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
