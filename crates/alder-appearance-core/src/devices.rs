//! Pointers and touchpads (#669): what `input.toml` asks of each device, as property writes, and
//! the port that carries them out.
//!
//! libinput's settings are per device, and KWin exposes every device and its properties on the
//! session bus (probe: `docs/evidence/config/2026-12-12-input-devices-probe.md`). [`devices`] is a
//! total function from the `input` area and the devices' capabilities to the writes still needed:
//!
//! - only a key the person has set is applied (a key left at its default leaves the device's own
//!   choice, and whatever KWin's own page stored for it, alone);
//! - `"default"` of a three-way key writes nothing;
//! - touchpad keys go to touchpads and pointer keys to mice, never the other way round;
//! - a capability the device lacks gets no write;
//! - a value the device already has is not written again, so applying twice writes nothing.

use alder_config::Config;
use alder_config::areas::input;

/// The device's own defaults (what KWin reports as `default…` and `…EnabledByDefault`).
#[derive(Clone, Debug, PartialEq)]
pub struct Defaults {
    pub left_handed: bool,
    pub acceleration: f64,
    pub flat: bool,
    pub tap_to_click: bool,
    pub natural_scroll: bool,
    pub disable_while_typing: bool,
}

/// What a device is and can do, as KWin reports it, with its current values.
#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    /// KWin's name for it (`event5`).
    pub id: String,
    /// What makes it the same device when it comes back (name, vendor and product), which `id`
    /// does not: `event5` is handed out afresh at every plug.
    pub ident: String,
    pub pointer: bool,
    pub touchpad: bool,
    pub supports_left_handed: bool,
    pub supports_acceleration: bool,
    pub supports_flat: bool,
    pub supports_natural_scroll: bool,
    pub supports_disable_while_typing: bool,
    /// Fingers that tap (0: tapping is not supported).
    pub tap_fingers: i32,
    pub left_handed: bool,
    pub acceleration: f64,
    pub flat: bool,
    pub tap_to_click: bool,
    pub natural_scroll: bool,
    pub disable_while_typing: bool,
    pub defaults: Defaults,
}

impl Device {
    /// A pointer that is not a touchpad.
    pub fn is_mouse(&self) -> bool {
        self.pointer && !self.touchpad
    }
}

/// One property to set on one device.
#[derive(Clone, Debug, PartialEq)]
pub enum Prop {
    LeftHanded(bool),
    /// -1 to 1.
    Acceleration(f64),
    /// The flat profile (`true`) or the adaptive one (`false`).
    Flat(bool),
    TapToClick(bool),
    NaturalScroll(bool),
    DisableWhileTyping(bool),
}

/// A write for the device `device` (its [`Device::id`]).
#[derive(Clone, Debug, PartialEq)]
pub struct DeviceWrite {
    pub device: String,
    pub prop: Prop,
}

/// `"on"` and `"off"` of a three-way key; `"default"` (or anything else) is `None`.
fn three(config: &Config, key: &alder_config::Key) -> Option<bool> {
    match config.text(key).as_str() {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}

/// The keys of `input.toml` that [`devices`] applies, by path.
const KEYS: [&str; 7] = [
    "pointer.left_handed",
    "pointer.speed",
    "pointer.acceleration",
    "touchpad.speed",
    "touchpad.tap_to_click",
    "touchpad.natural_scrolling",
    "touchpad.disable_while_typing",
];

/// What `input` sets for `key`: `None` if the person did not set it (or left a three-way key at
/// `"default"`).
fn configured(input: &Config, key: &str) -> Option<Prop> {
    let given = |k: &alder_config::Key| input.origin(k) != alder_config::Origin::Default;
    match key {
        "pointer.left_handed" => {
            given(&input::LEFT_HANDED).then(|| Prop::LeftHanded(input.bool(&input::LEFT_HANDED)))
        }
        "pointer.speed" => given(&input::POINTER_SPEED)
            .then(|| Prop::Acceleration(input.num(&input::POINTER_SPEED).clamp(-1.0, 1.0))),
        "pointer.acceleration" => given(&input::POINTER_ACCELERATION)
            .then(|| Prop::Flat(input.text(&input::POINTER_ACCELERATION) == "flat")),
        "touchpad.speed" => given(&input::TOUCHPAD_SPEED)
            .then(|| Prop::Acceleration(input.num(&input::TOUCHPAD_SPEED).clamp(-1.0, 1.0))),
        "touchpad.tap_to_click" => three(input, &input::TAP_TO_CLICK).map(Prop::TapToClick),
        "touchpad.natural_scrolling" => {
            three(input, &input::NATURAL_SCROLLING).map(Prop::NaturalScroll)
        }
        "touchpad.disable_while_typing" => {
            three(input, &input::DISABLE_WHILE_TYPING).map(Prop::DisableWhileTyping)
        }
        _ => None,
    }
}

/// The keys Alder sets for `input`: what to remember, so a key that later goes away is reverted.
pub fn managed(input: &Config) -> std::collections::BTreeSet<String> {
    KEYS.iter()
        .filter(|k| configured(input, k).is_some())
        .map(|k| (*k).to_owned())
        .collect()
}

/// The device's default for what `key` sets, and whether `d` can take `key` at all.
fn applicable(d: &Device, key: &str) -> Option<Prop> {
    let mouse = d.is_mouse();
    let df = &d.defaults;
    match key {
        "pointer.left_handed" if mouse && d.supports_left_handed => {
            Some(Prop::LeftHanded(df.left_handed))
        }
        "pointer.speed" if mouse && d.supports_acceleration => {
            Some(Prop::Acceleration(df.acceleration))
        }
        "pointer.acceleration" if mouse && d.supports_flat => Some(Prop::Flat(df.flat)),
        "touchpad.speed" if d.touchpad && d.supports_acceleration => {
            Some(Prop::Acceleration(df.acceleration))
        }
        "touchpad.tap_to_click" if d.touchpad && d.tap_fingers > 0 => {
            Some(Prop::TapToClick(df.tap_to_click))
        }
        "touchpad.natural_scrolling" if d.touchpad && d.supports_natural_scroll => {
            Some(Prop::NaturalScroll(df.natural_scroll))
        }
        "touchpad.disable_while_typing" if d.touchpad && d.supports_disable_while_typing => {
            Some(Prop::DisableWhileTyping(df.disable_while_typing))
        }
        _ => None,
    }
}

/// The writes `input` asks for that `devices` do not already have. `previous` is what
/// [`managed`] said of the configuration applied before: a key in it that `input` no longer sets
/// goes back to the device's default. Keys Alder never set are never touched.
pub fn devices(
    input: &Config,
    previous: &std::collections::BTreeSet<String>,
    devices: &[Device],
) -> Vec<DeviceWrite> {
    let mut out = Vec::new();
    for d in devices {
        for key in KEYS {
            let Some(default) = applicable(d, key) else {
                continue;
            };
            let prop = match configured(input, key) {
                Some(p) => p,
                None if remembers(previous, key, d) => default,
                None => continue,
            };
            if !has(d, &prop) {
                out.push(DeviceWrite {
                    device: d.id.clone(),
                    prop,
                });
            }
        }
    }
    out
}

/// Whether `previous` says Alder set `key`, on every device (an older record) or on `d`.
fn remembers(previous: &std::collections::BTreeSet<String>, key: &str, d: &Device) -> bool {
    previous.contains(key) || previous.contains(&format!("{key}@{}", d.ident))
}

/// What to remember after applying `input` to `devices`: each key it sets, on each device that
/// took it, as `key@ident`. A device that is not here keeps its old entries: KWin remembers
/// what was written to it and gives it back when it returns, so a key removed meanwhile must
/// still be reverted then.
pub fn remembered(
    input: &Config,
    previous: &std::collections::BTreeSet<String>,
    devices: &[Device],
) -> std::collections::BTreeSet<String> {
    let mut out: std::collections::BTreeSet<String> = previous
        .iter()
        .filter(|e| {
            e.split_once('@')
                .is_some_and(|(_, ident)| !devices.iter().any(|d| d.ident == ident))
        })
        .cloned()
        .collect();
    for d in devices {
        for key in KEYS {
            if applicable(d, key).is_some() && configured(input, key).is_some() {
                out.insert(format!("{key}@{}", d.ident));
            }
        }
    }
    out
}

/// Whether `d` already has the value `p` would set.
fn has(d: &Device, p: &Prop) -> bool {
    match p {
        Prop::LeftHanded(v) => d.left_handed == *v,
        Prop::Acceleration(v) => (d.acceleration - v).abs() < 1e-6,
        Prop::Flat(v) => d.flat == *v,
        Prop::TapToClick(v) => d.tap_to_click == *v,
        Prop::NaturalScroll(v) => d.natural_scroll == *v,
        Prop::DisableWhileTyping(v) => d.disable_while_typing == *v,
    }
}

/// Why the compositor said no.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeviceError {
    /// The device is gone (unplugged since it was listed).
    Gone(String),
    /// The compositor is not there or did not answer.
    Unavailable(String),
}

/// The compositor's input devices.
///
/// Contract: `list` reports every pointer and touchpad (and may report other devices, which
/// [`devices`] ignores). `apply` sets one property; a property the device does not support is
/// accepted and changes nothing (KWin's behaviour); a device that is gone is
/// [`DeviceError::Gone`]. A value outside a property's range is clamped by the compositor.
pub trait InputDevices {
    fn list(&self) -> Result<Vec<Device>, DeviceError>;
    fn apply(&self, write: &DeviceWrite) -> Result<(), DeviceError>;
}

/// Apply what `input` asks for (and revert what `previous` set and `input` no longer does);
/// returns how many writes were made. A device that went away between listing and writing is
/// skipped; any other error stops and is returned.
pub fn apply_all(
    port: &dyn InputDevices,
    input: &Config,
    previous: &std::collections::BTreeSet<String>,
) -> Result<usize, DeviceError> {
    apply_remembering(port, input, previous).map(|(n, _)| n)
}

/// [`apply_all`], and what to remember of it for the next time ([`remembered`]).
pub fn apply_remembering(
    port: &dyn InputDevices,
    input: &Config,
    previous: &std::collections::BTreeSet<String>,
) -> Result<(usize, std::collections::BTreeSet<String>), DeviceError> {
    let present = port.list()?;
    let mut done = 0usize;
    for w in devices(input, previous, &present) {
        match port.apply(&w) {
            Ok(()) => done = done.saturating_add(1),
            Err(DeviceError::Gone(_)) => {}
            Err(e) => return Err(e),
        }
    }
    Ok((done, remembered(input, previous, &present)))
}

/// An in-memory set of devices that behaves as the contract says.
#[derive(Default)]
pub struct FakeDevices {
    devices: std::cell::RefCell<Vec<Device>>,
}

impl FakeDevices {
    pub fn new(devices: Vec<Device>) -> Self {
        Self {
            devices: std::cell::RefCell::new(devices),
        }
    }

    pub fn plug(&self, d: Device) {
        self.devices.borrow_mut().push(d);
    }

    pub fn unplug(&self, id: &str) {
        self.devices.borrow_mut().retain(|d| d.id != id);
    }
}

impl InputDevices for FakeDevices {
    fn list(&self) -> Result<Vec<Device>, DeviceError> {
        Ok(self.devices.borrow().clone())
    }

    fn apply(&self, w: &DeviceWrite) -> Result<(), DeviceError> {
        let mut all = self.devices.borrow_mut();
        let d = all
            .iter_mut()
            .find(|d| d.id == w.device)
            .ok_or_else(|| DeviceError::Gone(w.device.clone()))?;
        match w.prop {
            Prop::LeftHanded(v) if d.supports_left_handed => d.left_handed = v,
            Prop::Acceleration(v) if d.supports_acceleration => {
                d.acceleration = v.clamp(-1.0, 1.0);
            }
            Prop::Flat(v) if d.supports_flat => d.flat = v,
            Prop::TapToClick(v) if d.tap_fingers > 0 => d.tap_to_click = v,
            Prop::NaturalScroll(v) if d.supports_natural_scroll => d.natural_scroll = v,
            Prop::DisableWhileTyping(v) if d.supports_disable_while_typing => {
                d.disable_while_typing = v;
            }
            // Not supported by this device: accepted, nothing changes.
            Prop::LeftHanded(_)
            | Prop::Acceleration(_)
            | Prop::Flat(_)
            | Prop::TapToClick(_)
            | Prop::NaturalScroll(_)
            | Prop::DisableWhileTyping(_) => {}
        }
        Ok(())
    }
}

/// A mouse with every capability, for tests and fakes.
pub fn sample_mouse(id: &str) -> Device {
    Device {
        id: id.to_owned(),
        ident: format!("sample {id}"),
        pointer: true,
        touchpad: false,
        supports_left_handed: true,
        supports_acceleration: true,
        supports_flat: true,
        supports_natural_scroll: true,
        supports_disable_while_typing: false,
        tap_fingers: 0,
        left_handed: false,
        acceleration: 0.0,
        flat: false,
        tap_to_click: false,
        natural_scroll: false,
        disable_while_typing: false,
        defaults: Defaults {
            left_handed: false,
            acceleration: 0.0,
            flat: false,
            tap_to_click: false,
            natural_scroll: false,
            disable_while_typing: false,
        },
    }
}

/// A touchpad with every capability, for tests and fakes.
pub fn sample_touchpad(id: &str) -> Device {
    Device {
        touchpad: true,
        supports_disable_while_typing: true,
        tap_fingers: 3,
        ..sample_mouse(id)
    }
}

/// The suite every [`InputDevices`] passes. `make` returns a port holding one mouse `m` and one
/// touchpad `t` (both [`sample_mouse`] and [`sample_touchpad`], fresh), and a closure that plugs
/// in another mouse by id.
pub fn conformance<P: InputDevices>(
    make: impl Fn() -> (P, Box<dyn Fn(&str)>),
) -> Result<(), String> {
    use alder_config::areas::input::SCHEMA;
    use alder_config::{Layer, Source, resolve};
    let (port, plug) = make();
    let ids = |p: &P| -> Result<Vec<String>, String> {
        p.list()
            .map(|l| l.into_iter().map(|d| d.id).collect())
            .map_err(|e| format!("list: {e:?}"))
    };
    let ids0 = ids(&port)?;
    if !(ids0.contains(&"m".to_owned()) && ids0.contains(&"t".to_owned())) {
        return Err(format!("the devices are not listed: {ids0:?}"));
    }
    let text = "[pointer]\nleft_handed = true\nspeed = 0.5\nacceleration = \"flat\"\n[touchpad]\ntap_to_click = \"on\"\nnatural_scrolling = \"on\"\ndisable_while_typing = \"off\"\nspeed = -0.25\n";
    let (config, _) = resolve(
        &SCHEMA,
        &[Layer {
            source: Source::User,
            text,
        }],
    );
    let none = std::collections::BTreeSet::new();
    let n = apply_all(&port, &config, &none).map_err(|e| format!("apply: {e:?}"))?;
    if n == 0 {
        return Err("nothing was written".into());
    }
    let after = port.list().map_err(|e| format!("list: {e:?}"))?;
    let get = |id: &str| after.iter().find(|d| d.id == id).cloned();
    let (Some(m), Some(t)) = (get("m"), get("t")) else {
        return Err("a device disappeared".into());
    };
    if !(m.left_handed && m.flat && (m.acceleration - 0.5).abs() < 1e-6) {
        return Err(format!("the mouse did not take its settings: {m:?}"));
    }
    if m.tap_to_click || m.natural_scroll {
        return Err("touchpad keys reached a mouse".into());
    }
    if !(t.tap_to_click
        && t.natural_scroll
        && !t.disable_while_typing
        && (t.acceleration + 0.25).abs() < 1e-6)
    {
        return Err(format!("the touchpad did not take its settings: {t:?}"));
    }
    if t.left_handed {
        return Err("a mouse key reached a touchpad".into());
    }
    let again = apply_all(&port, &config, &none).map_err(|e| format!("apply: {e:?}"))?;
    if again != 0 {
        return Err(format!("a second apply wrote {again} properties"));
    }
    // A device plugged in later gets the settings when it is applied.
    plug("m2");
    apply_all(&port, &config, &none).map_err(|e| format!("apply: {e:?}"))?;
    let late = port
        .list()
        .map_err(|e| format!("list: {e:?}"))?
        .into_iter()
        .find(|d| d.id == "m2");
    if !late.is_some_and(|d| d.left_handed) {
        return Err("a device plugged in later did not get the settings".into());
    }
    // A key that goes away reverts to the device's default; one Alder never set is not touched.
    let (empty, _) = resolve(&SCHEMA, &[]);
    port.apply(&DeviceWrite {
        device: "t".into(),
        prop: Prop::Acceleration(0.1),
    })
    .map_err(|e| format!("apply: {e:?}"))?;
    let reverted =
        apply_all(&port, &empty, &managed(&config)).map_err(|e| format!("apply: {e:?}"))?;
    if reverted == 0 {
        return Err("a removed key was not reverted".into());
    }
    let back = port.list().map_err(|e| format!("list: {e:?}"))?;
    let m = back.iter().find(|d| d.id == "m").cloned();
    if !m.is_some_and(|m| !m.left_handed && !m.flat && m.acceleration.abs() < 1e-6) {
        return Err("the mouse did not go back to its defaults".into());
    }
    // A device that is gone is reported as gone.
    let gone = DeviceWrite {
        device: "nope".into(),
        prop: Prop::LeftHanded(true),
    };
    if !matches!(port.apply(&gone), Err(DeviceError::Gone(_))) {
        return Err("a write to an unknown device was not Gone".into());
    }
    Ok(())
}
