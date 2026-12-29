//! Named states for `--fixture <name>` and for tests. Each is what [`step`] makes of a report
//! from a [`FakeConfig`], so a fixture cannot hold a state the app could not reach.

use alder_config::areas::appearance::SCHEMA;
use alder_config::{FakeConfig, Source, SourceInfo};
use alder_fileops::Path;
use alder_shell_model::quick::{Battery, Profile};

use crate::displays::{
    DisplaysEvent, NightLightConfig, NightLightHeard, NightLightLive, NightLightSchedule,
};
use crate::power::{PowerEvent, PowerHeard, power_report};
use crate::sound::{
    Balance, Device, DeviceId, Form, Heard, Loudness, SoundEvent, Stream, StreamId, Transport,
};
use crate::updates::{
    DeploymentEntry, DeploymentRole, FirmwareSummary, Highlight, LayerStatus, LayerSummary,
    StatusKind, UpdatesEvent, UpdatesSnapshot,
};
use crate::{DiskSpace, Event, FakeSystem, Machine, Page, State, TimeOfDay, report, step};

/// The names [`named`] answers to.
pub const NAMES: [&str; 20] = [
    "appearance-light",
    "appearance-dark",
    "appearance-error",
    "appearance-managed",
    "appearance-unreadable",
    "wallpaper",
    "wallpaper-own-dark",
    "displays",
    "displays-manual",
    "sound",
    "sound-test",
    "power",
    "power-desktop",
    "updates-ready",
    "updates-ready-dark",
    "updates-rollback",
    "updates-up-to-date",
    "updates-error",
    "about",
    "unwritten-page",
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

/// `13w-settings-wallpaper`: the Wallpaper chooser open over Appearance, Follows the day chosen.
pub fn wallpaper() -> State {
    step(appearance_light(), Event::OpenWallpaperChooser).0
}

/// `13x-settings-wallpaper-own-dark`: dark style with a picture of one's own chosen.
pub fn wallpaper_own_dark() -> State {
    let base = file("style = \"dark\"\n\n[wallpaper]\nfile = \"/home/sam/Pictures/harbour.jpg\"\n");
    step(base, Event::OpenWallpaperChooser).0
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

/// Settings → Displays (`#1450`): Night light enabled on Sunset to sunrise schedule.
pub fn displays() -> State {
    let heard_nl = NightLightHeard {
        config: NightLightConfig {
            enabled: true,
            schedule: NightLightSchedule::Automatic,
            temperature: 4500,
            evening_begin: 1900,
            morning_begin: 600,
        },
        live: Some(NightLightLive {
            available: true,
            enabled: true,
            running: true,
            inhibited: false,
            current_temperature: Some(4500),
        }),
    };
    [
        Event::Select(Page::Displays),
        Event::Displays(DisplaysEvent::Heard(heard_nl)),
    ]
    .into_iter()
    .fold(appearance_light(), |state, event| step(state, event).0)
}

/// Settings → Displays (`#1450`): Night light enabled with Manual times and warmer temperature.
pub fn displays_manual() -> State {
    let heard_nl = NightLightHeard {
        config: NightLightConfig {
            enabled: true,
            schedule: NightLightSchedule::Manual,
            temperature: 3200,
            evening_begin: 1900,
            morning_begin: 600,
        },
        live: Some(NightLightLive {
            available: true,
            enabled: true,
            running: true,
            inhibited: false,
            current_temperature: Some(3200),
        }),
    };
    [
        Event::Select(Page::Displays),
        Event::Displays(DisplaysEvent::Heard(heard_nl)),
    ]
    .into_iter()
    .fold(appearance_dark(), |state, event| step(state, event).0)
}

fn ready_updates_snapshot() -> UpdatesSnapshot {
    UpdatesSnapshot {
        status: StatusKind::Staged {
            version: "26.12.1".to_owned(),
            digest: "sha256:9c4e18f".to_owned(),
            detail: "Downloaded and verified in the background. It applies the next time you restart, and a restart takes no longer than usual.".to_owned(),
            highlights: vec![
                Highlight {
                    icon: "layers".to_owned(),
                    title: "Crisper typography & Warm Charcoal materials".to_owned(),
                    detail: "Harmonized 10pt Inter & JetBrains Mono scale, concentric frost radii, and dark specular window rims.".to_owned(),
                    tag: "materials".to_owned(),
                },
                Highlight {
                    icon: "layout-grid".to_owned(),
                    title: "Workspace overview".to_owned(),
                    detail: "The pager, or a three-finger swipe, shows every workspace and window at once.".to_owned(),
                    tag: "desktop".to_owned(),
                },
            ],
        },
        last_checked: Some("Last checked today at 07:02".to_owned()),
        deployments: vec![
            DeploymentEntry {
                role: DeploymentRole::Next,
                version: "26.12.1".to_owned(),
                digest: "sha256:9c4e18f".to_owned(),
                summary: "Ready · applies on next restart".to_owned(),
                meta: "verified signature".to_owned(),
                can_rollback: false,
            },
            DeploymentEntry {
                role: DeploymentRole::Running,
                version: "26.11.3".to_owned(),
                digest: "sha256:8a4f2c1".to_owned(),
                summary: "Running now · installed 21 November".to_owned(),
                meta: "Fedora 42 base".to_owned(),
                can_rollback: false,
            },
            DeploymentEntry {
                role: DeploymentRole::Previous,
                version: "26.10.2".to_owned(),
                digest: "sha256:3e91b04".to_owned(),
                summary: "Kept so you can go back if something is wrong".to_owned(),
                meta: "pinned".to_owned(),
                can_rollback: true,
            },
        ],
        layers: LayerStatus {
            flatpak: LayerSummary {
                status: "14 apps, all up to date".to_owned(),
            },
            vscode: LayerSummary {
                status: "Up to date · commit 8f4c12a".to_owned(),
            },
            firmware: FirmwareSummary {
                pending_count: 1,
                status: "System Firmware 1.14 waiting · requires AC power".to_owned(),
                device: Some("System Firmware 1.14".to_owned()),
            },
        },
    }
}

/// `m2-1-system-updates`: Alder 26.12.1 staged and ready for next restart (light).
pub fn updates_ready() -> State {
    [
        Event::Select(Page::SystemUpdates),
        Event::Updates(UpdatesEvent::Snapshot(Box::new(ready_updates_snapshot()))),
    ]
    .into_iter()
    .fold(appearance_light(), |state, event| step(state, event).0)
}

/// `m2-1-system-updates` (dark): Alder 26.12.1 staged and ready for next restart.
pub fn updates_ready_dark() -> State {
    [
        Event::Select(Page::SystemUpdates),
        Event::Updates(UpdatesEvent::Snapshot(Box::new(ready_updates_snapshot()))),
    ]
    .into_iter()
    .fold(appearance_dark(), |state, event| step(state, event).0)
}

/// `#1366`: Rollback to 26.10.2 queued and waiting for next restart, offering Restart now and Cancel.
pub fn updates_rollback() -> State {
    let state = updates_ready();
    [
        Event::Updates(UpdatesEvent::RequestRollback),
        Event::Updates(UpdatesEvent::ConfirmRollback),
        Event::Updates(UpdatesEvent::RollbackQueued),
    ]
    .into_iter()
    .fold(state, |state, event| step(state, event).0)
}

/// System Updates when the update service could not be reached.
pub fn updates_error() -> State {
    [
        Event::Select(Page::SystemUpdates),
        Event::Updates(UpdatesEvent::CheckFailed(
            "Could not reach the update service. Check your connection and try again.".to_owned(),
        )),
    ]
    .into_iter()
    .fold(appearance_light(), |state, event| step(state, event).0)
}

/// System Updates when everything is current.
pub fn updates_up_to_date() -> State {
    let snapshot = UpdatesSnapshot {
        status: StatusKind::UpToDate {
            version: "26.12.1".to_owned(),
            detail: "Checked automatically in the background. Everything is current.".to_owned(),
        },
        last_checked: Some("Last checked today at 07:02".to_owned()),
        deployments: vec![
            DeploymentEntry {
                role: DeploymentRole::Running,
                version: "26.12.1".to_owned(),
                digest: "sha256:9c4e18f".to_owned(),
                summary: "Running now · installed today".to_owned(),
                meta: "Fedora 42 base".to_owned(),
                can_rollback: false,
            },
            DeploymentEntry {
                role: DeploymentRole::Previous,
                version: "26.11.3".to_owned(),
                digest: "sha256:8a4f2c1".to_owned(),
                summary: "Kept fallback so you can return if needed".to_owned(),
                meta: "pinned".to_owned(),
                can_rollback: true,
            },
        ],
        layers: LayerStatus {
            flatpak: LayerSummary {
                status: "14 apps, all up to date".to_owned(),
            },
            vscode: LayerSummary {
                status: "Up to date · commit 8f4c12a".to_owned(),
            },
            firmware: FirmwareSummary {
                pending_count: 0,
                status: "All device firmware is up to date".to_owned(),
                device: None,
            },
        },
    };
    [
        Event::Select(Page::SystemUpdates),
        Event::Updates(UpdatesEvent::Snapshot(Box::new(snapshot))),
    ]
    .into_iter()
    .fold(appearance_light(), |state, event| step(state, event).0)
}

/// `13l-settings-about-folder`: the mockup's laptop.
pub fn about() -> State {
    let machine = Machine::read(&FakeSystem {
        os_release: Some("VERSION_ID=26.12\nIMAGE_VERSION=26.12.1\n".to_owned()),
        machine_info: Some("PRETTY_HOSTNAME=\"Test laptop\"\n".to_owned()),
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

/// A page Alder has not written: Network, which opens in KDE's settings.
pub fn unwritten_page() -> State {
    step(appearance_light(), Event::Select(Page::Network)).0
}

/// A fixture by name, or `None` when there is no such fixture.
pub fn named(name: &str) -> Option<State> {
    match name {
        "appearance-light" => Some(appearance_light()),
        "appearance-dark" => Some(appearance_dark()),
        "appearance-error" => Some(appearance_error()),
        "appearance-managed" => Some(appearance_managed()),
        "appearance-unreadable" => Some(appearance_unreadable()),
        "wallpaper" => Some(wallpaper()),
        "wallpaper-own-dark" => Some(wallpaper_own_dark()),
        "displays" => Some(displays()),
        "displays-manual" => Some(displays_manual()),
        "sound" => Some(sound()),
        "sound-test" => Some(sound_test()),
        "power" => Some(power()),
        "power-desktop" => Some(power_desktop()),
        "updates-ready" => Some(updates_ready()),
        "updates-ready-dark" => Some(updates_ready_dark()),
        "updates-rollback" => Some(updates_rollback()),
        "updates-up-to-date" => Some(updates_up_to_date()),
        "updates-error" => Some(updates_error()),
        "about" => Some(about()),
        "unwritten-page" => Some(unwritten_page()),
        _ => None,
    }
}
