//! Reading and changing the machine's state for the status group and quick settings. Edge code:
//! it talks D-Bus (GIO) and PipeWire's `wpctl`, and returns the model's plain readings
//! (`alder_shell_model::quick`). Every call is a short local request on the system bus, made when
//! a panel opens or something changed; nothing polls. A missing service is a reading of "absent",
//! never an error the user sees.

pub mod sound;
mod watch;
pub use watch::{VolumeWatch, is_output_event, watch_volume};

use std::process::Command;

use alder_shell_model::quick::{Battery, Bluetooth, Profile, Volume, Wifi};
use gio::prelude::*;
use glib::Variant;

const TIMEOUT_MS: i32 = 1500;
const NM: &str = "org.freedesktop.NetworkManager";
const BLUEZ: &str = "org.bluez";
const PPD: &str = "net.hadess.PowerProfiles";
const UPOWER: &str = "org.freedesktop.UPower";
const LOGIND: &str = "org.freedesktop.login1";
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

/// A connection to the system bus.
#[derive(Clone)]
pub struct System {
    conn: gio::DBusConnection,
}

impl System {
    pub fn connect() -> Option<System> {
        gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE)
            .ok()
            .map(|conn| System { conn })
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

    fn prop(&self, dest: &str, path: &str, iface: &str, name: &str) -> Option<Variant> {
        let r = self.call(dest, path, PROPS, "Get", Some(&(iface, name).to_variant()))?;
        r.child_value(0).as_variant()
    }

    fn set_prop(&self, dest: &str, path: &str, iface: &str, name: &str, value: &Variant) -> bool {
        self.call(
            dest,
            path,
            PROPS,
            "Set",
            Some(&(iface, name, value).to_variant()),
        )
        .is_some()
    }

    // ---- Wi-Fi (NetworkManager) ----

    fn wifi_devices(&self) -> Vec<String> {
        let Some(r) = self.call(
            NM,
            "/org/freedesktop/NetworkManager",
            NM,
            "GetDevices",
            None,
        ) else {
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

    pub fn wifi(&self) -> Wifi {
        let devices = self.wifi_devices();
        if devices.is_empty() {
            return Wifi::Absent;
        }
        let enabled = self
            .prop(NM, "/org/freedesktop/NetworkManager", NM, "WirelessEnabled")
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

    pub fn set_wifi(&self, on: bool) {
        self.set_prop(
            NM,
            "/org/freedesktop/NetworkManager",
            NM,
            "WirelessEnabled",
            &on.to_variant(),
        );
    }

    // ---- Bluetooth (BlueZ) ----

    pub fn bluetooth(&self) -> Bluetooth {
        let Some(r) = self.call(
            BLUEZ,
            "/",
            "org.freedesktop.DBus.ObjectManager",
            "GetManagedObjects",
            None,
        ) else {
            return Bluetooth::Absent;
        };
        let objects = r.child_value(0);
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

    pub fn set_bluetooth(&self, on: bool) {
        // The first adapter, as the readings use.
        if let Some(r) = self.call(
            BLUEZ,
            "/",
            "org.freedesktop.DBus.ObjectManager",
            "GetManagedObjects",
            None,
        ) {
            let objects = r.child_value(0);
            for i in 0..objects.n_children() {
                let entry = objects.child_value(i);
                let path: String = entry
                    .child_value(0)
                    .str()
                    .map(str::to_owned)
                    .unwrap_or_default();
                let ifaces = entry.child_value(1);
                if lookup(&ifaces, "org.bluez.Adapter1").is_some() {
                    self.set_prop(
                        BLUEZ,
                        &path,
                        "org.bluez.Adapter1",
                        "Powered",
                        &on.to_variant(),
                    );
                    return;
                }
            }
        }
    }

    // ---- Power mode (power-profiles-daemon) ----

    pub fn profile(&self) -> Option<Profile> {
        let v = self.prop(PPD, "/net/hadess/PowerProfiles", PPD, "ActiveProfile")?;
        Profile::from_id(v.str()?)
    }

    pub fn profiles_offered(&self) -> Vec<Profile> {
        let Some(v) = self.prop(PPD, "/net/hadess/PowerProfiles", PPD, "Profiles") else {
            return Vec::new();
        };
        (0..v.n_children())
            .filter_map(|i| {
                let d = v.child_value(i);
                let id = lookup(&d, "Profile")?;
                Profile::from_id(id.str()?)
            })
            .collect()
    }

    pub fn set_profile(&self, p: Profile) {
        self.set_prop(
            PPD,
            "/net/hadess/PowerProfiles",
            PPD,
            "ActiveProfile",
            &p.id().to_variant(),
        );
    }

    // ---- Battery (UPower) ----

    pub fn battery(&self) -> Option<Battery> {
        const DEV: &str = "/org/freedesktop/UPower/devices/DisplayDevice";
        const IFACE: &str = "org.freedesktop.UPower.Device";
        if !self.prop(UPOWER, DEV, IFACE, "IsPresent")?.get::<bool>()? {
            return None;
        }
        let pct = self.prop(UPOWER, DEV, IFACE, "Percentage")?.get::<f64>()?;
        let state = self.prop(UPOWER, DEV, IFACE, "State")?.get::<u32>()?;
        let charging = state == 1;
        let secs_prop = if charging {
            "TimeToFull"
        } else {
            "TimeToEmpty"
        };
        let secs = self
            .prop(UPOWER, DEV, IFACE, secs_prop)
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

    /// Whether this computer has a lid.
    pub fn has_lid(&self) -> bool {
        self.prop(UPOWER, "/org/freedesktop/UPower", UPOWER, "LidIsPresent")
            .and_then(|v| v.get::<bool>())
            .unwrap_or(false)
    }

    // ---- Session and power (logind) ----

    fn session_id() -> Option<String> {
        std::env::var("XDG_SESSION_ID").ok()
    }

    pub fn lock(&self) {
        if let Some(id) = Self::session_id() {
            self.call(
                LOGIND,
                "/org/freedesktop/login1",
                "org.freedesktop.login1.Manager",
                "LockSession",
                Some(&(id,).to_variant()),
            );
        }
    }

    pub fn log_out(&self) {
        if let Some(id) = Self::session_id() {
            self.call(
                LOGIND,
                "/org/freedesktop/login1",
                "org.freedesktop.login1.Manager",
                "TerminateSession",
                Some(&(id,).to_variant()),
            );
        }
    }

    pub fn suspend(&self) {
        self.call(
            LOGIND,
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
            "Suspend",
            Some(&(true,).to_variant()),
        );
    }

    pub fn reboot(&self) {
        self.call(
            LOGIND,
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
            "Reboot",
            Some(&(true,).to_variant()),
        );
    }

    pub fn power_off(&self) {
        self.call(
            LOGIND,
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
            "PowerOff",
            Some(&(true,).to_variant()),
        );
    }

    /// Call `changed` whenever NetworkManager, BlueZ, power-profiles-daemon or UPower report a
    /// property change. The callback re-reads; the signals only say that something moved.
    pub fn watch(&self, changed: impl Fn() + Clone + 'static) {
        for dest in [NM, BLUEZ, PPD, UPOWER] {
            let cb = changed.clone();
            let id = self.conn.subscribe_to_signal(
                Some(dest),
                Some(PROPS),
                Some("PropertiesChanged"),
                None,
                None,
                gio::DBusSignalFlags::NONE,
                move |_| cb(),
            );
            // Held for the life of the process.
            std::mem::forget(id);
        }
    }
}

// ---- Volume (PipeWire, through WirePlumber's wpctl) ----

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

/// The outputs in `wpctl status`: the lines of the "Sinks:" section, each
/// `│  *   47. Built-in Audio Analog Stereo  [vol: 0.40]` with `*` marking the default. Anything
/// that does not read so is skipped, so a changed layout is no outputs and not a wrong one.
pub fn parse_wpctl_sinks(status: &str) -> Vec<Sink> {
    let tree = |c: char| c.is_whitespace() || matches!(c, '│' | '├' | '└' | '─');
    let mut sinks = Vec::new();
    let mut inside = false;
    for line in status.lines() {
        let body = line.trim_start_matches(tree);
        if body.trim_end() == "Sinks:" {
            inside = true;
            continue;
        }
        if !inside {
            continue;
        }
        if body.trim().is_empty() || body.trim_end().ends_with(':') {
            break;
        }
        let (default, rest) = match body.strip_prefix('*') {
            Some(r) => (true, r.trim_start()),
            None => (false, body),
        };
        let Some((id, name)) = rest.split_once(". ") else {
            continue;
        };
        let Ok(id) = id.trim().parse::<u32>() else {
            continue;
        };
        let name = name.split("[vol").next().unwrap_or(name).trim();
        if !name.is_empty() {
            sinks.push(Sink {
                id,
                name: name.to_owned(),
                default,
            });
        }
    }
    sinks
}

/// The audio outputs now, through `wpctl`; none when it is not there.
pub fn sinks() -> Vec<Sink> {
    Command::new("wpctl")
        .arg("status")
        .output()
        .map(|o| parse_wpctl_sinks(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_default()
}

/// Plays on output `id` from now on.
pub fn set_default_sink(id: u32) {
    run(Command::new("wpctl")
        .args(["set-default", &id.to_string()])
        .status());
}

/// Run a `wpctl` command; a failure is logged, the panel re-reads the volume afterwards.
fn run(status: std::io::Result<std::process::ExitStatus>) {
    if let Err(e) = status {
        tracing::warn!("wpctl: {e}");
    }
}

/// PipeWire's raw value for 100 %, which `pactl` reads and writes.
const RAW_FULL: u64 = 65536;

/// The channels of `pactl get-sink-volume`, raw: each is the number before the first `/` of
/// `front-left: 36045 /  55% / -15.58 dB`. Text that does not read so is no channels.
fn parse_pactl_channels(out: &str) -> Vec<u32> {
    out.strip_prefix("Volume:")
        .and_then(|rest| rest.lines().next())
        .and_then(|line| {
            line.split(',')
                .map(|channel| {
                    let value = channel.split('/').next()?;
                    value.rsplit(':').next()?.trim().parse().ok()
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The channels that make the loudest `percent` and keep each one's share of it (#1406). `None`
/// when the channels are level, or all silent: then one value for all of them says the same.
fn scaled(channels: &[u32], percent: u8) -> Option<Vec<u32>> {
    let loudest = u64::from(*channels.iter().max()?);
    if loudest == 0 || channels.iter().all(|c| u64::from(*c) == loudest) {
        return None;
    }
    let target = u64::from(percent.min(100)) * RAW_FULL / 100;
    channels
        .iter()
        .map(|c| {
            let share = (u64::from(*c) * target + loudest / 2).checked_div(loudest)?;
            u32::try_from(share).ok()
        })
        .collect()
}

/// The default output's channels; none when the sound server does not answer.
fn channels() -> Vec<u32> {
    Command::new("pactl")
        .env("LC_ALL", "C")
        .args(["get-sink-volume", "@DEFAULT_SINK@"])
        .output()
        .map(|o| parse_pactl_channels(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_default()
}

/// The default output's volume: its loudest channel (`wpctl` alone reports the first, which an
/// uneven balance makes the wrong one) and its mute.
pub fn volume() -> Option<Volume> {
    let out = Command::new("wpctl")
        .args(["get-volume", SINK])
        .output()
        .ok()?;
    let mut volume = parse_wpctl_volume(&String::from_utf8_lossy(&out.stdout))?;
    if let Some(loudest) = channels().into_iter().max() {
        let fraction = f64::from(loudest) / RAW_FULL as f64;
        volume = Volume::from_fraction(fraction, volume.muted);
    }
    Some(volume)
}

/// Sets the default output's loudest channel to `percent`, keeping the balance.
pub fn set_volume(percent: u8) {
    if let Some(sides) = scaled(&channels(), percent) {
        run(Command::new("pactl")
            .args(["set-sink-volume", "@DEFAULT_SINK@"])
            .args(sides.iter().map(u32::to_string))
            .status());
        return;
    }
    let arg = format!("{:.2}", f64::from(percent.min(100)) / 100.0);
    run(Command::new("wpctl")
        .args(["set-volume", SINK, &arg])
        .status());
}

pub fn toggle_mute() {
    run(Command::new("wpctl")
        .args(["set-mute", SINK, "toggle"])
        .status());
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATUS: &str = "PipeWire 'pipewire-0' [1.4.9]\n\nAudio\n ├─ Devices:\n │      46. Built-in Audio                      [alsa]\n │\n ├─ Sinks:\n │  *   47. Built-in Audio Analog Stereo        [vol: 0.40]\n │      48. HDMI / DisplayPort                  [vol: 1.00 MUTED]\n │\n ├─ Sink endpoints:\n │\n └─ Streams:\n";

    #[test]
    fn the_outputs_are_read_from_the_sinks_section_only() {
        let got = parse_wpctl_sinks(STATUS);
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
    fn no_outputs_and_odd_text_are_no_outputs() {
        assert!(parse_wpctl_sinks("").is_empty());
        assert!(parse_wpctl_sinks("Audio\n ├─ Sinks:\n │\n").is_empty());
        assert!(parse_wpctl_sinks("Sinks:\n x. nonsense\n   . \n").is_empty());
    }

    #[test]
    fn the_channels_of_pactl_are_read_raw() {
        let out = "Volume: front-left: 36045 /  55% / -15.58 dB,   front-right: 17300 /  26% / -34.71 dB\n        balance -0.52\n";
        assert_eq!(parse_pactl_channels(out), [36045, 17300]);
        assert_eq!(
            parse_pactl_channels("Volume: mono: 65536 / 100% / 0.00 dB\n"),
            [65536]
        );
        assert!(parse_pactl_channels("").is_empty());
        assert!(parse_pactl_channels("Volume: front-left: x / 1%").is_empty());
    }

    proptest::proptest! {
        /// The loudest channel becomes what was asked; every other keeps its share of it, to the
        /// raw unit; level or silent channels are left to the one-value path.
        #[test]
        fn a_new_volume_keeps_the_balance(
            channels in proptest::collection::vec(0_u32..=98_304, 1..8),
            percent in 0_u8..=100,
        ) {
            let loudest = channels.iter().copied().max().unwrap_or(0);
            let level = loudest == 0 || channels.iter().all(|c| *c == loudest);
            match scaled(&channels, percent) {
                None => proptest::prop_assert!(level),
                Some(new) => {
                    proptest::prop_assert!(!level);
                    proptest::prop_assert_eq!(new.len(), channels.len());
                    let target = u64::from(percent) * RAW_FULL / 100;
                    proptest::prop_assert_eq!(new.iter().copied().max().map(u64::from), Some(target));
                    for (was, now) in channels.iter().zip(&new) {
                        let want = f64::from(*was) / f64::from(loudest) * target as f64;
                        proptest::prop_assert!((f64::from(*now) - want).abs() <= 0.5 + 1e-6);
                    }
                }
            }
        }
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
}
