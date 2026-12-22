//! The real [`NetworkPort`]: NetworkManager over the system bus, the one quick settings' Wi-Fi
//! tile reads and switches (`alder-system`). ModemManager gives the modem's signal, and `nmcli`
//! imports a VPN file with NetworkManager's own importers.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use alder_settings_model::network::{
    JoinOutcome, Link, Modem, Network, NetworkCommand, NetworkEvent, NetworkHeard, NetworkPort,
    Password, ProfileId, Radio, Saved, Security, Signal, Ssid, Vpn, Wired,
};
use alder_system::System;
use libadwaita::gio::{self, prelude::*};
use libadwaita::glib::{self, Variant, variant::ObjectPath};

const NM: &str = "org.freedesktop.NetworkManager";
const NM_PATH: &str = "/org/freedesktop/NetworkManager";
const SETTINGS_PATH: &str = "/org/freedesktop/NetworkManager/Settings";
const SETTINGS: &str = "org.freedesktop.NetworkManager.Settings";
const CONNECTION: &str = "org.freedesktop.NetworkManager.Settings.Connection";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const WIRED: &str = "org.freedesktop.NetworkManager.Device.Wired";
const WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const ACCESS_POINT: &str = "org.freedesktop.NetworkManager.AccessPoint";
const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
const MM: &str = "org.freedesktop.ModemManager1";
const PROPS: &str = "org.freedesktop.DBus.Properties";
const TIMEOUT_MS: i32 = 5000;

/// `NMDeviceType`.
const ETHERNET: u32 = 1;
const WIFI: u32 = 2;
const MODEM: u32 = 8;
/// `NMDeviceState`.
const UNMANAGED: u32 = 10;
const NEED_AUTH: u32 = 60;
const FAILED: u32 = 120;
const ACTIVATED: u32 = 100;
/// `NMActiveConnectionState`.
const UP: u32 = 2;
const DOWN: u32 = 4;

/// How often a connection on its way is looked at, and how often at most.
const POLL: Duration = Duration::from_millis(400);
const POLLS: u32 = 120;

type Settings = HashMap<String, HashMap<String, Variant>>;

/// Hands an event back to the page.
pub type Answer = Rc<dyn Fn(NetworkEvent)>;

/// Why each active connection last changed state, from its signal.
type Reasons = Rc<RefCell<HashMap<String, u32>>>;

/// The machine's network.
pub struct Machine {
    system: System,
    bus: gio::DBusConnection,
    reasons: Reasons,
}

fn object(path: &str) -> Option<ObjectPath> {
    ObjectPath::try_from(path.to_owned()).ok()
}

/// The object paths of an `ao`.
fn paths(array: &Variant) -> Vec<String> {
    (0..array.n_children())
        .filter_map(|i| array.child_value(i).str().map(str::to_owned))
        .collect()
}

fn link(state: u32) -> Link {
    match state {
        UP => Link::On,
        1 => Link::Connecting,
        _ => Link::Off,
    }
}

/// What an access point's flags ask for (`NM80211ApFlags`, `NM80211ApSecurityFlags`).
fn security(flags: u32, wpa: u32, rsn: u32) -> Security {
    const PRIVACY: u32 = 0x1;
    const PSK: u32 = 0x100;
    const EIGHT_O_2_1X: u32 = 0x200;
    const SAE: u32 = 0x400;
    const OWE: u32 = 0x800 | 0x1000;
    let either = wpa | rsn;
    if either & PSK != 0 {
        Security::Password { sae: false }
    } else if either & SAE != 0 {
        Security::Password { sae: true }
    } else if either & EIGHT_O_2_1X != 0 {
        Security::Enterprise
    } else if either & OWE != 0 {
        Security::Enhanced
    } else if flags & PRIVACY != 0 {
        Security::Wep
    } else {
        Security::Open
    }
}

/// What a VPN that would not connect says (`NMActiveConnectionStateReason`).
fn reason_words(reason: Option<u32>) -> &'static str {
    match reason {
        Some(3) => "the network went away.",
        Some(4) => "the VPN service stopped.",
        Some(5) => "the server gave no usable address.",
        Some(6) => "the server did not answer in time.",
        Some(7 | 8) => "the VPN service did not start.",
        Some(9) => "no password or key was given.",
        Some(10) => "the server rejected the login.",
        Some(12) => "something it needs did not start.",
        Some(_) | None => "NetworkManager gave no reason.",
    }
}

fn text_of(settings: &Settings, group: &str, key: &str) -> Option<String> {
    settings.get(group)?.get(key)?.str().map(str::to_owned)
}

/// A saved profile, as the page needs it.
struct Profile {
    path: String,
    kind: String,
    name: String,
    ssid: Option<Ssid>,
    autoconnect: bool,
    service: Option<String>,
}

/// A live connection.
struct Live {
    path: String,
    profile: String,
    state: u32,
}

impl Machine {
    /// The system bus, if there is one.
    pub fn connect() -> Option<Self> {
        let system = System::connect()?;
        let bus = gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE).ok()?;
        let reasons = Reasons::default();
        let heard = Rc::clone(&reasons);
        let subscription = bus.subscribe_to_signal(
            Some(NM),
            Some(ACTIVE),
            Some("StateChanged"),
            None,
            None,
            gio::DBusSignalFlags::NONE,
            move |signal| {
                if let Some((_, reason)) = signal.parameters.get::<(u32, u32)>() {
                    heard
                        .borrow_mut()
                        .insert(signal.object_path.to_owned(), reason);
                }
            },
        );
        // Held for the life of the process.
        std::mem::forget(subscription);
        Some(Self {
            system,
            bus,
            reasons,
        })
    }

    /// Calls `changed` when NetworkManager (or anything else `alder-system` watches) moves.
    pub fn watch(&self, changed: impl Fn() + Clone + 'static) {
        self.system.watch(changed);
    }

    fn call(
        &self,
        dest: &str,
        path: &str,
        iface: &str,
        method: &str,
        args: Option<&Variant>,
    ) -> Result<Variant, glib::Error> {
        self.bus.call_sync(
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
    }

    fn done(&self, path: &str, iface: &str, method: &str, args: Option<&Variant>) {
        if let Err(error) = self.call(NM, path, iface, method, args) {
            tracing::warn!(%error, method, "NetworkManager refused");
        }
    }

    fn prop(&self, dest: &str, path: &str, iface: &str, name: &str) -> Option<Variant> {
        let reply = self
            .call(dest, path, PROPS, "Get", Some(&(iface, name).to_variant()))
            .ok()?;
        reply.child_value(0).as_variant()
    }

    fn number(&self, path: &str, iface: &str, name: &str) -> Option<u32> {
        self.prop(NM, path, iface, name)?.get::<u32>()
    }

    fn flag(&self, path: &str, iface: &str, name: &str) -> Option<bool> {
        self.prop(NM, path, iface, name)?.get::<bool>()
    }

    fn pointer(&self, path: &str, iface: &str, name: &str) -> Option<String> {
        let value = self.prop(NM, path, iface, name)?;
        value.str().filter(|p| *p != "/").map(str::to_owned)
    }

    fn devices(&self) -> Vec<(String, u32)> {
        let Ok(reply) = self.call(NM, NM_PATH, NM, "GetDevices", None) else {
            return Vec::new();
        };
        paths(&reply.child_value(0))
            .into_iter()
            .filter_map(|path| {
                let kind = self.number(&path, DEVICE, "DeviceType")?;
                (self.number(&path, DEVICE, "State")? > UNMANAGED).then_some((path, kind))
            })
            .collect()
    }

    fn device(&self, kind: u32) -> Option<String> {
        self.devices()
            .into_iter()
            .find(|(_, k)| *k == kind)
            .map(|(path, _)| path)
    }

    fn settings_of(&self, path: &str) -> Option<Settings> {
        let reply = self.call(NM, path, CONNECTION, "GetSettings", None).ok()?;
        reply.child_value(0).get::<Settings>()
    }

    fn profiles(&self) -> Vec<Profile> {
        let Ok(reply) = self.call(NM, SETTINGS_PATH, SETTINGS, "ListConnections", None) else {
            return Vec::new();
        };
        paths(&reply.child_value(0))
            .into_iter()
            .filter_map(|path| {
                let settings = self.settings_of(&path)?;
                Some(Profile {
                    kind: text_of(&settings, "connection", "type")?,
                    name: text_of(&settings, "connection", "id")?,
                    ssid: settings
                        .get("802-11-wireless")
                        .and_then(|w| w.get("ssid")?.get::<Vec<u8>>())
                        .map(Ssid),
                    autoconnect: settings
                        .get("connection")
                        .and_then(|c| c.get("autoconnect")?.get::<bool>())
                        .unwrap_or(true),
                    service: text_of(&settings, "vpn", "service-type"),
                    path,
                })
            })
            .collect()
    }

    fn live(&self) -> Vec<Live> {
        let Some(list) = self.prop(NM, NM_PATH, NM, "ActiveConnections") else {
            return Vec::new();
        };
        paths(&list)
            .into_iter()
            .filter_map(|path| {
                Some(Live {
                    profile: self.pointer(&path, ACTIVE, "Connection")?,
                    state: self.number(&path, ACTIVE, "State")?,
                    path,
                })
            })
            .collect()
    }

    fn address(&self, active: &str) -> Option<String> {
        let config = self.pointer(active, ACTIVE, "Ip4Config")?;
        let data = self.prop(
            NM,
            &config,
            "org.freedesktop.NetworkManager.IP4Config",
            "AddressData",
        )?;
        let first = (data.n_children() > 0).then(|| data.child_value(0))?;
        first
            .get::<HashMap<String, Variant>>()?
            .get("address")?
            .str()
            .map(str::to_owned)
    }

    fn wired(&self, devices: &[(String, u32)]) -> Option<Wired> {
        let all: Vec<Wired> = devices
            .iter()
            .filter(|(_, kind)| *kind == ETHERNET)
            .map(|(path, _)| {
                let state = self.number(path, DEVICE, "State").unwrap_or(0);
                if state == ACTIVATED {
                    let speed = self.number(path, WIRED, "Speed").filter(|s| *s > 0);
                    Wired::Connected { speed }
                } else if self.flag(path, WIRED, "Carrier") != Some(true) {
                    Wired::Unplugged
                } else if (40..ACTIVATED).contains(&state) {
                    Wired::Connecting
                } else {
                    Wired::Idle
                }
            })
            .collect();
        // With more than one port, the one that is connected speaks for the row.
        all.iter()
            .find(|w| matches!(w, Wired::Connected { .. }))
            .or_else(|| all.first())
            .copied()
    }

    fn radio(&self, devices: &[(String, u32)], profiles: &[Profile], live: &[Live]) -> Radio {
        let wifi: Vec<&String> = devices
            .iter()
            .filter(|(_, kind)| *kind == WIFI)
            .map(|(path, _)| path)
            .collect();
        if wifi.is_empty() {
            return Radio::Absent;
        }
        if self.flag(NM_PATH, NM, "WirelessEnabled") != Some(true) {
            return Radio::Off;
        }
        let mut networks: Vec<Network> = Vec::new();
        for device in wifi {
            let active = self.pointer(device, WIRELESS, "ActiveAccessPoint");
            let connected = self.number(device, DEVICE, "State") == Some(ACTIVATED);
            let points = self
                .prop(NM, device, WIRELESS, "AccessPoints")
                .map_or_else(Vec::new, |list| paths(&list));
            for point in points {
                let Some(ssid) = self
                    .prop(NM, &point, ACCESS_POINT, "Ssid")
                    .and_then(|v| v.get::<Vec<u8>>())
                else {
                    continue;
                };
                if ssid.iter().all(|b| *b == 0) {
                    continue;
                }
                let ssid = Ssid(ssid);
                let strength = self
                    .prop(NM, &point, ACCESS_POINT, "Strength")
                    .and_then(|v| v.get::<u8>())
                    .unwrap_or(0);
                let read = |name| self.number(&point, ACCESS_POINT, name).unwrap_or(0);
                let security = security(read("Flags"), read("WpaFlags"), read("RsnFlags"));
                let saved = profiles
                    .iter()
                    .find(|p| p.ssid.as_ref() == Some(&ssid))
                    .map(|p| p.path.clone());
                let here = active.as_deref() == Some(point.as_str());
                let joining = saved.as_ref().is_some_and(|profile| {
                    live.iter().any(|l| &l.profile == profile && l.state == 1)
                });
                let found = Network {
                    link: if here && connected {
                        Link::On
                    } else if joining {
                        Link::Connecting
                    } else {
                        Link::Off
                    },
                    signal: Signal::of(strength),
                    security,
                    saved: saved.map(ProfileId),
                    ssid,
                };
                // One row for a name, however many access points carry it.
                match networks.iter_mut().find(|n| n.ssid == found.ssid) {
                    Some(n) => {
                        n.signal = n.signal.max(found.signal);
                        if found.link != Link::Off {
                            n.link = found.link;
                        }
                    }
                    None => networks.push(found),
                }
            }
        }
        Radio::On(networks)
    }

    fn modem(&self, devices: &[(String, u32)]) -> Option<Modem> {
        let (path, _) = devices.iter().find(|(_, kind)| *kind == MODEM)?;
        let state = self.number(path, DEVICE, "State")?;
        let signal = self
            .prop(NM, path, DEVICE, "Udi")
            .and_then(|udi| udi.str().map(str::to_owned))
            .and_then(|modem| {
                self.prop(
                    MM,
                    &modem,
                    "org.freedesktop.ModemManager1.Modem",
                    "SignalQuality",
                )
            })
            .and_then(|quality| quality.get::<(u32, bool)>())
            .map(|(percent, _)| Signal::of(u8::try_from(percent).unwrap_or(100)));
        Some(Modem {
            on: self.flag(NM_PATH, NM, "WwanEnabled") == Some(true),
            link: if state == ACTIVATED {
                Link::On
            } else if (40..ACTIVATED).contains(&state) {
                Link::Connecting
            } else {
                Link::Off
            },
            signal,
        })
    }

    /// Asks the radio to look around.
    pub fn scan(&self) {
        if let Some(device) = self.device(WIFI) {
            let options: HashMap<String, Variant> = HashMap::new();
            let asked = self.call(
                NM,
                &device,
                WIRELESS,
                "RequestScan",
                Some(&(options,).to_variant()),
            );
            if let Err(error) = asked {
                // Refused while a scan is already running, which is as good.
                tracing::debug!(%error, "no scan now");
            }
        }
    }

    /// The access point that carries `ssid` loudest, or `/`.
    fn point(&self, device: &str, ssid: &Ssid) -> String {
        self.prop(NM, device, WIRELESS, "AccessPoints")
            .map_or_else(Vec::new, |list| paths(&list))
            .into_iter()
            .filter(|p| {
                self.prop(NM, p, ACCESS_POINT, "Ssid")
                    .and_then(|v| v.get::<Vec<u8>>())
                    .is_some_and(|s| s == ssid.0)
            })
            .max_by_key(|p| {
                self.prop(NM, p, ACCESS_POINT, "Strength")
                    .and_then(|v| v.get::<u8>())
            })
            .unwrap_or_else(|| "/".to_owned())
    }

    /// Makes the profile and activates it: the profile's path and the active connection's.
    fn add_and_activate(
        &self,
        ssid: &Ssid,
        security: Security,
        hidden: bool,
        password: Option<&Password>,
    ) -> Option<(String, String)> {
        let device = self.device(WIFI)?;
        let mut settings = Settings::new();
        let mut wireless = HashMap::from([("ssid".to_owned(), ssid.0.to_variant())]);
        if hidden {
            wireless.insert("hidden".to_owned(), true.to_variant());
        }
        settings.insert("802-11-wireless".to_owned(), wireless);
        let secret = password.map(|p| p.0.to_variant());
        let protection = match (security, secret) {
            (Security::Password { sae }, Some(secret)) => {
                let method = if sae { "sae" } else { "wpa-psk" };
                Some(HashMap::from([
                    ("key-mgmt".to_owned(), method.to_variant()),
                    ("psk".to_owned(), secret),
                ]))
            }
            (Security::Wep, Some(secret)) => Some(HashMap::from([
                ("key-mgmt".to_owned(), "none".to_variant()),
                ("wep-key0".to_owned(), secret),
            ])),
            (Security::Enhanced, _) => {
                Some(HashMap::from([("key-mgmt".to_owned(), "owe".to_variant())]))
            }
            (Security::Password { .. } | Security::Wep, None)
            | (Security::Open | Security::Enterprise, _) => None,
        };
        if let Some(protection) = protection {
            settings.insert("802-11-wireless-security".to_owned(), protection);
        }
        let point = if hidden {
            "/".to_owned()
        } else {
            self.point(&device, ssid)
        };
        let args = (settings, object(&device)?, object(&point)?).to_variant();
        match self.call(NM, NM_PATH, NM, "AddAndActivateConnection", Some(&args)) {
            Ok(reply) => Some((
                reply.child_value(0).str()?.to_owned(),
                reply.child_value(1).str()?.to_owned(),
            )),
            Err(error) => {
                tracing::warn!(%error, "cannot join");
                None
            }
        }
    }

    fn activate(&self, profile: &str) -> Option<String> {
        let args = (object(profile)?, object("/")?, object("/")?).to_variant();
        match self.call(NM, NM_PATH, NM, "ActivateConnection", Some(&args)) {
            Ok(reply) => reply.child_value(0).str().map(str::to_owned),
            Err(error) => {
                tracing::warn!(%error, "cannot connect");
                None
            }
        }
    }

    fn deactivate(&self, profile: &str) {
        for live in self.live().into_iter().filter(|l| l.profile == profile) {
            if let Some(path) = object(&live.path) {
                self.done(
                    NM_PATH,
                    NM,
                    "DeactivateConnection",
                    Some(&(path,).to_variant()),
                );
            }
        }
    }

    /// `Update` replaces the whole profile, so the secrets `GetSettings` leaves out are asked
    /// for and put back first.
    fn set_autoconnect(&self, profile: &str, on: bool) {
        let Some(mut settings) = self.settings_of(profile) else {
            return;
        };
        for group in ["802-11-wireless-security", "802-1x"] {
            if !settings.contains_key(group) {
                continue;
            }
            let secrets = self
                .call(
                    NM,
                    profile,
                    CONNECTION,
                    "GetSecrets",
                    Some(&(group,).to_variant()),
                )
                .ok()
                .and_then(|r| r.child_value(0).get::<Settings>());
            let Some(secrets) = secrets else {
                tracing::warn!("the profile's secrets cannot be read, so it is left as it is");
                return;
            };
            for (name, values) in secrets {
                settings.entry(name).or_default().extend(values);
            }
        }
        settings
            .entry("connection".to_owned())
            .or_default()
            .insert("autoconnect".to_owned(), on.to_variant());
        self.done(
            profile,
            CONNECTION,
            "Update",
            Some(&(settings,).to_variant()),
        );
    }

    /// How a join stands: `None` while it is on its way.
    fn joining(&self, active: &str) -> Option<JoinOutcome> {
        // The connection's object goes away once it has failed.
        let state = self.number(active, ACTIVE, "State").unwrap_or(DOWN);
        if state == UP {
            return Some(JoinOutcome::Joined);
        }
        let device = self.device(WIFI)?;
        let device_state = self.number(&device, DEVICE, "State")?;
        // A password was given, so being asked for one again means it was not accepted.
        if device_state == NEED_AUTH {
            return Some(JoinOutcome::Rejected);
        }
        if state < DOWN && device_state != FAILED {
            return None;
        }
        let why = self
            .prop(NM, &device, DEVICE, "StateReason")
            .and_then(|v| v.get::<(u32, u32)>())
            .map_or(0, |(_, reason)| reason);
        Some(match why {
            // No secrets, or the supplicant gave up on them.
            7..=11 => JoinOutcome::Rejected,
            5 => JoinOutcome::Failed("The network gave no address.".to_owned()),
            53 => JoinOutcome::Failed("The network is no longer in range.".to_owned()),
            _ => JoinOutcome::Failed("NetworkManager could not connect to it.".to_owned()),
        })
    }

    /// Carries out a command and answers the page when there is something to say. `Import` is
    /// the window's, which has the file chooser.
    pub fn run(self: &Rc<Self>, command: &NetworkCommand, answer: &Answer) {
        match command {
            NetworkCommand::Join {
                ssid,
                security,
                hidden,
                password,
            } => {
                let made = self.add_and_activate(ssid, *security, *hidden, password.as_ref());
                let ssid = ssid.clone();
                let Some((profile, active)) = made else {
                    answer(NetworkEvent::Joined {
                        ssid,
                        outcome: JoinOutcome::Failed(
                            "NetworkManager refused the request.".to_owned(),
                        ),
                        made: None,
                    });
                    return;
                };
                let (machine, answer) = (Rc::clone(self), Rc::clone(answer));
                wait(
                    move || machine.joining(&active),
                    move |outcome| {
                        answer(NetworkEvent::Joined {
                            ssid: ssid.clone(),
                            outcome: outcome.unwrap_or_else(|| {
                                JoinOutcome::Failed("It did not answer in time.".to_owned())
                            }),
                            made: Some(ProfileId(profile.clone())),
                        });
                    },
                );
            }
            NetworkCommand::Vpn(id, true) => {
                let Some(active) = self.activate(&id.0) else {
                    answer(NetworkEvent::VpnEnded(
                        id.clone(),
                        Some("NetworkManager refused the request.".to_owned()),
                    ));
                    return;
                };
                self.reasons.borrow_mut().remove(&active);
                let (machine, answer, id) = (Rc::clone(self), Rc::clone(answer), id.clone());
                wait(
                    move || {
                        let state = machine.number(&active, ACTIVE, "State").unwrap_or(DOWN);
                        match state {
                            UP => Some(None),
                            DOWN => Some(Some(
                                reason_words(machine.reasons.borrow().get(&active).copied())
                                    .to_owned(),
                            )),
                            _ => None,
                        }
                    },
                    move |ended| {
                        let why = ended.unwrap_or_else(|| {
                            Some("the server did not answer in time.".to_owned())
                        });
                        answer(NetworkEvent::VpnEnded(id.clone(), why));
                    },
                );
            }
            other => self.apply(other),
        }
    }
}

/// Looks every [`POLL`] until `look` has an answer or has been asked [`POLLS`] times.
fn wait<T: 'static>(look: impl Fn() -> Option<T> + 'static, then: impl Fn(Option<T>) + 'static) {
    let mut left = POLLS;
    glib::timeout_add_local(POLL, move || {
        let found = look();
        left = left.saturating_sub(1);
        if found.is_none() && left > 0 {
            return glib::ControlFlow::Continue;
        }
        then(found);
        glib::ControlFlow::Break
    });
}

impl NetworkPort for Machine {
    fn read(&self) -> NetworkHeard {
        let devices = self.devices();
        let profiles = self.profiles();
        let live = self.live();
        let radio = self.radio(&devices, &profiles, &live);
        let mut saved = Vec::new();
        let mut vpns = Vec::new();
        for profile in &profiles {
            let active = live.iter().find(|l| l.profile == profile.path);
            let id = ProfileId(profile.path.clone());
            let kind = match profile.kind.as_str() {
                "wireguard" => "WireGuard".to_owned(),
                "vpn" => vpn_kind(profile.service.as_deref()),
                "802-11-wireless" => {
                    if let Some(ssid) = &profile.ssid {
                        saved.push(Saved {
                            id,
                            ssid: ssid.clone(),
                            autoconnect: profile.autoconnect,
                            address: active.and_then(|l| self.address(&l.path)),
                        });
                    }
                    continue;
                }
                _ => continue,
            };
            vpns.push(Vpn {
                id,
                name: profile.name.clone(),
                kind,
                link: active.map_or(Link::Off, |l| link(l.state)),
            });
        }
        vpns.sort_by(|a, b| a.name.cmp(&b.name));
        NetworkHeard {
            wired: self.wired(&devices),
            modem: self.modem(&devices),
            radio,
            saved,
            vpns,
        }
    }

    fn apply(&self, command: &NetworkCommand) {
        match command {
            NetworkCommand::Wifi(on) => self.system.set_wifi(*on),
            NetworkCommand::Connect(id) => {
                self.activate(&id.0);
            }
            NetworkCommand::Forget(id) => self.done(&id.0, CONNECTION, "Delete", None),
            NetworkCommand::Autoconnect(id, on) => self.set_autoconnect(&id.0, *on),
            NetworkCommand::Vpn(id, false) => self.deactivate(&id.0),
            NetworkCommand::Vpn(id, true) => {
                self.activate(&id.0);
            }
            NetworkCommand::Modem(on) => {
                let args = (NM, "WwanEnabled", on.to_variant()).to_variant();
                self.done(NM_PATH, PROPS, "Set", Some(&args));
            }
            // These answer the page: see `run`, and the window for the file chooser.
            NetworkCommand::Join { .. } | NetworkCommand::Import => {}
        }
    }
}

/// The kind of a plugin VPN, from its service's name.
fn vpn_kind(service: Option<&str>) -> String {
    match service.and_then(|s| s.rsplit('.').next()) {
        Some("openvpn") => "OpenVPN",
        Some("openconnect") => "OpenConnect",
        Some("l2tp") => "L2TP",
        Some("pptp") => "PPTP",
        _ => "VPN",
    }
    .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn access_point_flags_say_how_a_network_is_protected() {
        assert_eq!(security(0, 0, 0), Security::Open);
        assert_eq!(security(1, 0, 0x188), Security::Password { sae: false });
        assert_eq!(security(1, 0, 0x488), Security::Password { sae: true });
        // WPA2 and WPA3 at once: the older one, which every card speaks.
        assert_eq!(security(1, 0, 0x588), Security::Password { sae: false });
        assert_eq!(security(1, 0, 0x288), Security::Enterprise);
        assert_eq!(security(1, 0, 0), Security::Wep);
        assert_eq!(security(0, 0, 0x800), Security::Enhanced);
    }

    #[test]
    fn a_vpn_says_its_kind() {
        let kind = vpn_kind(Some("org.freedesktop.NetworkManager.openvpn"));
        assert_eq!(kind, "OpenVPN");
        assert_eq!(vpn_kind(None), "VPN");
    }
}
