//! KWin's input devices on the session bus (`org.kde.KWin.InputDevice`): the real
//! [`InputDevices`]. KWin keeps what is set here in `kcminputrc` itself, per device, so its own
//! page and ours agree (probe: `docs/evidence/config/2026-12-12-input-devices-probe.md`).

use std::collections::HashMap;

use alder_appearance_core::devices::{
    Defaults, Device, DeviceError, DeviceWrite, InputDevices, Prop,
};
use gio::prelude::*;
use glib::Variant;

pub const MANAGER_PATH: &str = "/org/kde/KWin/InputDevice";
const DEVICE: &str = "org.kde.KWin.InputDevice";
const MANAGER: &str = "org.kde.KWin.InputDeviceManager";
const PROPS: &str = "org.freedesktop.DBus.Properties";
const TIMEOUT_MS: i32 = 2000;

/// The devices of one compositor. `destination` is its bus name (`None` on a peer-to-peer
/// connection, as the tests have).
pub struct KwinDevices {
    conn: gio::DBusConnection,
    destination: Option<String>,
}

impl KwinDevices {
    pub fn new(conn: gio::DBusConnection, destination: Option<&str>) -> Self {
        Self {
            conn,
            destination: destination.map(str::to_owned),
        }
    }

    fn call(
        &self,
        path: &str,
        interface: &str,
        method: &str,
        args: Variant,
    ) -> Result<Variant, glib::Error> {
        self.conn.call_sync(
            self.destination.as_deref(),
            path,
            interface,
            method,
            Some(&args),
            None,
            gio::DBusCallFlags::NONE,
            TIMEOUT_MS,
            gio::Cancellable::NONE,
        )
    }

    fn all(&self, id: &str) -> Result<HashMap<String, Variant>, DeviceError> {
        let path = format!("{MANAGER_PATH}/{id}");
        let reply = self
            .call(&path, PROPS, "GetAll", (DEVICE,).to_variant())
            .map_err(|e| classify(id, &e))?;
        let (map,): (HashMap<String, Variant>,) = reply
            .get()
            .ok_or_else(|| DeviceError::Unavailable("GetAll answered oddly".into()))?;
        Ok(map)
    }

    /// The names of the devices KWin has.
    pub fn ids(&self) -> Result<Vec<String>, DeviceError> {
        let reply = self
            .call(
                MANAGER_PATH,
                PROPS,
                "Get",
                (MANAGER, "devicesSysNames").to_variant(),
            )
            .map_err(|e| DeviceError::Unavailable(e.to_string()))?;
        let (inner,): (Variant,) = reply
            .get()
            .ok_or_else(|| DeviceError::Unavailable("Get answered oddly".into()))?;
        let list = inner.get::<Vec<String>>().unwrap_or_default();
        Ok(list)
    }
}

fn classify(id: &str, e: &glib::Error) -> DeviceError {
    let text = e.to_string();
    if text.contains("UnknownObject") || text.contains("UnknownMethod") || text.contains("No such")
    {
        DeviceError::Gone(id.to_owned())
    } else {
        DeviceError::Unavailable(text)
    }
}

/// A [`Device`] from KWin's properties (missing ones read as false, 0 or absent).
pub fn device_from(id: &str, p: &HashMap<String, Variant>) -> Device {
    let b = |k: &str| p.get(k).and_then(Variant::get::<bool>).unwrap_or(false);
    let f = |k: &str| p.get(k).and_then(Variant::get::<f64>).unwrap_or(0.0);
    let text = |k: &str| {
        p.get(k)
            .and_then(Variant::get::<String>)
            .unwrap_or_default()
    };
    let number = |k: &str| p.get(k).and_then(Variant::get::<u32>).unwrap_or(0);
    Device {
        id: id.to_owned(),
        ident: format!(
            "{}|{}|{}",
            number("vendor"),
            number("product"),
            text("name")
        ),
        pointer: b("pointer"),
        touchpad: b("touchpad"),
        supports_left_handed: b("supportsLeftHanded"),
        supports_acceleration: b("supportsPointerAcceleration"),
        supports_flat: b("supportsPointerAccelerationProfileFlat"),
        supports_natural_scroll: b("supportsNaturalScroll"),
        supports_disable_while_typing: b("supportsDisableWhileTyping"),
        tap_fingers: p
            .get("tapFingerCount")
            .and_then(Variant::get::<i32>)
            .unwrap_or(0),
        left_handed: b("leftHanded"),
        acceleration: f("pointerAcceleration"),
        flat: b("pointerAccelerationProfileFlat"),
        tap_to_click: b("tapToClick"),
        natural_scroll: b("naturalScroll"),
        disable_while_typing: b("disableWhileTyping"),
        defaults: Defaults {
            left_handed: b("leftHandedEnabledByDefault"),
            acceleration: f("defaultPointerAcceleration"),
            flat: b("defaultPointerAccelerationProfileFlat"),
            tap_to_click: b("tapToClickEnabledByDefault"),
            natural_scroll: b("naturalScrollEnabledByDefault"),
            disable_while_typing: b("disableWhileTypingEnabledByDefault"),
        },
    }
}

/// The property and value of a write, as KWin names them.
fn property(p: &Prop) -> (&'static str, Variant) {
    match p {
        Prop::LeftHanded(v) => ("leftHanded", v.to_variant()),
        Prop::Acceleration(v) => ("pointerAcceleration", v.to_variant()),
        // The profiles are two flags; setting the flat one to false picks the adaptive one.
        Prop::Flat(v) => ("pointerAccelerationProfileFlat", v.to_variant()),
        Prop::TapToClick(v) => ("tapToClick", v.to_variant()),
        Prop::NaturalScroll(v) => ("naturalScroll", v.to_variant()),
        Prop::DisableWhileTyping(v) => ("disableWhileTyping", v.to_variant()),
    }
}

impl InputDevices for KwinDevices {
    fn list(&self) -> Result<Vec<Device>, DeviceError> {
        let mut out = Vec::new();
        for id in self.ids()? {
            match self.all(&id) {
                Ok(p) => out.push(device_from(&id, &p)),
                // Unplugged between the two calls.
                Err(DeviceError::Gone(_)) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(out)
    }

    fn apply(&self, w: &DeviceWrite) -> Result<(), DeviceError> {
        let (name, value) = property(&w.prop);
        let path = format!("{MANAGER_PATH}/{}", w.device);
        let mut writes = vec![(name, value)];
        if let Prop::Flat(flat) = w.prop {
            // KWin has the two profiles as separate flags: set the one that is now wanted.
            writes = vec![
                ("pointerAccelerationProfileFlat", flat.to_variant()),
                ("pointerAccelerationProfileAdaptive", (!flat).to_variant()),
            ];
        }
        for (name, value) in writes {
            self.call(&path, PROPS, "Set", (DEVICE, name, value).to_variant())
                .map_err(|e| classify(&w.device, &e))?;
        }
        Ok(())
    }
}
