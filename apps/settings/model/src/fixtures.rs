//! Named states for `--fixture <name>` and for tests. Each is what [`step`] makes of a report
//! from a [`FakeConfig`], so a fixture cannot hold a state the app could not reach.

use alder_config::areas::appearance::SCHEMA;
use alder_config::{FakeConfig, Source, SourceInfo};
use alder_fileops::Path;
use alder_shell_model::quick::{Battery, Profile};

use crate::bluetooth::{
    Adapter, Ask, Audio, BluetoothEvent, BluetoothHeard, Codec, Device as BtDevice,
    DeviceId as BtId, Kind, Use,
};
use crate::displays::{Connector, DisplaysEvent, Mode, ModeId, Output, Setting};
use crate::network::{
    JoinOutcome, Link, Modem, Network, NetworkEvent, NetworkHeard, Password, ProfileId, Radio,
    Saved, Security, Signal, Ssid, Vpn, Wired,
};
use crate::power::{PowerEvent, PowerHeard, power_report};
use crate::sound::{
    Balance, Device, DeviceId, Form, Heard, Loudness, SoundEvent, Stream, StreamId, Transport,
};
use crate::{DiskSpace, Event, FakeSystem, Machine, Page, State, TimeOfDay, report, step};

/// The names [`named`] answers to.
pub const NAMES: [&str; 26] = [
    "appearance-light",
    "appearance-dark",
    "appearance-error",
    "appearance-managed",
    "appearance-unreadable",
    "sound",
    "sound-test",
    "power",
    "power-desktop",
    "about",
    "unwritten-page",
    "bluetooth",
    "bluetooth-device",
    "bluetooth-pair",
    "bluetooth-pin",
    "bluetooth-off",
    "network",
    "network-password",
    "network-wrong-password",
    "network-off",
    "network-wired-only",
    "network-saved",
    "network-vpn-failed",
    "displays",
    "displays-keep",
    "displays-one",
];

const HOME: &str = "/home/sam";

/// The state after the store has spoken, with the mockups' update count and sunset.
fn heard(event: Event) -> State {
    let start = State::new(HOME);
    [
        Event::UpdatesWaiting(1),
        Event::DarkAt(TimeOfDay::new(16, 12)),
        event,
    ]
    .into_iter()
    .fold(start, |state, event| step(state, event).0)
}

fn file(text: &str) -> State {
    let store = FakeConfig::new();
    store.put(&SCHEMA, Source::User, text);
    heard(report(&store))
}

/// `13-settings-appearance`: a fresh home.
pub fn appearance_light() -> State {
    heard(report(&FakeConfig::new()))
}

/// `13b-settings-appearance-dark`: the dark style chosen.
pub fn appearance_dark() -> State {
    file("style = \"dark\"\n")
}

/// `13g-settings-file-error`: a value is wrong on line 3.
pub fn appearance_error() -> State {
    file("style = \"light\"\n\naccent = \"orange\"\n")
}

/// `13k-settings-file-unreadable`: the file does not parse.
pub fn appearance_unreadable() -> State {
    file("style = \"light\"\n\n\n\n\n\n[fonts\n")
}

/// `13h-settings-file-managed`: a link into a dotfiles tool's store.
pub fn appearance_managed() -> State {
    let mut event = report(&FakeConfig::new());
    let link = Path::parse(&format!("{HOME}/.config/alder/appearance.toml"));
    let target = Path::parse(&format!("{HOME}/dotfiles/alder/appearance.toml"));
    if let (Event::Reported(report), Ok(link), Ok(target)) = (&mut event, link, target) {
        report.source = SourceInfo::Managed { link, target };
    }
    heard(event)
}

fn device(id: &str, description: &str, transport: Transport, form: Form) -> Device {
    Device {
        id: DeviceId(id.to_owned()),
        description: description.to_owned(),
        transport,
        form,
        calls: false,
    }
}

fn loud(percent: u8) -> Loudness {
    Loudness {
        percent,
        muted: false,
    }
}

fn speakers() -> Vec<Device> {
    vec![
        device("speakers", "Speaker", Transport::BuiltIn, Form::Speaker),
        device("hdmi", "Desk display", Transport::Hdmi, Form::Other),
    ]
}

fn on_sound(events: impl IntoIterator<Item = SoundEvent>) -> State {
    events
        .into_iter()
        .map(Event::Sound)
        .fold(heard(Event::Select(Page::Sound)), |state, event| {
            step(state, event).0
        })
}

/// What `21d-settings-sound` draws: a headset in use, a built-in microphone, two apps playing.
pub fn sound_heard() -> Heard {
    let mut outputs = vec![device(
        "headset",
        "WH-1000XM5",
        Transport::Bluetooth,
        Form::Headset,
    )];
    outputs.extend(speakers());
    let app = |id, app: &str, icon: &str, percent| Stream {
        id: StreamId(id),
        app: app.to_owned(),
        icon: Some(icon.to_owned()),
        volume: loud(percent),
    };
    Heard {
        outputs,
        output: Some(DeviceId("headset".into())),
        volume: Some(loud(65)),
        balance: Some(Balance::CENTRE),
        inputs: vec![
            device("mic", "Microphone", Transport::BuiltIn, Form::Microphone),
            device(
                "headset-mic",
                "WH-1000XM5",
                Transport::Bluetooth,
                Form::Headset,
            ),
        ],
        input: Some(DeviceId("mic".into())),
        input_volume: Some(loud(70)),
        streams: vec![
            app(41, "Chrome", "globe-symbolic", 100),
            app(42, "System sounds", "dev.alderlinux.Settings", 50),
        ],
        laptop: true,
    }
}

/// `21d-settings-sound`.
pub fn sound() -> State {
    on_sound([SoundEvent::Heard(sound_heard()), SoundEvent::Level(38)])
}

/// `21e-settings-sound-test-dark`: the tone playing, no microphone, nothing else playing.
pub fn sound_test() -> State {
    let heard = Heard {
        outputs: speakers(),
        output: Some(DeviceId("speakers".into())),
        volume: Some(loud(45)),
        balance: Some(Balance::CENTRE),
        laptop: true,
        ..Heard::default()
    };
    on_sound([SoundEvent::Heard(heard), SoundEvent::Test])
}

/// One display with the modes a real one offers: its own size at two rates, and smaller sizes.
fn display(
    name: &str,
    built_in: bool,
    size: (u32, u32),
    rate: u32,
    (x, y): (i32, i32),
    priority: u32,
) -> Output {
    let mut modes = Vec::new();
    for (width, height) in [size, (1920, 1080), (1600, 900), (1280, 720)] {
        for hertz in [60u32, 120] {
            let id = ModeId(format!("{width}x{height}@{hertz}"));
            if modes.iter().all(|m: &Mode| m.id != id) {
                modes.push(Mode {
                    id,
                    width,
                    height,
                    millihertz: hertz.saturating_mul(1000),
                });
            }
        }
    }
    let mode = ModeId(format!("{}x{}@{rate}", size.0, size.1));
    Output {
        setting: Setting {
            connector: Connector(name.to_owned()),
            enabled: true,
            mode: mode.clone(),
            scale: 1250,
            x,
            y,
            priority,
            mirrors: None,
        },
        built_in,
        modes,
        preferred: Some(mode),
    }
}

/// The laptop of `21f-settings-displays` beside its desk display.
pub fn displays_heard() -> Vec<Output> {
    vec![
        display("eDP-1", true, (1920, 1200), 60, (0, 192), 2),
        display("DP-1", false, (2560, 1440), 120, (1536, 0), 1),
    ]
}

fn on_displays(events: impl IntoIterator<Item = DisplaysEvent>) -> State {
    events.into_iter().map(Event::Displays).fold(
        step(State::default(), Event::Select(Page::Displays)).0,
        |state, event| step(state, event).0,
    )
}

/// `21f-settings-displays`.
pub fn displays() -> State {
    on_displays([DisplaysEvent::Heard(displays_heard())])
}

/// `21g-settings-displays-keep-dark`: a scale was just changed, twelve seconds are left.
pub fn displays_keep() -> State {
    on_displays([
        DisplaysEvent::Heard(displays_heard()),
        DisplaysEvent::SetScale(150),
        DisplaysEvent::Heard(displays_heard()),
        DisplaysEvent::Tick,
        DisplaysEvent::Tick,
        DisplaysEvent::Tick,
    ])
}

/// `21h-settings-displays-one`.
pub fn displays_one() -> State {
    on_displays([
        DisplaysEvent::Heard(vec![display("eDP-1", true, (1920, 1200), 60, (0, 0), 1)]),
        DisplaysEvent::Brightness(Some(78)),
    ])
}

/// A laptop on battery, as `21i-settings-power` draws it.
pub fn power_heard() -> PowerHeard {
    PowerHeard {
        mode: Some(Profile::Balanced),
        offered: Profile::ALL.to_vec(),
        battery: Some(Battery {
            percent: 82,
            charging: false,
            seconds: 5 * 3600 + 20 * 60,
        }),
        lid: true,
    }
}

fn on_power(machine: PowerHeard) -> State {
    [
        Event::Select(Page::Power),
        Event::Power(PowerEvent::Heard(machine)),
        Event::Power(power_report(&FakeConfig::new())),
    ]
    .into_iter()
    .fold(heard(Event::Started), |state, event| step(state, event).0)
}

/// `21i-settings-power`.
pub fn power() -> State {
    on_power(power_heard())
}

/// `21j-settings-power-desktop-dark`: no battery and no lid.
pub fn power_desktop() -> State {
    on_power(PowerHeard {
        battery: None,
        lid: false,
        ..power_heard()
    })
}

fn on_air(name: &str, signal: Signal, security: Security, saved: Option<&str>) -> Network {
    Network {
        ssid: Ssid(name.into()),
        signal,
        security,
        link: Link::Off,
        saved: saved.map(|s| ProfileId(s.into())),
    }
}

/// The machine of `21-settings-network`, with a modem as well.
fn network_heard() -> NetworkHeard {
    let locked = Security::Password { sae: false };
    let connected = Network {
        link: Link::On,
        ..on_air("Fenwick 5G", Signal::Strong, locked, Some("5g"))
    };
    let remembered = |id: &str, name: &str, address: Option<&str>| Saved {
        id: ProfileId(id.into()),
        ssid: Ssid(name.into()),
        autoconnect: true,
        address: address.map(str::to_owned),
    };
    let vpn = |id: &str, name: &str, kind: &str, link| Vpn {
        id: ProfileId(id.into()),
        name: name.into(),
        kind: kind.into(),
        link,
    };
    NetworkHeard {
        wired: Some(Wired::Unplugged),
        radio: Radio::On(vec![
            on_air("Marsh Café", Signal::Weak, Security::Open, None),
            on_air("Harbour Guest", Signal::Good, locked, None),
            on_air("Fenwick", Signal::Strong, locked, Some("2g")),
            connected,
        ]),
        saved: vec![
            remembered("5g", "Fenwick 5G", Some("192.168.1.24")),
            remembered("2g", "Fenwick", None),
        ],
        vpns: vec![
            vpn("work", "Work", "WireGuard", Link::On),
            vpn("home", "Home", "OpenVPN", Link::Off),
        ],
        modem: Some(Modem {
            on: true,
            link: Link::On,
            signal: Some(Signal::Good),
        }),
    }
}

fn network_page(heard: NetworkHeard, events: Vec<NetworkEvent>) -> State {
    [Event::Select(Page::Network), Event::UpdatesWaiting(1)]
        .into_iter()
        .chain([Event::Network(NetworkEvent::Heard(heard))])
        .chain(events.into_iter().map(Event::Network))
        .fold(State::new(HOME), |state, event| step(state, event).0)
}

fn guest() -> Ssid {
    Ssid("Harbour Guest".into())
}

/// `21-settings-network`.
pub fn network() -> State {
    network_page(network_heard(), Vec::new())
}

/// `21b-settings-network-password-dark`: the sheet over the page.
pub fn network_password() -> State {
    network_page(network_heard(), vec![NetworkEvent::Choose(guest())])
}

/// `21c`: the password was wrong.
pub fn network_wrong_password() -> State {
    network_page(
        network_heard(),
        vec![
            NetworkEvent::Choose(guest()),
            NetworkEvent::Submit {
                name: String::new(),
                password: Password("not this one".into()),
            },
            NetworkEvent::Joined {
                ssid: guest(),
                outcome: JoinOutcome::Rejected,
                made: None,
            },
        ],
    )
}

/// `21c`: Wi-Fi off.
pub fn network_off() -> State {
    let heard = NetworkHeard {
        radio: Radio::Off,
        ..network_heard()
    };
    network_page(heard, Vec::new())
}

/// `21c`: no Wi-Fi in this computer.
pub fn network_wired_only() -> State {
    network_page(
        NetworkHeard {
            wired: Some(Wired::Connected { speed: Some(1000) }),
            radio: Radio::Absent,
            saved: Vec::new(),
            vpns: Vec::new(),
            modem: None,
        },
        Vec::new(),
    )
}

/// `21c`: a saved network.
pub fn network_saved() -> State {
    let open = NetworkEvent::Open(ProfileId("5g".into()));
    network_page(network_heard(), vec![open])
}

/// `21c`: a VPN that would not connect.
pub fn network_vpn_failed() -> State {
    let id = ProfileId("home".into());
    network_page(
        network_heard(),
        vec![
            NetworkEvent::SetVpn(id.clone(), true),
            NetworkEvent::VpnEnded(id, Some("the server rejected the certificate.".into())),
        ],
    )
}

/// `13l-settings-about-folder`: the mockup's laptop.
pub fn about() -> State {
    let machine = Machine::read(&FakeSystem {
        os_release: Some("VERSION_ID=26.12\nIMAGE_VERSION=26.12.1\n".to_owned()),
        machine_info: Some("PRETTY_HOSTNAME=\"Rowan\u{2019}s laptop\"\n".to_owned()),
        host_name: Some("alder\n".to_owned()),
        cpu_info: Some((0..12).map(|n| format!("processor : {n}\n")).collect()),
        mem_info: Some("MemTotal: 32617236 kB\n".to_owned()),
        disk: Some(DiskSpace {
            total: 512_110_190_592,
            free: 212_000_000_000,
        }),
    });
    step(
        step(appearance_light(), Event::Select(Page::About)).0,
        Event::MachineRead(machine),
    )
    .0
}

/// A page Alder has not written: Mouse & Touchpad, which opens in KDE's settings.
pub fn unwritten_page() -> State {
    step(appearance_light(), Event::Select(Page::MouseAndTouchpad)).0
}

fn found(id: &str, name: &str, kind: Kind) -> BtDevice {
    BtDevice {
        id: BtId(id.into()),
        name: name.into(),
        kind,
        paired: false,
        connected: false,
        battery: None,
        audio: None,
        takes_files: false,
    }
}

/// The devices of `13m-settings-bluetooth`.
pub fn bluetooth_heard() -> BluetoothHeard {
    let mine = |id: &str, name: &str, kind| BtDevice {
        paired: true,
        ..found(id, name, kind)
    };
    let headset = BtDevice {
        connected: true,
        battery: Some(72),
        audio: Some(Audio {
            used_for: Use::Music,
            takes_calls: true,
            in_use: Some(Codec::Ldac),
            chosen: None,
            supported: vec![Codec::Ldac, Codec::Aac, Codec::Aptx, Codec::Sbc],
        }),
        ..mine("headset", "WH-1000XM5", Kind::Headphones)
    };
    BluetoothHeard {
        adapter: Adapter::On {
            name: "Rowan\u{2019}s laptop".into(),
        },
        devices: vec![
            headset,
            BtDevice {
                connected: true,
                battery: Some(18),
                ..mine("keyboard", "Keyboard K380", Kind::Keyboard)
            },
            BtDevice {
                takes_files: true,
                ..mine("phone", "Pixel 9", Kind::Phone)
            },
            found("speaker", "JBL Flip 6", Kind::Speaker),
            found("buds", "Galaxy Buds2", Kind::Earbuds),
            found("mouse", "MX Anywhere 3", Kind::Mouse),
        ],
    }
}

fn bluetooth_page(heard: BluetoothHeard, events: Vec<BluetoothEvent>) -> State {
    [Event::Select(Page::Bluetooth), Event::UpdatesWaiting(1)]
        .into_iter()
        .chain([Event::Bluetooth(BluetoothEvent::Heard(heard))])
        .chain(events.into_iter().map(Event::Bluetooth))
        .fold(State::new(HOME), |state, event| step(state, event).0)
}

/// `13m-settings-bluetooth`.
pub fn bluetooth() -> State {
    bluetooth_page(bluetooth_heard(), Vec::new())
}

/// `13n-settings-bluetooth-device-dark`: a headset, which here also takes files.
pub fn bluetooth_device() -> State {
    let mut heard = bluetooth_heard();
    for device in &mut heard.devices {
        device.takes_files = true;
    }
    let open = BluetoothEvent::Open(BtId("headset".into()));
    bluetooth_page(heard, vec![open])
}

fn pairing(device: &str, ask: Ask) -> State {
    let id = BtId(device.into());
    bluetooth_page(
        bluetooth_heard(),
        vec![
            BluetoothEvent::Pair(id.clone()),
            BluetoothEvent::Asks(id, ask),
        ],
    )
}

/// `13o-settings-bluetooth-pair`.
pub fn bluetooth_pair() -> State {
    pairing("speaker", Ask::Confirm("482 913".into()))
}

/// `13p`: a PIN to type.
pub fn bluetooth_pin() -> State {
    pairing("mouse", Ask::Pin("7241".into()))
}

/// The switch off.
pub fn bluetooth_off() -> State {
    let heard = BluetoothHeard {
        adapter: Adapter::Off,
        ..bluetooth_heard()
    };
    bluetooth_page(heard, Vec::new())
}

/// A fixture by name, or `None` when there is no such fixture.
pub fn named(name: &str) -> Option<State> {
    match name {
        "appearance-light" => Some(appearance_light()),
        "appearance-dark" => Some(appearance_dark()),
        "appearance-error" => Some(appearance_error()),
        "appearance-managed" => Some(appearance_managed()),
        "appearance-unreadable" => Some(appearance_unreadable()),
        "sound" => Some(sound()),
        "sound-test" => Some(sound_test()),
        "power" => Some(power()),
        "power-desktop" => Some(power_desktop()),
        "about" => Some(about()),
        "unwritten-page" => Some(unwritten_page()),
        "bluetooth" => Some(bluetooth()),
        "bluetooth-device" => Some(bluetooth_device()),
        "bluetooth-pair" => Some(bluetooth_pair()),
        "bluetooth-pin" => Some(bluetooth_pin()),
        "bluetooth-off" => Some(bluetooth_off()),
        "network" => Some(network()),
        "network-password" => Some(network_password()),
        "network-wrong-password" => Some(network_wrong_password()),
        "network-off" => Some(network_off()),
        "network-wired-only" => Some(network_wired_only()),
        "network-saved" => Some(network_saved()),
        "network-vpn-failed" => Some(network_vpn_failed()),
        "displays" => Some(displays()),
        "displays-keep" => Some(displays_keep()),
        "displays-one" => Some(displays_one()),
        _ => None,
    }
}
