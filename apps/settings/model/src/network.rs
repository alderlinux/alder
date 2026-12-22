//! The Network page (#417, `21-settings-network`, `21b` and `21c`).
//!
//! Everything shown is NetworkManager's account ([`NetworkHeard`], read through
//! [`NetworkPort`]); nothing is kept by Alder. What the page holds of its own is which saved
//! network or VPN is open, the sheet over the page, and why a VPN would not connect.
//!
//! A password is never part of the state: it passes through one event into one command as a
//! [`Password`], whose text does not print.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt;

use alder_view::{IconName, Label, Text, ViewError};

/// NetworkManager's handle of a saved connection profile.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ProfileId(pub String);

/// A Wi-Fi network's name, as the bytes on the air.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Ssid(pub Vec<u8>);

impl Ssid {
    /// The name as text.
    pub fn name(&self) -> String {
        String::from_utf8_lossy(&self.0).into_owned()
    }
}

/// A secret a person typed. It does not print.
#[derive(Clone, PartialEq, Eq)]
pub struct Password(pub String);

impl fmt::Debug for Password {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Password(hidden)")
    }
}

/// The shortest WPA passphrase there is.
const SHORTEST: usize = 8;

/// How a network is protected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Security {
    /// Not encrypted.
    Open,
    /// Encrypted without a password (OWE).
    Enhanced,
    /// A password: WPA2 or WPA3 personal.
    Password {
        /// The network offers only WPA3 (SAE).
        sae: bool,
    },
    /// The old WEP key.
    Wep,
    /// A company sign-in (802.1X).
    Enterprise,
}

impl Security {
    /// Whether joining asks for something.
    pub const fn locked(self) -> bool {
        match self {
            Self::Password { .. } | Self::Wep | Self::Enterprise => true,
            Self::Open | Self::Enhanced => false,
        }
    }
}

/// A signal, in the three words the page uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Signal {
    /// Under a third.
    Weak,
    /// Under two thirds.
    Good,
    /// The rest.
    Strong,
}

impl Signal {
    /// From NetworkManager's 0 to 100.
    pub const fn of(percent: u8) -> Self {
        match percent {
            0..34 => Self::Weak,
            34..67 => Self::Good,
            _ => Self::Strong,
        }
    }

    const fn words(self) -> &'static str {
        match self {
            Self::Weak => "Weak signal",
            Self::Good => "Good signal",
            Self::Strong => "Strong signal",
        }
    }
}

/// Whether a connection is up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    /// Not connected.
    Off,
    /// On its way.
    Connecting,
    /// Connected.
    On,
}

/// The wired port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wired {
    /// No cable.
    Unplugged,
    /// A cable, and no connection.
    Idle,
    /// Getting an address.
    Connecting,
    /// Connected, at this speed if the card says.
    Connected {
        /// Megabits a second.
        speed: Option<u32>,
    },
}

/// A network in range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Network {
    /// Its name.
    pub ssid: Ssid,
    /// Its strength.
    pub signal: Signal,
    /// Its protection.
    pub security: Security,
    /// Whether this computer is on it.
    pub link: Link,
    /// The profile that remembers it.
    pub saved: Option<ProfileId>,
}

/// The Wi-Fi radio.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Radio {
    /// This computer has none.
    #[default]
    Absent,
    /// Switched off.
    Off,
    /// On, with the networks it hears.
    On(Vec<Network>),
}

/// A saved VPN.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vpn {
    /// Its profile.
    pub id: ProfileId,
    /// Its name.
    pub name: String,
    /// "WireGuard", "OpenVPN".
    pub kind: String,
    /// Whether it is up.
    pub link: Link,
}

/// A saved Wi-Fi network's settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saved {
    /// Its profile.
    pub id: ProfileId,
    /// Its name.
    pub ssid: Ssid,
    /// Whether it is joined by itself.
    pub autoconnect: bool,
    /// This computer's address on it, while connected.
    pub address: Option<String>,
}

/// A mobile-broadband modem.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Modem {
    /// The switch.
    pub on: bool,
    /// Whether it is up.
    pub link: Link,
    /// Its strength, if it says.
    pub signal: Option<Signal>,
}

/// NetworkManager's account.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NetworkHeard {
    /// The wired port, if there is one.
    pub wired: Option<Wired>,
    /// Wi-Fi.
    pub radio: Radio,
    /// The saved Wi-Fi networks, in range or not.
    pub saved: Vec<Saved>,
    /// The saved VPNs.
    pub vpns: Vec<Vpn>,
    /// The modem, if there is one.
    pub modem: Option<Modem>,
}

/// How joining a network ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JoinOutcome {
    /// Connected.
    Joined,
    /// The password was not accepted.
    Rejected,
    /// Something else, in the service's words.
    Failed(String),
}

/// What the Network page asks to have done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NetworkCommand {
    /// Turn Wi-Fi on or off.
    Wifi(bool),
    /// Make a profile and connect with it; answer with [`NetworkEvent::Joined`].
    Join {
        /// The network.
        ssid: Ssid,
        /// Its protection.
        security: Security,
        /// It does not say its name.
        hidden: bool,
        /// What was typed.
        password: Option<Password>,
    },
    /// Connect with a saved profile.
    Connect(ProfileId),
    /// Delete a profile.
    Forget(ProfileId),
    /// Join by itself, or not.
    Autoconnect(ProfileId, bool),
    /// Connect or disconnect a VPN; answer with [`NetworkEvent::VpnEnded`] when connecting.
    Vpn(ProfileId, bool),
    /// Ask for a VPN file and import it; answer with [`NetworkEvent::Imported`].
    Import,
    /// Turn the modem on or off.
    Modem(bool),
}

/// Something that happened on the Network page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NetworkEvent {
    /// NetworkManager's account: when the page opens, and after every change.
    Heard(NetworkHeard),
    /// The Wi-Fi switch.
    SetWifi(bool),
    /// A network's row.
    Choose(Ssid),
    /// The arrow of a saved network or a VPN.
    Open(ProfileId),
    /// Back to the list.
    Back,
    /// "Join a hidden network…".
    Hidden,
    /// Join, in the sheet.
    Submit {
        /// The name typed, for a hidden network.
        name: String,
        /// The password typed.
        password: Password,
    },
    /// The sheet was closed.
    Dismiss,
    /// How a [`NetworkCommand::Join`] ended, with the profile it made.
    Joined {
        /// The network.
        ssid: Ssid,
        /// How.
        outcome: JoinOutcome,
        /// The profile made for it, if one was.
        made: Option<ProfileId>,
    },
    /// "Connect automatically".
    SetAutoconnect(ProfileId, bool),
    /// "Forget".
    Forget(ProfileId),
    /// A VPN's switch, or "Try again".
    SetVpn(ProfileId, bool),
    /// A VPN did not come up, with the reason; or did, with none.
    VpnEnded(ProfileId, Option<String>),
    /// "Import a VPN file…".
    Import,
    /// Why the import did not happen; none when it did.
    Imported(Option<String>),
    /// The modem's switch.
    SetModem(bool),
}

/// The sheet over the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JoinSheet {
    /// The network; none while a hidden one's name is being asked for.
    pub ssid: Option<Ssid>,
    /// Its protection.
    pub security: Security,
    /// A hidden network.
    pub hidden: bool,
    /// Waiting for the answer.
    pub joining: bool,
    /// What went wrong the last time.
    pub problem: Option<Problem>,
}

/// What the sheet says went wrong.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The password was not accepted.
    Rejected,
    /// Too short to be a password, or no name.
    TooShort,
    /// The service's words.
    Failed(String),
}

/// The Network page's part of the app's state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NetworkState {
    heard: Option<NetworkHeard>,
    open: Option<ProfileId>,
    sheet: Option<JoinSheet>,
    failed: BTreeMap<ProfileId, String>,
    notice: Option<String>,
}

impl NetworkState {
    /// What NetworkManager last said.
    pub fn heard(&self) -> Option<&NetworkHeard> {
        self.heard.as_ref()
    }

    /// Leaving the page closes the sheet and goes back to the list.
    pub(crate) fn leave(&mut self) {
        self.sheet = None;
        self.open = None;
        self.notice = None;
    }

    fn network(&self, ssid: &Ssid) -> Option<&Network> {
        match self.heard.as_ref().map(|h| &h.radio) {
            Some(Radio::On(networks)) => networks.iter().find(|n| &n.ssid == ssid),
            Some(Radio::Absent | Radio::Off) | None => None,
        }
    }

    fn saved(&self, id: &ProfileId) -> Option<&Saved> {
        self.heard.as_ref()?.saved.iter().find(|s| &s.id == id)
    }

    fn vpn(&self, id: &ProfileId) -> Option<&Vpn> {
        self.heard.as_ref()?.vpns.iter().find(|v| &v.id == id)
    }
}

fn join(sheet: &mut JoinSheet, ssid: Ssid, password: Option<Password>) -> NetworkCommand {
    sheet.joining = true;
    sheet.problem = None;
    sheet.ssid = Some(ssid.clone());
    NetworkCommand::Join {
        ssid,
        security: sheet.security,
        hidden: sheet.hidden,
        password,
    }
}

fn choose(state: &mut NetworkState, ssid: &Ssid) -> Option<NetworkCommand> {
    let network = state.network(ssid)?.clone();
    match (network.link, network.saved, network.security) {
        (Link::On | Link::Connecting, saved, _) => {
            state.open = saved;
            None
        }
        (Link::Off, Some(profile), _) => Some(NetworkCommand::Connect(profile)),
        (Link::Off, None, Security::Open | Security::Enhanced) => Some(NetworkCommand::Join {
            ssid: network.ssid,
            security: network.security,
            hidden: false,
            password: None,
        }),
        (Link::Off, None, Security::Enterprise) => {
            state.notice = Some(format!(
                "“{}” asks for a company sign-in, which Settings cannot do yet.",
                ssid.name()
            ));
            None
        }
        (Link::Off, None, Security::Password { .. } | Security::Wep) => {
            state.sheet = Some(JoinSheet {
                ssid: Some(network.ssid),
                security: network.security,
                hidden: false,
                joining: false,
                problem: None,
            });
            None
        }
    }
}

fn submit(state: &mut NetworkState, name: &str, password: Password) -> Option<NetworkCommand> {
    let sheet = state.sheet.as_mut()?;
    if sheet.joining {
        return None;
    }
    let ssid = match &sheet.ssid {
        Some(ssid) => ssid.clone(),
        None => Ssid(name.as_bytes().to_vec()),
    };
    let typed = password.0.chars().count();
    // A hidden network does not say how it is protected: no password means it is open.
    if sheet.hidden {
        sheet.security = if typed == 0 {
            Security::Open
        } else {
            Security::Password { sae: false }
        };
    }
    let short = match sheet.security {
        Security::Password { .. } => typed < SHORTEST,
        Security::Wep => typed == 0,
        Security::Open | Security::Enhanced | Security::Enterprise => false,
    };
    if ssid.0.is_empty() || short {
        sheet.problem = Some(Problem::TooShort);
        return None;
    }
    let password = sheet.security.locked().then_some(password);
    Some(join(sheet, ssid, password))
}

fn joined(
    state: &mut NetworkState,
    ssid: &Ssid,
    outcome: JoinOutcome,
    made: Option<ProfileId>,
) -> Option<NetworkCommand> {
    let asked = state
        .sheet
        .as_ref()
        .is_some_and(|s| s.joining && s.ssid.as_ref() == Some(ssid));
    let problem = match outcome {
        JoinOutcome::Joined => {
            if asked {
                state.sheet = None;
            }
            return None;
        }
        JoinOutcome::Rejected => Problem::Rejected,
        JoinOutcome::Failed(reason) => Problem::Failed(reason),
    };
    match state.sheet.as_mut() {
        Some(sheet) if asked => {
            sheet.joining = false;
            sheet.problem = Some(problem);
        }
        Some(_) | None => {
            state.notice = Some(format!("Could not join “{}”.", ssid.name()));
        }
    }
    // What would not connect is not remembered.
    made.map(NetworkCommand::Forget)
}

pub(crate) fn step(state: &mut NetworkState, event: NetworkEvent) -> Option<NetworkCommand> {
    match event {
        NetworkEvent::Heard(heard) => {
            state.heard = Some(heard);
            if let Some(id) = &state.open
                && state.saved(id).is_none()
                && state.vpn(id).is_none()
            {
                state.open = None;
            }
            let up: Vec<ProfileId> = state
                .heard
                .iter()
                .flat_map(|h| &h.vpns)
                .filter(|v| v.link == Link::On)
                .map(|v| v.id.clone())
                .collect();
            for id in up {
                state.failed.remove(&id);
            }
            None
        }
        NetworkEvent::SetWifi(on) => {
            state.notice = None;
            Some(NetworkCommand::Wifi(on))
        }
        NetworkEvent::Choose(ssid) => {
            state.notice = None;
            choose(state, &ssid)
        }
        NetworkEvent::Open(id) => {
            if state.saved(&id).is_some() || state.vpn(&id).is_some() {
                state.open = Some(id);
            }
            None
        }
        NetworkEvent::Back => {
            state.open = None;
            None
        }
        NetworkEvent::Hidden => {
            state.notice = None;
            state.sheet = Some(JoinSheet {
                ssid: None,
                security: Security::Password { sae: false },
                hidden: true,
                joining: false,
                problem: None,
            });
            None
        }
        NetworkEvent::Submit { name, password } => submit(state, &name, password),
        NetworkEvent::Dismiss => {
            state.sheet = None;
            None
        }
        NetworkEvent::Joined {
            ssid,
            outcome,
            made,
        } => joined(state, &ssid, outcome, made),
        NetworkEvent::SetAutoconnect(id, on) => state
            .saved(&id)
            .is_some()
            .then_some(NetworkCommand::Autoconnect(id, on)),
        NetworkEvent::Forget(id) => {
            let known = state.saved(&id).is_some() || state.vpn(&id).is_some();
            if known {
                state.open = None;
                state.failed.remove(&id);
            }
            known.then_some(NetworkCommand::Forget(id))
        }
        NetworkEvent::SetVpn(id, on) => {
            state.failed.remove(&id);
            state
                .vpn(&id)
                .is_some()
                .then_some(NetworkCommand::Vpn(id, on))
        }
        NetworkEvent::VpnEnded(id, reason) => {
            match reason {
                Some(reason) => state.failed.insert(id, reason),
                None => state.failed.remove(&id),
            };
            None
        }
        NetworkEvent::Import => {
            state.notice = None;
            Some(NetworkCommand::Import)
        }
        NetworkEvent::Imported(problem) => {
            state.notice = problem;
            None
        }
        NetworkEvent::SetModem(on) => Some(NetworkCommand::Modem(on)),
    }
}

/// A row of the Wi-Fi list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetworkRow {
    /// The network.
    pub ssid: Ssid,
    /// Its name.
    pub title: Text,
    /// Where it stands.
    pub detail: Text,
    /// It is the connected one.
    pub connected: bool,
    /// The lock.
    pub locked: bool,
    /// The arrow to its own page.
    pub open: Option<ProfileId>,
    /// What a screen reader hears.
    pub label: Label,
}

/// A row of the VPN list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VpnRow {
    /// Its profile.
    pub id: ProfileId,
    /// Its name.
    pub title: Text,
    /// Its kind and state, or why it would not connect.
    pub detail: Text,
    /// The glyph.
    pub icon: IconName,
    /// The switch.
    pub on: bool,
    /// It would not connect: "Try again".
    pub failed: bool,
    /// The connected glyph.
    pub connected: bool,
}

/// The wired row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WiredRow {
    /// Where it stands.
    pub detail: Text,
    /// The connected glyph.
    pub connected: bool,
}

/// The modem's row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModemRow {
    /// Where it stands.
    pub detail: Text,
    /// The switch.
    pub on: bool,
    /// The connected glyph.
    pub connected: bool,
}

/// The Wi-Fi part.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WifiPart {
    /// No radio: the line that says so.
    Absent(Text),
    /// Off: the one row's line.
    Off(Text),
    /// On: the networks, the connected one first.
    On(Vec<NetworkRow>),
}

/// The list page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Overview {
    /// First, when there is a port.
    pub wired: Option<WiredRow>,
    /// Then Wi-Fi.
    pub wifi: WifiPart,
    /// Then VPN.
    pub vpns: Vec<VpnRow>,
    /// Only with a modem.
    pub modem: Option<ModemRow>,
    /// What did not work.
    pub notice: Option<Text>,
}

/// A saved network's or a VPN's own page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Detail {
    /// Its profile.
    pub id: ProfileId,
    /// Its name.
    pub title: Text,
    /// "Connect automatically", for Wi-Fi.
    pub autoconnect: Option<bool>,
    /// This computer's address on it.
    pub address: Option<Text>,
    /// The Forget row's title.
    pub forget: Text,
    /// And what it removes.
    pub forget_detail: Text,
}

/// The sheet, as drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sheet {
    /// "Join “Harbour Guest”".
    pub title: Text,
    /// The line under it.
    pub lead: Text,
    /// It asks for the network's name too.
    pub asks_name: bool,
    /// The service's answer is awaited.
    pub joining: bool,
    /// The bold part and the rest of what went wrong.
    pub problem: Option<(Text, Text)>,
}

/// The Network page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetworkView {
    /// The list, under any sheet.
    pub list: Overview,
    /// A page of one profile, instead of the list.
    pub detail: Option<Detail>,
    /// Over the page.
    pub sheet: Option<Sheet>,
}

fn wired_row(wired: Wired) -> WiredRow {
    let detail = match wired {
        Wired::Unplugged => "No cable plugged in".to_owned(),
        Wired::Idle => "Not connected".to_owned(),
        Wired::Connecting => "Connecting…".to_owned(),
        Wired::Connected { speed: None } => "Connected".to_owned(),
        Wired::Connected { speed: Some(speed) } => match (speed >= 1000, speed % 1000) {
            (true, 0) => format!("Connected · {} Gb/s", speed.saturating_div(1000)),
            (true, _) | (false, _) => format!("Connected · {speed} Mb/s"),
        },
    };
    WiredRow {
        detail: Text::new(detail),
        connected: matches!(wired, Wired::Connected { .. }),
    }
}

fn network_row(network: &Network) -> Result<NetworkRow, ViewError> {
    let signal = network.signal.words();
    let detail = match (network.link, &network.saved, network.security) {
        (Link::On, _, _) => format!("Connected · {signal}"),
        (Link::Connecting, _, _) => format!("Connecting… · {signal}"),
        (Link::Off, Some(_), _) => format!("Saved · {signal}"),
        (Link::Off, None, Security::Open) => format!("{signal} · Open, not encrypted"),
        (
            Link::Off,
            None,
            Security::Enhanced | Security::Password { .. } | Security::Wep | Security::Enterprise,
        ) => signal.to_owned(),
    };
    let locked = network.security.locked();
    let asks = if locked { ", asks for a password" } else { "" };
    let title = network.ssid.name();
    Ok(NetworkRow {
        ssid: network.ssid.clone(),
        label: Label::new(format!("{title}, {detail}{asks}"))?,
        title: Text::new(title),
        detail: Text::new(detail),
        connected: network.link == Link::On,
        locked,
        open: network.saved.clone(),
    })
}

fn vpn_row(vpn: &Vpn, failed: Option<&String>) -> Result<VpnRow, ViewError> {
    let failed = failed.filter(|_| vpn.link == Link::Off);
    let detail = match (failed, vpn.link) {
        (Some(reason), _) => format!("Could not connect: {reason}"),
        (None, Link::Off) => format!("{} · Off", vpn.kind),
        (None, Link::Connecting) => format!("{} · Connecting…", vpn.kind),
        (None, Link::On) => format!("{} · Connected", vpn.kind),
    };
    Ok(VpnRow {
        id: vpn.id.clone(),
        title: Text::new(vpn.name.clone()),
        detail: Text::new(detail),
        icon: IconName::new(if failed.is_some() {
            "circle-alert"
        } else {
            "shield"
        })?,
        on: vpn.link != Link::Off,
        failed: failed.is_some(),
        connected: vpn.link == Link::On,
    })
}

/// The connected network first, then the saved ones, then by strength and name.
fn ordered(networks: &[Network]) -> Vec<&Network> {
    let mut sorted: Vec<&Network> = networks.iter().collect();
    sorted.sort_by_key(|n| {
        (
            n.link == Link::Off,
            n.saved.is_none(),
            std::cmp::Reverse(n.signal),
            n.ssid.clone(),
        )
    });
    sorted
}

fn overview(state: &NetworkState, heard: &NetworkHeard) -> Result<Overview, ViewError> {
    let wifi = match &heard.radio {
        Radio::Absent => WifiPart::Absent(Text::new(
            "This computer has no Wi-Fi. A USB Wi-Fi adapter appears here when you plug one in.",
        )),
        Radio::Off => WifiPart::Off(Text::new("Off. Turn it on to see the networks around you.")),
        Radio::On(networks) => WifiPart::On(
            ordered(networks)
                .into_iter()
                .map(network_row)
                .collect::<Result<_, ViewError>>()?,
        ),
    };
    let modem = heard.modem.map(|modem| ModemRow {
        detail: Text::new(match (modem.on, modem.link, modem.signal) {
            (false, _, _) => "Off".to_owned(),
            (true, Link::Off, _) => "Not connected".to_owned(),
            (true, Link::Connecting, _) => "Connecting…".to_owned(),
            (true, Link::On, None) => "Connected".to_owned(),
            (true, Link::On, Some(signal)) => format!("Connected · {}", signal.words()),
        }),
        on: modem.on,
        connected: modem.on && modem.link == Link::On,
    });
    Ok(Overview {
        wired: heard.wired.map(wired_row),
        wifi,
        vpns: heard
            .vpns
            .iter()
            .map(|v| vpn_row(v, state.failed.get(&v.id)))
            .collect::<Result<_, ViewError>>()?,
        modem,
        notice: state.notice.clone().map(Text::new),
    })
}

fn detail(state: &NetworkState) -> Option<Detail> {
    let id = state.open.as_ref()?;
    if let Some(saved) = state.saved(id) {
        return Some(Detail {
            id: id.clone(),
            title: Text::new(saved.ssid.name()),
            autoconnect: Some(saved.autoconnect),
            address: saved.address.clone().map(Text::new),
            forget: Text::new("Forget this network"),
            forget_detail: Text::new("The password is removed from this computer."),
        });
    }
    let vpn = state.vpn(id)?;
    Some(Detail {
        id: id.clone(),
        title: Text::new(vpn.name.clone()),
        autoconnect: None,
        address: None,
        forget: Text::new("Remove this VPN"),
        forget_detail: Text::new("Its settings and keys are removed from this computer."),
    })
}

fn sheet(sheet: &JoinSheet) -> Sheet {
    let title = match (&sheet.ssid, sheet.hidden) {
        (Some(ssid), false) => format!("Join “{}”", ssid.name()),
        (Some(_) | None, _) => "Join a hidden network".to_owned(),
    };
    let lead = if sheet.hidden {
        "Type its name exactly, and its password if it has one."
    } else {
        "This network asks for a password."
    };
    let problem = sheet.problem.as_ref().map(|problem| {
        let (bold, rest) = match problem {
            Problem::Rejected => (
                "That password was not accepted.".to_owned(),
                "Check it and try again.".to_owned(),
            ),
            Problem::TooShort if sheet.hidden => (
                "Not yet.".to_owned(),
                "A name is needed, and a password has at least 8 characters.".to_owned(),
            ),
            Problem::TooShort => (
                "Too short.".to_owned(),
                "A Wi-Fi password has at least 8 characters.".to_owned(),
            ),
            Problem::Failed(reason) => ("Could not join.".to_owned(), reason.clone()),
        };
        (Text::new(bold), Text::new(rest))
    });
    Sheet {
        title: Text::new(title),
        lead: Text::new(lead),
        asks_name: sheet.hidden,
        joining: sheet.joining,
        problem,
    }
}

pub(crate) fn view(state: &NetworkState) -> Result<NetworkView, ViewError> {
    let empty = NetworkHeard::default();
    let list = match &state.heard {
        Some(heard) => overview(state, heard)?,
        // Nothing heard yet: nothing is claimed about the machine.
        None => Overview {
            wifi: WifiPart::Absent(Text::new("Asking NetworkManager…")),
            ..overview(state, &empty)?
        },
    };
    Ok(NetworkView {
        list,
        detail: detail(state),
        sheet: state.sheet.as_ref().map(sheet),
    })
}

/// NetworkManager, as the page uses it. The calls that take time answer later with an event.
pub trait NetworkPort {
    /// Everything it knows.
    fn read(&self) -> NetworkHeard;
    /// Carries out a command other than [`NetworkCommand::Import`].
    fn apply(&self, command: &NetworkCommand);
}

/// A NetworkManager that only remembers, for tests: every command is applied to its account.
#[derive(Debug, Default)]
pub struct FakeNetwork {
    heard: RefCell<NetworkHeard>,
    commands: RefCell<Vec<NetworkCommand>>,
}

impl FakeNetwork {
    /// Starting from this account.
    pub fn new(heard: NetworkHeard) -> Self {
        Self {
            heard: RefCell::new(heard),
            commands: RefCell::default(),
        }
    }

    /// What it was asked to do.
    pub fn commands(&self) -> Vec<NetworkCommand> {
        self.commands.borrow().clone()
    }
}

impl NetworkPort for FakeNetwork {
    fn read(&self) -> NetworkHeard {
        self.heard.borrow().clone()
    }

    fn apply(&self, command: &NetworkCommand) {
        self.commands.borrow_mut().push(command.clone());
        let mut heard = self.heard.borrow_mut();
        match command {
            NetworkCommand::Wifi(false) => heard.radio = Radio::Off,
            NetworkCommand::Wifi(true) => {
                if heard.radio == Radio::Off {
                    heard.radio = Radio::On(Vec::new());
                }
            }
            NetworkCommand::Forget(id) => {
                heard.saved.retain(|s| &s.id != id);
                heard.vpns.retain(|v| &v.id != id);
            }
            NetworkCommand::Autoconnect(id, on) => {
                for saved in heard.saved.iter_mut().filter(|s| &s.id == id) {
                    saved.autoconnect = *on;
                }
            }
            NetworkCommand::Vpn(id, on) => {
                for vpn in heard.vpns.iter_mut().filter(|v| &v.id == id) {
                    vpn.link = if *on { Link::On } else { Link::Off };
                }
            }
            NetworkCommand::Modem(on) => {
                if let Some(modem) = heard.modem.as_mut() {
                    modem.on = *on;
                }
            }
            NetworkCommand::Join { .. } | NetworkCommand::Connect(_) | NetworkCommand::Import => {}
        }
    }
}

#[cfg(test)]
mod tests;
