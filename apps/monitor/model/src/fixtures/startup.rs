//! `14k`: the Startup apps fixture (`startup-apps`), with measured first-minute
//! impact and estimated sign-in savings. Groves startup remains deferred per
//! Monitor RFC Q7.
use super::*;
use crate::startup::{FirstMinute, StartupEntry, StartupState};
use alder_apps::{AppEntry, FakeApps, Fixture};
use alder_domain::{AppId, Millis};

/// Pre-populated `StartupState` for `--fixture startup-apps`.
pub fn startup_apps_state() -> Option<StartupState> {
    let entries = vec![
        StartupEntry {
            id: AppId::new("com.google.Chrome"),
            name: Text::new("Chrome"),
            description: Some(Text::new("Opens the tabs you had when you signed out")),
            app_icon: AppIconName::new("web").ok(),
            icon: None,
            desktop_icon: None,
            enabled: true,
            pending: None,
            observation: Some(FirstMinute {
                cpu: Millis(4_200),
                peak_memory: Bytes::new(820_000_000),
                sign_in_cost: Some(Millis(2_100)),
            }),
        },
        StartupEntry {
            id: AppId::new("dev.alderlinux.Terminal"),
            name: Text::new("Terminal"),
            description: Some(Text::new("Opens in the default grove, work")),
            app_icon: AppIconName::new("terminal").ok(),
            icon: None,
            desktop_icon: None,
            enabled: true,
            pending: None,
            observation: Some(FirstMinute {
                cpu: Millis(350),
                peak_memory: Bytes::new(68_000_000),
                sign_in_cost: Some(Millis(300)),
            }),
        },
        StartupEntry {
            id: AppId::new("net.syncthing.Syncthing"),
            name: Text::new("Syncthing"),
            description: Some(Text::new(
                "Keeps ~/Sync up to date · runs in the background",
            )),
            app_icon: None,
            icon: IconName::new("refresh-cw").ok(),
            desktop_icon: None,
            enabled: true,
            pending: None,
            observation: Some(FirstMinute {
                cpu: Millis(1_400),
                peak_memory: Bytes::new(190_000_000),
                sign_in_cost: Some(Millis(900)),
            }),
        },
        StartupEntry {
            id: AppId::new("org.mozilla.Thunderbird"),
            name: Text::new("Thunderbird"),
            description: Some(Text::new("Checks mail in the background")),
            app_icon: AppIconName::new("mail").ok(),
            icon: None,
            desktop_icon: None,
            enabled: false,
            pending: None,
            observation: None,
        },
    ];
    Some(StartupState::from_entries(entries, Some(Millis(9_000))))
}

/// Scripted [`FakeApps`] matching `startup_apps_state()` so fixture toggles stay
/// in memory and never touch `~/.config/autostart`.
pub fn startup_apps_fake() -> FakeApps {
    let entries = vec![
        AppEntry::new(AppId::new("com.google.Chrome"), "Chrome"),
        AppEntry::new(AppId::new("dev.alderlinux.Terminal"), "Terminal"),
        AppEntry::new(AppId::new("net.syncthing.Syncthing"), "Syncthing"),
        AppEntry::new(AppId::new("org.mozilla.Thunderbird"), "Thunderbird"),
    ];
    FakeApps::new(&Fixture {
        entries,
        defaults: Vec::new(),
        terminal: Some(AppId::new("dev.alderlinux.Terminal")),
        startup: vec![
            AppId::new("com.google.Chrome"),
            AppId::new("dev.alderlinux.Terminal"),
            AppId::new("net.syncthing.Syncthing"),
        ],
    })
}

/// Full `Readings` for `--fixture startup-apps` (matching sidebar count of 3).
pub fn startup_apps() -> Option<Readings> {
    let mut r = overview_building()?;
    r.startup_apps = Some(3);
    Some(r)
}
