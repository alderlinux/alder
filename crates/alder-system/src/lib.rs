//! Reading and changing the machine's state for the status group and quick settings. Edge code:
//! it talks D-Bus (GIO) and PipeWire's PulseAudio interface (`pactl --format=json`), and returns
//! the model's plain readings (`alder_shell_model::quick`). Signal-driven updates refresh
//! asynchronously without blocking the GTK main thread, and a missing service is a reading of
//! "absent", never an error the user sees.

pub mod sound;

use std::process::Command;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use alder_shell_model::quick::{Battery, Bluetooth, Profile, Volume, Wifi};
use gio::prelude::*;
use glib::Variant;

const TIMEOUT_MS: i32 = 1500;
const NM: &str = "org.freedesktop.NetworkManager";
const NM_PATH: &str = "/org/freedesktop/NetworkManager";
const BLUEZ: &str = "org.bluez";
const PPD: &str = "net.hadess.PowerProfiles";
const PPD_PATH: &str = "/net/hadess/PowerProfiles";
const UPOWER: &str = "org.freedesktop.UPower";
const UPOWER_DISPLAY: &str = "/org/freedesktop/UPower/devices/DisplayDevice";
const UPOWER_DEVICE_IFACE: &str = "org.freedesktop.UPower.Device";
const LOGIND: &str = "org.freedesktop.login1";
const LOGIND_PATH: &str = "/org/freedesktop/login1";
const LOGIND_MANAGER: &str = "org.freedesktop.login1.Manager";
const LOGIND_SESSION: &str = "org.freedesktop.login1.Session";
const LOGIND_USER: &str = "org.freedesktop.login1.User";
const LOGIND_SESSION_AUTO: &str = "/org/freedesktop/login1/session/auto";
const LOGIND_USER_SELF: &str = "/org/freedesktop/login1/user/self";
const PROPS: &str = "org.freedesktop.DBus.Properties";

/// The value under `key` in a D-Bus dictionary (`a{s?}`), unwrapping a variant value.
fn lookup(dict: &Variant, key: &str) -> Option<Variant> {
    (0..dict.n_children()).find_map(|i| {
        let e = dict.child_value(i);
        (e.child_value(0).str() == Some(key)).then(|| {
            let v = e.child_value(1);
            v.as_variant().unwrap_or(v)
        })
    })
}

/// Which session action to perform through `systemd-logind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionAction {
    Lock,
    LogOut,
}

/// One D-Bus method call in a fallback chain for [`SessionAction`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionCall {
    pub path: String,
    pub iface: &'static str,
    pub method: &'static str,
    pub session_id: Option<String>,
}

/// Builds the ordered fallback chain of `org.freedesktop.login1` calls for locking or logging
/// out. When `XDG_SESSION_ID` is unset (common in `systemd --user` services), falls back through
/// `GetSessionByPID`'s resolved object path, `/org/freedesktop/login1/session/auto`, and finally
/// `Manager.LockSessions()` (for lock) or `/org/freedesktop/login1/user/self` `User.Terminate()`
/// (for log-out). Pure: unit-tested without a system bus.
pub fn session_calls(
    action: SessionAction,
    xdg_session_id: Option<&str>,
    resolved_session_path: Option<&str>,
) -> Vec<SessionCall> {
    let mut calls = Vec::new();
    if let Some(id) = xdg_session_id.map(str::trim).filter(|s| !s.is_empty()) {
        calls.push(SessionCall {
            path: LOGIND_PATH.to_owned(),
            iface: LOGIND_MANAGER,
            method: match action {
                SessionAction::Lock => "LockSession",
                SessionAction::LogOut => "TerminateSession",
            },
            session_id: Some(id.to_owned()),
        });
    }
    let session_method = match action {
        SessionAction::Lock => "Lock",
        SessionAction::LogOut => "Terminate",
    };
    if let Some(path) = resolved_session_path
        .map(str::trim)
        .filter(|p| p.starts_with('/') && *p != "/" && *p != LOGIND_SESSION_AUTO)
    {
        calls.push(SessionCall {
            path: path.to_owned(),
            iface: LOGIND_SESSION,
            method: session_method,
            session_id: None,
        });
    }
    calls.push(SessionCall {
        path: LOGIND_SESSION_AUTO.to_owned(),
        iface: LOGIND_SESSION,
        method: session_method,
        session_id: None,
    });
    match action {
        SessionAction::Lock => calls.push(SessionCall {
            path: LOGIND_PATH.to_owned(),
            iface: LOGIND_MANAGER,
            method: "LockSessions",
            session_id: None,
        }),
        SessionAction::LogOut => calls.push(SessionCall {
            path: LOGIND_USER_SELF.to_owned(),
            iface: LOGIND_USER,
            method: "Terminate",
            session_id: None,
        }),
    }
    calls
}

#[derive(Default)]
struct StateCache {
    watching: bool,
    wifi: Option<Wifi>,
    bluetooth: Option<Bluetooth>,
    profile: Option<Option<Profile>>,
    profiles_offered: Option<Vec<Profile>>,
    battery: Option<Option<Battery>>,
    wifi_inflight: bool,
    wifi_dirty: bool,
    bt_inflight: bool,
    bt_dirty: bool,
    ppd_inflight: bool,
    ppd_dirty: bool,
    upower_inflight: bool,
    upower_dirty: bool,
    wifi_task: Option<SupervisedLocalTask>,
}

struct SupervisedLocalTask {
    handle: Option<glib::JoinHandle<()>>,
    completed: Arc<std::sync::atomic::AtomicBool>,
}

impl Drop for SupervisedLocalTask {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take()
            && !self.completed.load(std::sync::atomic::Ordering::Acquire)
        {
            handle.abort();
        }
    }
}

/// A connection to the system bus.
#[derive(Clone)]
pub struct System {
    conn: gio::DBusConnection,
    cache: Arc<Mutex<StateCache>>,
}

fn parse_bluetooth_objects(reply: &Variant) -> Bluetooth {
    let objects = reply.child_value(0);
    let mut powered = None;
    let mut device = None;
    for i in 0..objects.n_children() {
        let entry = objects.child_value(i);
        let ifaces = entry.child_value(1);
        for j in 0..ifaces.n_children() {
            let iface = ifaces.child_value(j);
            let name: String = iface.child_value(0).get().unwrap_or_default();
            let props = iface.child_value(1);
            let get = |key: &str| lookup(&props, key);
            match name.as_str() {
                "org.bluez.Adapter1" if powered.is_none() => {
                    powered = get("Powered").and_then(|v| v.get::<bool>());
                }
                "org.bluez.Device1"
                    if device.is_none()
                        && get("Connected").and_then(|v| v.get::<bool>()) == Some(true) =>
                {
                    device = get("Alias").and_then(|v| v.get::<String>());
                }
                _ => {}
            }
        }
    }
    match powered {
        None => Bluetooth::Absent,
        Some(false) => Bluetooth::Off,
        Some(true) => Bluetooth::On { device },
    }
}

fn first_bluez_adapter(reply: &Variant) -> Option<String> {
    let objects = reply.child_value(0);
    for i in 0..objects.n_children() {
        let entry = objects.child_value(i);
        let path: String = entry
            .child_value(0)
            .str()
            .map(str::to_owned)
            .unwrap_or_default();
        let ifaces = entry.child_value(1);
        if lookup(&ifaces, "org.bluez.Adapter1").is_some() && !path.is_empty() {
            return Some(path);
        }
    }
    None
}

fn parse_battery_props(dict: &Variant) -> Option<Battery> {
    if !lookup(dict, "IsPresent")?.get::<bool>()? {
        return None;
    }
    let pct = lookup(dict, "Percentage")?.get::<f64>()?;
    let state = lookup(dict, "State")?.get::<u32>()?;
    let charging = state == 1;
    let secs_prop = if charging {
        "TimeToFull"
    } else {
        "TimeToEmpty"
    };
    let secs = lookup(dict, secs_prop)
        .and_then(|v| v.get::<i64>())
        .unwrap_or(0);
    Some(Battery {
        percent: (0..=100u8)
            .find(|n| f64::from(*n) >= pct.round())
            .unwrap_or(100),
        charging,
        seconds: u32::try_from(secs.max(0)).unwrap_or(0),
    })
}

fn parse_profiles_variant(v: &Variant) -> Vec<Profile> {
    (0..v.n_children())
        .filter_map(|i| {
            let d = v.child_value(i);
            let id = lookup(&d, "Profile")?;
            Profile::from_id(id.str()?)
        })
        .collect()
}

fn execute_session_chain(conn: gio::DBusConnection, calls: Vec<SessionCall>, index: usize) {
    let Some(step) = calls.get(index).cloned() else {
        return;
    };
    let args = step
        .session_id
        .as_ref()
        .map(|id| (id.as_str(),).to_variant());
    let next_conn = conn.clone();
    let call_path = step.path.clone();
    conn.call(
        Some(LOGIND),
        &call_path,
        step.iface,
        step.method,
        args.as_ref(),
        None,
        gio::DBusCallFlags::NONE,
        TIMEOUT_MS,
        gio::Cancellable::NONE,
        move |res| {
            if let Err(e) = res {
                let next = index.saturating_add(1);
                if next < calls.len() {
                    tracing::debug!(
                        method = step.method,
                        path = %step.path,
                        "logind call failed ({e}); trying fallback"
                    );
                    execute_session_chain(next_conn, calls, next);
                } else {
                    tracing::warn!(
                        method = step.method,
                        path = %step.path,
                        "logind call failed with no further fallback: {e}"
                    );
                }
            }
        },
    );
}

impl System {
    pub fn connect() -> Option<System> {
        gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE)
            .ok()
            .map(|conn| System {
                conn,
                cache: Arc::new(Mutex::new(StateCache::default())),
            })
    }

    fn call(
        &self,
        dest: &str,
        path: &str,
        iface: &str,
        method: &str,
        args: Option<&Variant>,
    ) -> Option<Variant> {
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
    }

    fn call_async(
        &self,
        dest: &str,
        path: &str,
        iface: &str,
        method: &'static str,
        args: Option<&Variant>,
    ) {
        self.conn.call(
            Some(dest),
            path,
            iface,
            method,
            args,
            None,
            gio::DBusCallFlags::NONE,
            TIMEOUT_MS,
            gio::Cancellable::NONE,
            move |res| {
                if let Err(e) = res {
                    tracing::warn!("system dbus {method}: {e}");
                }
            },
        );
    }

    fn prop(&self, dest: &str, path: &str, iface: &str, name: &str) -> Option<Variant> {
        let r = self.call(dest, path, PROPS, "Get", Some(&(iface, name).to_variant()))?;
        r.child_value(0).as_variant()
    }

    fn set_prop_async(&self, dest: &str, path: &str, iface: &str, name: &str, value: &Variant) {
        self.call_async(
            dest,
            path,
            PROPS,
            "Set",
            Some(&(iface, name, value).to_variant()),
        );
    }

    // ---- Wi-Fi (NetworkManager) ----

    fn wifi_devices(&self) -> Vec<String> {
        let Some(r) = self.call(NM, NM_PATH, NM, "GetDevices", None) else {
            return Vec::new();
        };
        let paths: Vec<String> = r.child_value(0).get().unwrap_or_default();
        paths
            .into_iter()
            .filter(|p| {
                self.prop(NM, p, "org.freedesktop.NetworkManager.Device", "DeviceType")
                    .and_then(|v| v.get::<u32>())
                    == Some(2)
            })
            .collect()
    }

    fn read_wifi_sync(&self) -> Wifi {
        let devices = self.wifi_devices();
        if devices.is_empty() {
            return Wifi::Absent;
        }
        let enabled = self
            .prop(NM, NM_PATH, NM, "WirelessEnabled")
            .and_then(|v| v.get::<bool>())
            .unwrap_or(false);
        if !enabled {
            return Wifi::Off;
        }
        let network = devices.iter().find_map(|d| {
            let ap: String = self
                .prop(
                    NM,
                    d,
                    "org.freedesktop.NetworkManager.Device.Wireless",
                    "ActiveAccessPoint",
                )?
                .get()?;
            if ap == "/" {
                return None;
            }
            let ssid: Vec<u8> = self
                .prop(
                    NM,
                    &ap,
                    "org.freedesktop.NetworkManager.AccessPoint",
                    "Ssid",
                )?
                .get()?;
            Some(String::from_utf8_lossy(&ssid).into_owned())
        });
        Wifi::On { network }
    }

    pub fn wifi(&self) -> Wifi {
        if let Ok(guard) = self.cache.lock()
            && guard.watching
            && let Some(cached) = &guard.wifi
        {
            return cached.clone();
        }
        let value = self.read_wifi_sync();
        if let Ok(mut guard) = self.cache.lock()
            && guard.watching
        {
            guard.wifi = Some(value.clone());
        }
        value
    }

    pub fn set_wifi(&self, on: bool) {
        if let Ok(mut guard) = self.cache.lock()
            && guard.watching
            && !on
        {
            guard.wifi = Some(Wifi::Off);
        }
        self.set_prop_async(NM, NM_PATH, NM, "WirelessEnabled", &on.to_variant());
    }

    // ---- Bluetooth (BlueZ) ----

    fn read_bluetooth_sync(&self) -> Bluetooth {
        let Some(r) = self.call(
            BLUEZ,
            "/",
            "org.freedesktop.DBus.ObjectManager",
            "GetManagedObjects",
            None,
        ) else {
            return Bluetooth::Absent;
        };
        parse_bluetooth_objects(&r)
    }

    pub fn bluetooth(&self) -> Bluetooth {
        if let Ok(guard) = self.cache.lock()
            && guard.watching
            && let Some(cached) = &guard.bluetooth
        {
            return cached.clone();
        }
        let value = self.read_bluetooth_sync();
        if let Ok(mut guard) = self.cache.lock()
            && guard.watching
        {
            guard.bluetooth = Some(value.clone());
        }
        value
    }

    pub fn set_bluetooth(&self, on: bool) {
        if let Ok(mut guard) = self.cache.lock()
            && guard.watching
            && !on
        {
            guard.bluetooth = Some(Bluetooth::Off);
        }
        let conn = self.conn.clone();
        self.conn.call(
            Some(BLUEZ),
            "/",
            "org.freedesktop.DBus.ObjectManager",
            "GetManagedObjects",
            None,
            None,
            gio::DBusCallFlags::NONE,
            TIMEOUT_MS,
            gio::Cancellable::NONE,
            move |res| {
                let Ok(reply) = res else {
                    return;
                };
                if let Some(path) = first_bluez_adapter(&reply) {
                    conn.call(
                        Some(BLUEZ),
                        &path,
                        PROPS,
                        "Set",
                        Some(&("org.bluez.Adapter1", "Powered", on.to_variant()).to_variant()),
                        None,
                        gio::DBusCallFlags::NONE,
                        TIMEOUT_MS,
                        gio::Cancellable::NONE,
                        |r| {
                            if let Err(e) = r {
                                tracing::warn!("bluez set Powered: {e}");
                            }
                        },
                    );
                }
            },
        );
    }

    // ---- Power mode (power-profiles-daemon) ----

    fn read_profile_sync(&self) -> Option<Profile> {
        let v = self.prop(PPD, PPD_PATH, PPD, "ActiveProfile")?;
        Profile::from_id(v.str()?)
    }

    pub fn profile(&self) -> Option<Profile> {
        if let Ok(guard) = self.cache.lock()
            && guard.watching
            && let Some(cached) = guard.profile
        {
            return cached;
        }
        let value = self.read_profile_sync();
        if let Ok(mut guard) = self.cache.lock()
            && guard.watching
        {
            guard.profile = Some(value);
        }
        value
    }

    fn read_profiles_offered_sync(&self) -> Vec<Profile> {
        let Some(v) = self.prop(PPD, PPD_PATH, PPD, "Profiles") else {
            return Vec::new();
        };
        parse_profiles_variant(&v)
    }

    pub fn profiles_offered(&self) -> Vec<Profile> {
        if let Ok(guard) = self.cache.lock()
            && guard.watching
            && let Some(cached) = &guard.profiles_offered
        {
            return cached.clone();
        }
        let value = self.read_profiles_offered_sync();
        if let Ok(mut guard) = self.cache.lock()
            && guard.watching
        {
            guard.profiles_offered = Some(value.clone());
        }
        value
    }

    pub fn set_profile(&self, p: Profile) {
        if let Ok(mut guard) = self.cache.lock()
            && guard.watching
        {
            guard.profile = Some(Some(p));
        }
        self.set_prop_async(PPD, PPD_PATH, PPD, "ActiveProfile", &p.id().to_variant());
    }

    // ---- Battery (UPower) ----

    fn read_battery_sync(&self) -> Option<Battery> {
        let r = self.call(
            UPOWER,
            UPOWER_DISPLAY,
            PROPS,
            "GetAll",
            Some(&(UPOWER_DEVICE_IFACE,).to_variant()),
        )?;
        parse_battery_props(&r.child_value(0))
    }

    pub fn battery(&self) -> Option<Battery> {
        if let Ok(guard) = self.cache.lock()
            && guard.watching
            && let Some(cached) = guard.battery
        {
            return cached;
        }
        let value = self.read_battery_sync();
        if let Ok(mut guard) = self.cache.lock()
            && guard.watching
        {
            guard.battery = Some(value);
        }
        value
    }

    /// Whether this computer has a lid.
    pub fn has_lid(&self) -> bool {
        self.prop(UPOWER, "/org/freedesktop/UPower", UPOWER, "LidIsPresent")
            .and_then(|v| v.get::<bool>())
            .unwrap_or(false)
    }

    // ---- Session and power (logind) ----

    fn session_id() -> Option<String> {
        std::env::var("XDG_SESSION_ID")
            .ok()
            .filter(|s| !s.trim().is_empty())
    }

    fn trigger_session(&self, action: SessionAction) {
        if let Some(id) = Self::session_id() {
            let calls = session_calls(action, Some(&id), None);
            execute_session_chain(self.conn.clone(), calls, 0);
            return;
        }
        let conn = self.conn.clone();
        self.conn.call(
            Some(LOGIND),
            LOGIND_PATH,
            LOGIND_MANAGER,
            "GetSessionByPID",
            Some(&(std::process::id(),).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            TIMEOUT_MS,
            gio::Cancellable::NONE,
            move |res| {
                let resolved = res
                    .ok()
                    .and_then(|r| r.child_value(0).str().map(str::to_owned));
                let calls = session_calls(action, None, resolved.as_deref());
                execute_session_chain(conn, calls, 0);
            },
        );
    }

    pub fn lock(&self) {
        self.trigger_session(SessionAction::Lock);
    }

    pub fn log_out(&self) {
        self.trigger_session(SessionAction::LogOut);
    }

    pub fn suspend(&self) {
        self.call_async(
            LOGIND,
            LOGIND_PATH,
            LOGIND_MANAGER,
            "Suspend",
            Some(&(true,).to_variant()),
        );
    }

    pub fn reboot(&self) {
        self.call_async(
            LOGIND,
            LOGIND_PATH,
            LOGIND_MANAGER,
            "Reboot",
            Some(&(true,).to_variant()),
        );
    }

    pub fn power_off(&self) {
        self.call_async(
            LOGIND,
            LOGIND_PATH,
            LOGIND_MANAGER,
            "PowerOff",
            Some(&(true,).to_variant()),
        );
    }

    // ---- Async signal-driven cache refreshes (never call_sync on the GTK main thread) ----

    fn refresh_bluetooth_async(&self, notify: Rc<dyn Fn()>) {
        let Ok(mut guard) = self.cache.lock() else {
            return;
        };
        if guard.bt_inflight {
            guard.bt_dirty = true;
            return;
        }
        guard.bt_inflight = true;
        guard.bt_dirty = false;
        drop(guard);

        let sys = self.clone();
        self.conn.call(
            Some(BLUEZ),
            "/",
            "org.freedesktop.DBus.ObjectManager",
            "GetManagedObjects",
            None,
            None,
            gio::DBusCallFlags::NONE,
            TIMEOUT_MS,
            gio::Cancellable::NONE,
            move |res| {
                let value = res
                    .ok()
                    .map(|r| parse_bluetooth_objects(&r))
                    .unwrap_or(Bluetooth::Absent);
                let rerun = if let Ok(mut guard) = sys.cache.lock() {
                    guard.bluetooth = Some(value);
                    guard.bt_inflight = false;
                    std::mem::replace(&mut guard.bt_dirty, false)
                } else {
                    false
                };
                notify();
                if rerun {
                    sys.refresh_bluetooth_async(notify);
                }
            },
        );
    }

    fn refresh_ppd_async(&self, notify: Rc<dyn Fn()>) {
        let Ok(mut guard) = self.cache.lock() else {
            return;
        };
        if guard.ppd_inflight {
            guard.ppd_dirty = true;
            return;
        }
        guard.ppd_inflight = true;
        guard.ppd_dirty = false;
        drop(guard);

        let sys = self.clone();
        self.conn.call(
            Some(PPD),
            PPD_PATH,
            PROPS,
            "GetAll",
            Some(&(PPD,).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            TIMEOUT_MS,
            gio::Cancellable::NONE,
            move |res| {
                let (active, offered) = match res {
                    Ok(r) => {
                        let dict = r.child_value(0);
                        let active = lookup(&dict, "ActiveProfile")
                            .and_then(|v| v.str().and_then(Profile::from_id));
                        let offered = lookup(&dict, "Profiles")
                            .map(|v| parse_profiles_variant(&v))
                            .unwrap_or_default();
                        (active, offered)
                    }
                    Err(_) => (None, Vec::new()),
                };
                let rerun = if let Ok(mut guard) = sys.cache.lock() {
                    guard.profile = Some(active);
                    guard.profiles_offered = Some(offered);
                    guard.ppd_inflight = false;
                    std::mem::replace(&mut guard.ppd_dirty, false)
                } else {
                    false
                };
                notify();
                if rerun {
                    sys.refresh_ppd_async(notify);
                }
            },
        );
    }

    fn refresh_upower_async(&self, notify: Rc<dyn Fn()>) {
        let Ok(mut guard) = self.cache.lock() else {
            return;
        };
        if guard.upower_inflight {
            guard.upower_dirty = true;
            return;
        }
        guard.upower_inflight = true;
        guard.upower_dirty = false;
        drop(guard);

        let sys = self.clone();
        self.conn.call(
            Some(UPOWER),
            UPOWER_DISPLAY,
            PROPS,
            "GetAll",
            Some(&(UPOWER_DEVICE_IFACE,).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            TIMEOUT_MS,
            gio::Cancellable::NONE,
            move |res| {
                let battery = res
                    .ok()
                    .and_then(|r| parse_battery_props(&r.child_value(0)));
                let rerun = if let Ok(mut guard) = sys.cache.lock() {
                    guard.battery = Some(battery);
                    guard.upower_inflight = false;
                    std::mem::replace(&mut guard.upower_dirty, false)
                } else {
                    false
                };
                notify();
                if rerun {
                    sys.refresh_upower_async(notify);
                }
            },
        );
    }

    fn refresh_wifi_async(&self, notify: Rc<dyn Fn()>) {
        let Ok(mut guard) = self.cache.lock() else {
            return;
        };
        if guard.wifi_inflight {
            guard.wifi_dirty = true;
            return;
        }
        guard.wifi_inflight = true;
        guard.wifi_dirty = false;
        drop(guard);

        let sys = self.clone();
        let completed = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let mark = Arc::clone(&completed);
        let handle = glib::spawn_future_local(async move {
            let value = sys.fetch_wifi_future().await;
            mark.store(true, std::sync::atomic::Ordering::Release);
            let rerun = if let Ok(mut guard) = sys.cache.lock() {
                guard.wifi = Some(value);
                guard.wifi_inflight = false;
                guard.wifi_task = None;
                std::mem::replace(&mut guard.wifi_dirty, false)
            } else {
                false
            };
            notify();
            if rerun {
                sys.refresh_wifi_async(notify);
            }
        });
        if let Ok(mut guard) = self.cache.lock() {
            guard.wifi_task = Some(SupervisedLocalTask {
                handle: Some(handle),
                completed,
            });
        } else {
            let _aborted = SupervisedLocalTask {
                handle: Some(handle),
                completed,
            };
        }
    }

    async fn call_future(
        &self,
        dest: &str,
        path: &str,
        iface: &str,
        method: &str,
        args: Option<&Variant>,
    ) -> Option<Variant> {
        self.conn
            .call_future(
                Some(dest),
                path,
                iface,
                method,
                args,
                None,
                gio::DBusCallFlags::NONE,
                TIMEOUT_MS,
            )
            .await
            .ok()
    }

    async fn prop_future(
        &self,
        dest: &str,
        path: &str,
        iface: &str,
        name: &str,
    ) -> Option<Variant> {
        let r = self
            .call_future(dest, path, PROPS, "Get", Some(&(iface, name).to_variant()))
            .await?;
        r.child_value(0).as_variant()
    }

    async fn fetch_wifi_future(&self) -> Wifi {
        let Some(r) = self.call_future(NM, NM_PATH, NM, "GetDevices", None).await else {
            return Wifi::Absent;
        };
        let paths: Vec<String> = r.child_value(0).get().unwrap_or_default();
        let mut wifi_devices = Vec::new();
        for p in paths {
            let is_wifi = self
                .prop_future(
                    NM,
                    &p,
                    "org.freedesktop.NetworkManager.Device",
                    "DeviceType",
                )
                .await
                .and_then(|v| v.get::<u32>())
                == Some(2);
            if is_wifi {
                wifi_devices.push(p);
            }
        }
        if wifi_devices.is_empty() {
            return Wifi::Absent;
        }
        let enabled = self
            .prop_future(NM, NM_PATH, NM, "WirelessEnabled")
            .await
            .and_then(|v| v.get::<bool>())
            .unwrap_or(false);
        if !enabled {
            return Wifi::Off;
        }
        let mut network = None;
        for d in &wifi_devices {
            let Some(ap) = self
                .prop_future(
                    NM,
                    d,
                    "org.freedesktop.NetworkManager.Device.Wireless",
                    "ActiveAccessPoint",
                )
                .await
                .and_then(|v| v.get::<String>())
            else {
                continue;
            };
            if ap == "/" {
                continue;
            }
            if let Some(ssid) = self
                .prop_future(
                    NM,
                    &ap,
                    "org.freedesktop.NetworkManager.AccessPoint",
                    "Ssid",
                )
                .await
                .and_then(|v| v.get::<Vec<u8>>())
            {
                network = Some(String::from_utf8_lossy(&ssid).into_owned());
                break;
            }
        }
        Wifi::On { network }
    }

    /// Call `changed` whenever NetworkManager, BlueZ, power-profiles-daemon or UPower report a
    /// property change. Refreshes happen asynchronously without `call_sync` on the main thread,
    /// populating the shared cache before invoking `changed`.
    pub fn watch(&self, changed: impl Fn() + Clone + 'static) {
        if let Ok(mut guard) = self.cache.lock() {
            guard.watching = true;
        }
        let notify: Rc<dyn Fn()> = Rc::new(changed);
        // Warm all four caches asynchronously right away.
        self.refresh_wifi_async(Rc::clone(&notify));
        self.refresh_bluetooth_async(Rc::clone(&notify));
        self.refresh_ppd_async(Rc::clone(&notify));
        self.refresh_upower_async(Rc::clone(&notify));

        for dest in [NM, BLUEZ, PPD, UPOWER] {
            let sys = self.clone();
            let cb = Rc::clone(&notify);
            let id = self.conn.subscribe_to_signal(
                Some(dest),
                Some(PROPS),
                Some("PropertiesChanged"),
                None,
                None,
                gio::DBusSignalFlags::NONE,
                move |_| match dest {
                    NM => sys.refresh_wifi_async(Rc::clone(&cb)),
                    BLUEZ => sys.refresh_bluetooth_async(Rc::clone(&cb)),
                    PPD => sys.refresh_ppd_async(Rc::clone(&cb)),
                    UPOWER => sys.refresh_upower_async(Rc::clone(&cb)),
                    _ => cb(),
                },
            );
            // Held for the life of the process.
            std::mem::forget(id);
        }
    }
}

// ---- Volume and audio outputs (structured `pactl --format=json`, with wpctl fallback) ----

const SINK: &str = "@DEFAULT_AUDIO_SINK@";

/// `Volume: 0.55` or `Volume: 0.30 [MUTED]`.
pub fn parse_wpctl_volume(out: &str) -> Option<Volume> {
    let rest = out.trim().strip_prefix("Volume:")?.trim();
    let muted = rest.contains("[MUTED]");
    let f: f64 = rest.split_whitespace().next()?.parse().ok()?;
    Some(Volume::from_fraction(f, muted))
}

/// One audio output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sink {
    pub id: u32,
    pub name: String,
    /// The output sound plays on now.
    pub default: bool,
}

/// Parses audio outputs from structured `pactl --format=json info` and
/// `pactl --format=json list sinks` output. Malformed text yields an empty list, never a wrong
/// device.
pub fn parse_pactl_sinks(info: &str, sinks_json: &str) -> Vec<Sink> {
    let server = sound::parse(info, sinks_json, "[]", "[]");
    sound::sinks_from_server(&server)
}

/// Parses the default audio output's volume and mute state from structured
/// `pactl --format=json info` and `pactl --format=json list sinks` output.
pub fn parse_pactl_volume(info: &str, sinks_json: &str) -> Option<Volume> {
    let server = sound::parse(info, sinks_json, "[]", "[]");
    sound::volume_from_server(&server)
}

/// The audio outputs now, from structured `pactl --format=json`; none when unavailable.
pub fn sinks() -> Vec<Sink> {
    sound::cached_or_fresh_sinks()
}

/// Plays on output (or input) `id` from now on, without blocking the UI thread.
pub fn set_default_sink(id: u32) {
    sound::queue_default_sink(id);
}

/// Run a `wpctl` command as a fallback; a failure is logged.
pub(crate) fn run_wpctl(args: &[&str]) {
    if let Err(e) = Command::new("wpctl").args(args).status() {
        tracing::warn!("wpctl: {e}");
    }
}

pub fn volume() -> Option<Volume> {
    if let Some(v) = sound::cached_or_fresh_volume() {
        return Some(v);
    }
    let out = Command::new("wpctl")
        .args(["get-volume", SINK])
        .output()
        .ok()?;
    parse_wpctl_volume(&String::from_utf8_lossy(&out.stdout))
}

/// Sets the default audio output's master volume (`0..=100`), preserving any non-centred
/// left/right channel balance (#1406).
pub fn set_volume(percent: u8) {
    sound::queue_default_volume(percent);
}

pub fn toggle_mute() {
    sound::queue_toggle_mute();
}

#[cfg(test)]
mod tests {
    use super::*;

    const PACTL_INFO: &str = r#"{"default_sink_name":"alsa_output.pci.analog"}"#;
    const PACTL_SINKS: &str = r#"[
      {"index":1,"name":"auto_null","description":"Dummy Output","mute":false,"volume":{"mono":{"value_percent":"100%"}},"properties":{"object.id":"30"}},
      {"index":2,"name":"alsa_output.pci.analog","description":"Built-in Audio Analog Stereo","mute":false,"volume":{"front-left":{"value_percent":"40%"},"front-right":{"value_percent":"40%"}},"properties":{"object.id":"47"}},
      {"index":3,"name":"alsa_output.pci.hdmi","description":"HDMI / DisplayPort","mute":true,"volume":{"front-left":{"value_percent":"100%"}},"properties":{"object.id":"48"}}
    ]"#;

    #[test]
    fn pactl_sinks_reads_structured_json_and_marks_default() {
        let got = parse_pactl_sinks(PACTL_INFO, PACTL_SINKS);
        assert_eq!(
            got,
            [
                Sink {
                    id: 47,
                    name: "Built-in Audio Analog Stereo".into(),
                    default: true
                },
                Sink {
                    id: 48,
                    name: "HDMI / DisplayPort".into(),
                    default: false
                },
            ]
        );
    }

    #[test]
    fn pactl_sinks_falls_back_to_index_and_handles_invalid_json() {
        assert!(parse_pactl_sinks("", "").is_empty());
        assert!(parse_pactl_sinks("{", "not json").is_empty());
        let no_obj_id = r#"[{"index":9,"name":"usb.dac","description":"USB DAC","mute":false,"volume":{"mono":{"value_percent":"65%"}}}]"#;
        let got = parse_pactl_sinks(r#"{"default_sink_name":"usb.dac"}"#, no_obj_id);
        assert_eq!(
            got,
            [Sink {
                id: 9,
                name: "USB DAC".into(),
                default: true
            }]
        );
    }

    #[test]
    fn pactl_volume_reads_default_sink_and_clamps() {
        assert_eq!(
            parse_pactl_volume(PACTL_INFO, PACTL_SINKS),
            Some(Volume {
                percent: 40,
                muted: false
            })
        );
        assert_eq!(
            parse_pactl_volume(
                r#"{"default_sink_name":"alsa_output.pci.hdmi"}"#,
                PACTL_SINKS
            ),
            Some(Volume {
                percent: 100,
                muted: true
            })
        );
        assert_eq!(parse_pactl_volume("", "garbage"), None);
    }

    #[test]
    fn parses_wpctl() {
        assert_eq!(
            parse_wpctl_volume("Volume: 0.55\n"),
            Some(Volume {
                percent: 55,
                muted: false
            })
        );
        assert_eq!(
            parse_wpctl_volume("Volume: 0.30 [MUTED]"),
            Some(Volume {
                percent: 30,
                muted: true
            })
        );
        assert_eq!(parse_wpctl_volume("garbage"), None);
        // Over 100 % is clamped to what the slider shows.
        assert_eq!(
            parse_wpctl_volume("Volume: 1.50").map(|v| v.percent),
            Some(100)
        );
    }

    #[test]
    fn session_fallback_chain_handles_unset_xdg_session_id() {
        let lock_without_env = session_calls(
            SessionAction::Lock,
            None,
            Some("/org/freedesktop/login1/session/_32"),
        );
        assert_eq!(
            lock_without_env,
            vec![
                SessionCall {
                    path: "/org/freedesktop/login1/session/_32".into(),
                    iface: LOGIND_SESSION,
                    method: "Lock",
                    session_id: None,
                },
                SessionCall {
                    path: LOGIND_SESSION_AUTO.into(),
                    iface: LOGIND_SESSION,
                    method: "Lock",
                    session_id: None,
                },
                SessionCall {
                    path: LOGIND_PATH.into(),
                    iface: LOGIND_MANAGER,
                    method: "LockSessions",
                    session_id: None,
                },
            ]
        );

        let logout_without_pid = session_calls(SessionAction::LogOut, Some("   "), None);
        assert_eq!(
            logout_without_pid,
            vec![
                SessionCall {
                    path: LOGIND_SESSION_AUTO.into(),
                    iface: LOGIND_SESSION,
                    method: "Terminate",
                    session_id: None,
                },
                SessionCall {
                    path: LOGIND_USER_SELF.into(),
                    iface: LOGIND_USER,
                    method: "Terminate",
                    session_id: None,
                },
            ]
        );

        let lock_with_env = session_calls(SessionAction::Lock, Some("42"), None);
        assert_eq!(lock_with_env[0].method, "LockSession");
        assert_eq!(lock_with_env[0].session_id.as_deref(), Some("42"));
        assert_eq!(lock_with_env[1].path, LOGIND_SESSION_AUTO);
        assert_eq!(lock_with_env[2].method, "LockSessions");
    }
}
