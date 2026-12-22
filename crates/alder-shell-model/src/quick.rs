//! What the status group and the quick settings panel say about the machine
//! (`05-quick-settings.png`): tile labels and states, glyphs, the volume range, the
//! battery line, the power profiles. Pure: the edge reads NetworkManager, BlueZ, PipeWire,
//! power-profiles-daemon and UPower and hands the readings here.

use alder_domain::Millis;
use alder_domain::quantity::{self, Form};
use alder_view::{IconName, icon_name};

/// Wi-Fi as NetworkManager reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wifi {
    /// No Wi-Fi device (a desktop, a VM).
    Absent,
    Off,
    /// On; `network` is the connected network's name, if connected.
    On {
        network: Option<String>,
    },
}

/// Bluetooth as BlueZ reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Bluetooth {
    Absent,
    Off,
    /// On; `device` is the first connected device's name, if any.
    On {
        device: Option<String>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    PowerSaver,
    Balanced,
    Performance,
}

impl Profile {
    pub const ALL: [Profile; 3] = [Profile::PowerSaver, Profile::Balanced, Profile::Performance];

    /// power-profiles-daemon's name for it.
    pub fn id(self) -> &'static str {
        match self {
            Profile::PowerSaver => "power-saver",
            Profile::Balanced => "balanced",
            Profile::Performance => "performance",
        }
    }

    pub fn from_id(id: &str) -> Option<Profile> {
        Self::ALL.into_iter().find(|p| p.id() == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            Profile::PowerSaver => "Power saver",
            Profile::Balanced => "Balanced",
            Profile::Performance => "Performance",
        }
    }

    /// The next profile among those the machine offers, wrapping. `offered` is what the daemon
    /// lists; the current one stays if it is the only one.
    pub fn next_in(self, offered: &[Profile]) -> Profile {
        offered
            .iter()
            .cycle()
            .take(offered.len().saturating_mul(2))
            .skip_while(|p| **p != self)
            .nth(1)
            .copied()
            .unwrap_or(self)
    }
}

/// One tile of the panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tile {
    /// The glyph, by its name in Alder's icon set (`design/icons.toml`).
    pub icon: IconName,
    /// The line under the tile.
    pub label: String,
    /// Copper with dark text when on.
    pub active: bool,
    /// Whether the machine has the thing at all; an absent tile is drawn disabled.
    pub available: bool,
    /// The Settings page behind the tile's arrow segment. Only Wi-Fi, Bluetooth and the power
    /// mode have one (`05-quick-settings`); the others are plain toggles.
    pub arrow: Option<&'static str>,
    /// What a press on the tile does.
    pub press: Press,
}

/// What pressing a tile does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// Switch the thing (the power mode moves to the next one).
    Toggle,
    /// Nothing to switch yet: open the Settings page that sets it up.
    Open(&'static str),
}

const NETWORK_PAGE: &str = "kcm_networkmanagement";
const BLUETOOTH_PAGE: &str = "kcm_bluetooth";
const POWER_PAGE: &str = "kcm_powerdevilprofilesconfig";
const NIGHT_LIGHT_PAGE: &str = "kcm_nightlight";

pub fn wifi_tile(w: &Wifi) -> Tile {
    match w {
        Wifi::Absent => Tile {
            icon: icon_name!("wifi-off"),
            label: "No Wi-Fi".into(),
            active: false,
            available: false,
            arrow: Some(NETWORK_PAGE),
            press: Press::Toggle,
        },
        Wifi::Off => Tile {
            icon: icon_name!("wifi-off"),
            label: "Wi-Fi off".into(),
            active: false,
            available: true,
            arrow: Some(NETWORK_PAGE),
            press: Press::Toggle,
        },
        Wifi::On { network } => Tile {
            icon: icon_name!("wifi"),
            label: network.clone().unwrap_or_else(|| "Not connected".into()),
            active: true,
            available: true,
            arrow: Some(NETWORK_PAGE),
            press: Press::Toggle,
        },
    }
}

pub fn bluetooth_tile(b: &Bluetooth) -> Tile {
    match b {
        Bluetooth::Absent => Tile {
            icon: icon_name!("bluetooth-off"),
            label: "No Bluetooth".into(),
            active: false,
            available: false,
            arrow: Some(BLUETOOTH_PAGE),
            press: Press::Toggle,
        },
        Bluetooth::Off => Tile {
            icon: icon_name!("bluetooth-off"),
            label: "Bluetooth off".into(),
            active: false,
            available: true,
            arrow: Some(BLUETOOTH_PAGE),
            press: Press::Toggle,
        },
        Bluetooth::On { device } => Tile {
            icon: icon_name!("bluetooth"),
            label: device.clone().unwrap_or_else(|| "On".into()),
            active: true,
            available: true,
            arrow: Some(BLUETOOTH_PAGE),
            press: Press::Toggle,
        },
    }
}

/// The Dark style tile: copper while the desk is dark. `None` when the appearance service is not
/// running, which draws it disabled.
pub fn dark_style_tile(dark: Option<bool>) -> Tile {
    Tile {
        icon: icon_name!("contrast"),
        label: "Dark style".into(),
        active: dark == Some(true),
        available: dark.is_some(),
        arrow: None,
        press: Press::Toggle,
    }
}

/// The screen brightness as a percentage, from the device's value and its maximum. `None` when
/// the device has no brightness to set (a maximum of zero or less, as a desktop monitor reports).
pub fn brightness_percent(value: i32, max: i32) -> Option<u8> {
    if max <= 0 {
        return None;
    }
    let v = i64::from(value.clamp(0, max));
    let half = i64::from(max).checked_div(2)?;
    let pct = v
        .saturating_mul(100)
        .saturating_add(half)
        .checked_div(i64::from(max))?;
    u8::try_from(pct.clamp(0, 100)).ok()
}

/// The device value for a slider position, never below 1 so the screen cannot be turned black
/// from the panel. `None` when the device has no brightness to set.
pub fn brightness_value(percent: u8, max: i32) -> Option<i32> {
    if max <= 0 {
        return None;
    }
    let p = i64::from(percent.min(100));
    let v = p
        .saturating_mul(i64::from(max))
        .saturating_add(50)
        .checked_div(100)?;
    i32::try_from(v.clamp(1, i64::from(max))).ok()
}

/// A media player on the session bus (MPRIS), as read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Player {
    /// The bus name, `org.mpris.MediaPlayer2.<name>`.
    pub bus: String,
    pub playback: Playback,
    pub title: String,
    pub artist: String,
    /// `mpris:artUrl` as the player gave it; empty when it gave none.
    pub art: String,
}

/// MPRIS `PlaybackStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Playback {
    Playing,
    Paused,
    Stopped,
}

impl Playback {
    /// From MPRIS's word for it; anything else is not playing anything.
    pub fn from_status(status: &str) -> Playback {
        match status {
            "Playing" => Playback::Playing,
            "Paused" => Playback::Paused,
            _ => Playback::Stopped,
        }
    }
}

/// The cover art URL the panel may read: a file on this machine. The panel fetches nothing over
/// the network, so any other URL is drawn like no art at all.
pub fn local_art(url: &str) -> Option<&str> {
    let path = url.strip_prefix("file://")?;
    let path = path.strip_prefix("localhost").unwrap_or(path);
    path.starts_with('/').then_some(url)
}

/// The media card (`05-quick-settings`): the player to show, or `None` and there is no card. A
/// playing player wins over a paused one (kept, so it can be resumed); among equals the first
/// listed does. A stopped player, or one with no title, is not playing anything.
pub fn media_card(players: &[Player]) -> Option<&Player> {
    let shown = || {
        players
            .iter()
            .filter(|p| p.playback != Playback::Stopped && !p.title.trim().is_empty())
    };
    shown()
        .find(|p| p.playback == Playback::Playing)
        .or_else(|| shown().next())
}

/// The glyph on the media card's cover when the player has no art the panel can read.
pub fn no_cover_icon() -> IconName {
    icon_name!("music")
}

/// The Do not disturb tile: copper while toasts are held back. `None` when the notification
/// service is not running, which draws it disabled.
pub fn dnd_tile(on: Option<bool>) -> Tile {
    Tile {
        icon: icon_name!("moon"),
        label: "Do not disturb".into(),
        active: on == Some(true),
        available: on.is_some(),
        arrow: None,
        press: Press::Toggle,
    }
}

/// What the compositor says about its Night light.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NightLight {
    /// No Night light to ask (not KWin, or the screen has no colour control).
    Absent,
    /// Set up but switched off in Settings.
    Off,
    /// Warming the screen now or when the evening comes.
    On,
    /// Set up, and held off from the panel until it is tapped again.
    Paused,
}

/// The Night light tile: copper while it is on. An `Off` one has no schedule to switch, so a
/// press opens the page that sets one up; only a machine without Night light disables it.
pub fn night_light_tile(n: NightLight) -> Tile {
    Tile {
        icon: icon_name!("sunset"),
        label: match n {
            NightLight::Absent => "No Night light",
            NightLight::Off | NightLight::On | NightLight::Paused => "Night light",
        }
        .into(),
        active: n == NightLight::On,
        available: n != NightLight::Absent,
        arrow: None,
        press: match n {
            NightLight::Off => Press::Open(NIGHT_LIGHT_PAGE),
            NightLight::Absent | NightLight::On | NightLight::Paused => Press::Toggle,
        },
    }
}

/// The power-mode tile is never copper: a mode is a choice, not an on/off switch.
pub fn profile_tile(p: Option<Profile>) -> Tile {
    match p {
        Some(p) => Tile {
            icon: icon_name!("gauge"),
            label: p.label().into(),
            active: false,
            available: true,
            arrow: Some(POWER_PAGE),
            press: Press::Toggle,
        },
        None => Tile {
            icon: icon_name!("gauge"),
            label: "No power modes".into(),
            active: false,
            available: false,
            arrow: Some(POWER_PAGE),
            press: Press::Toggle,
        },
    }
}

/// Output volume in percent, 0 to 100 (the slider does not boost past 100).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Volume {
    pub percent: u8,
    pub muted: bool,
}

impl Volume {
    /// From PipeWire's fraction (`0.55`), clamped.
    pub fn from_fraction(f: f64, muted: bool) -> Volume {
        let pct = (f * 100.0).round().clamp(0.0, 100.0);
        Volume {
            percent: (0..=100u8).find(|n| f64::from(*n) >= pct).unwrap_or(100),
            muted,
        }
    }

    pub fn fraction(self) -> f64 {
        f64::from(self.percent) / 100.0
    }

    /// Three strengths, and the crossed speaker for silence: muted or at zero.
    pub fn icon(self) -> IconName {
        match (self.muted, self.percent) {
            (true, _) | (_, 0) => icon_name!("volume-x"),
            (_, 1..=20) => icon_name!("volume"),
            (_, 21..=60) => icon_name!("volume-1"),
            _ => icon_name!("volume-2"),
        }
    }
}

/// The battery as UPower reports it. `None` where the machine has none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
    /// Seconds to empty (discharging) or to full (charging); 0 when unknown.
    pub seconds: u32,
}

impl Battery {
    /// The bolt while charging; otherwise how full, with a warning at the bottom.
    pub fn icon(self) -> IconName {
        match (self.charging, self.percent) {
            (true, _) => icon_name!("battery-charging"),
            (_, 0..=10) => icon_name!("battery-warning"),
            (_, 11..=30) => icon_name!("battery-low"),
            (_, 31..=84) => icon_name!("battery-medium"),
            _ => icon_name!("battery-full"),
        }
    }

    /// "82%" and, when known, "about 5 h 20 min left" (or "until full").
    pub fn lines(self) -> (String, String) {
        let pct = format!("{}%", self.percent);
        if self.seconds == 0 {
            return (
                pct,
                if self.charging {
                    "charging".into()
                } else {
                    String::new()
                },
            );
        }
        let left = quantity::remaining(
            Millis(u64::from(self.seconds).saturating_mul(1000)),
            Form::Compact,
        );
        if self.charging {
            let about = if left.about { "about " } else { "" };
            (pct, format!("{about}{} until full", left.span))
        } else {
            (pct, left.to_string())
        }
    }
}

/// The status group's glyphs, in order: network, volume, battery (when there is one). Without
/// Wi-Fi (no device, or switched off) the network is the wired port.
pub fn status_icons(wifi: &Wifi, volume: Volume, battery: Option<Battery>) -> Vec<IconName> {
    let net = match wifi {
        Wifi::On { network: Some(_) } => icon_name!("wifi"),
        Wifi::On { network: None } => icon_name!("wifi-off"),
        Wifi::Off | Wifi::Absent => icon_name!("ethernet-port"),
    };
    let mut v = vec![net, volume.icon()];
    if let Some(b) = battery {
        v.push(b.icon());
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        // The slider and the device agree: a position set comes back as the same position, and the
        // device value is always in 1..=max.
        #[test]
        fn a_brightness_set_reads_back_the_same(percent in 1u8..=100, max in 1i32..100_000) {
            let v = brightness_value(percent, max);
            prop_assert!(v.is_some_and(|v| (1..=max).contains(&v)));
            if max >= 100 {
                prop_assert_eq!(brightness_percent(v.unwrap_or(0), max), Some(percent));
            }
        }

        #[test]
        fn brightness_is_total(value in any::<i32>(), max in any::<i32>(), percent in any::<u8>()) {
            let p = brightness_percent(value, max);
            prop_assert!(p.is_none() == (max <= 0) && p.is_none_or(|p| p <= 100));
            prop_assert_eq!(brightness_value(percent, max).is_none(), max <= 0);
        }
    }

    /// Whether the generated icon theme (`design/icons.toml`) holds the glyph.
    fn in_the_set(name: &IconName) -> bool {
        let theme = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../image/rootfs/usr/share/icons/Alder/symbolic");
        ["actions", "categories", "devices", "mimetypes", "status"]
            .iter()
            .any(|c| {
                theme
                    .join(c)
                    .join(format!("{}-symbolic.svg", name.as_str()))
                    .is_file()
            })
    }

    /// How loud a volume glyph says it is.
    fn waves(v: Volume) -> usize {
        ["volume-x", "volume", "volume-1", "volume-2"]
            .iter()
            .position(|n| *n == v.icon().as_str())
            .unwrap_or(usize::MAX)
    }

    /// How full a battery glyph says it is.
    fn bars(b: Battery) -> usize {
        [
            "battery-warning",
            "battery-low",
            "battery-medium",
            "battery-full",
        ]
        .iter()
        .position(|n| *n == b.icon().as_str())
        .unwrap_or(usize::MAX)
    }

    // Every input of every glyph function, not a sample: the domains are small enough to walk.
    #[test]
    fn every_state_has_a_glyph_in_the_generated_set() {
        let on = || Some("x".to_owned());
        let mut glyphs = Vec::new();
        for w in [
            Wifi::Absent,
            Wifi::Off,
            Wifi::On { network: None },
            Wifi::On { network: on() },
        ] {
            glyphs.push(wifi_tile(&w).icon);
            glyphs.extend(status_icons(
                &w,
                Volume {
                    percent: 0,
                    muted: true,
                },
                None,
            ));
        }
        for b in [
            Bluetooth::Absent,
            Bluetooth::Off,
            Bluetooth::On { device: None },
        ] {
            glyphs.push(bluetooth_tile(&b).icon);
        }
        for flag in [None, Some(false), Some(true)] {
            glyphs.push(dark_style_tile(flag).icon);
            glyphs.push(dnd_tile(flag).icon);
        }
        for n in [
            NightLight::Absent,
            NightLight::Off,
            NightLight::On,
            NightLight::Paused,
        ] {
            glyphs.push(night_light_tile(n).icon);
        }
        glyphs.push(profile_tile(None).icon);
        glyphs.push(no_cover_icon());
        glyphs.extend(Profile::ALL.map(|p| profile_tile(Some(p)).icon));
        for percent in 0..=u8::MAX {
            for muted in [false, true] {
                glyphs.push(Volume { percent, muted }.icon());
            }
            for charging in [false, true] {
                glyphs.push(
                    Battery {
                        percent,
                        charging,
                        seconds: 0,
                    }
                    .icon(),
                );
            }
        }
        for g in glyphs {
            assert!(in_the_set(&g), "{} is not in the icon set", g.as_str());
        }
    }

    fn player(bus: &str, playback: Playback, title: &str) -> Player {
        Player {
            bus: bus.into(),
            playback,
            title: title.into(),
            artist: String::new(),
            art: String::new(),
        }
    }

    #[test]
    fn the_media_card_prefers_what_is_playing_and_is_absent_with_nothing_to_show() {
        assert_eq!(media_card(&[]), None);
        let paused = player("a", Playback::Paused, "Paused song");
        let playing = player("b", Playback::Playing, "Live song");
        let blank = player("c", Playback::Playing, "  ");
        let stopped = player("d", Playback::Stopped, "Old song");
        assert_eq!(
            media_card(&[paused.clone(), playing.clone()]),
            Some(&playing)
        );
        assert_eq!(media_card(std::slice::from_ref(&paused)), Some(&paused));
        assert_eq!(media_card(&[blank, stopped]), None);
    }

    #[test]
    fn cover_art_is_only_ever_a_local_file() {
        assert_eq!(local_art("file:///tmp/a.png"), Some("file:///tmp/a.png"));
        assert!(local_art("file://localhost/tmp/a.png").is_some());
        for url in [
            "",
            "https://example.org/a.png",
            "file://host/a.png",
            "/a.png",
        ] {
            assert_eq!(local_art(url), None, "{url}");
        }
        assert_eq!(Playback::from_status("Playing"), Playback::Playing);
        assert_eq!(Playback::from_status("Paused"), Playback::Paused);
        assert_eq!(Playback::from_status("?"), Playback::Stopped);
    }

    proptest! {
        // Whatever is listed, the card is a listed player that is not stopped, and a playing titled
        // player is never passed over for a paused one.
        #[test]
        fn the_media_card_is_a_listed_player_and_playing_wins(
            flags in proptest::collection::vec((0u8..3, "[a-z ]{0,3}"), 0..8),
        ) {
            let players: Vec<Player> = flags
                .iter()
                .enumerate()
                .map(|(i, (k, t))| {
                    let state = [Playback::Playing, Playback::Paused, Playback::Stopped]
                        .get(usize::from(*k))
                        .copied()
                        .unwrap_or(Playback::Stopped);
                    player(&i.to_string(), state, t)
                })
                .collect();
            let card = media_card(&players);
            prop_assert!(card.is_none_or(|c| players.contains(c) && c.playback != Playback::Stopped));
            let any_playing = players
                .iter()
                .any(|p| p.playback == Playback::Playing && !p.title.trim().is_empty());
            prop_assert_eq!(card.is_some_and(|c| c.playback == Playback::Playing), any_playing);
        }
    }

    #[test]
    fn only_wifi_bluetooth_and_the_power_mode_have_an_arrow() {
        for t in [
            wifi_tile(&Wifi::Absent),
            wifi_tile(&Wifi::Off),
            bluetooth_tile(&Bluetooth::Off),
            profile_tile(Some(Profile::Balanced)),
            profile_tile(None),
        ] {
            assert!(t.arrow.is_some() && t.press == Press::Toggle, "{}", t.label);
        }
        for t in [
            dnd_tile(Some(false)),
            dark_style_tile(Some(false)),
            night_light_tile(NightLight::Off),
            night_light_tile(NightLight::On),
        ] {
            assert_eq!(t.arrow, None, "{}", t.label);
        }
    }

    #[test]
    fn dnd_and_night_light_are_copper_only_when_on_and_tappable_only_when_there() {
        assert!(dnd_tile(Some(true)).active && dnd_tile(Some(true)).available);
        assert!(!dnd_tile(Some(false)).active && dnd_tile(Some(false)).available);
        assert!(!dnd_tile(None).available);
        for (n, active, available) in [
            (NightLight::Absent, false, false),
            (NightLight::Off, false, true),
            (NightLight::On, true, true),
            (NightLight::Paused, false, true),
        ] {
            let t = night_light_tile(n);
            assert_eq!((t.active, t.available), (active, available), "{n:?}");
            assert_eq!(t.press == Press::Toggle, n != NightLight::Off, "{n:?}");
        }
    }

    #[test]
    fn tiles_say_what_the_mockup_says() {
        let w = wifi_tile(&Wifi::On {
            network: Some("Fenwick 5G".into()),
        });
        assert!(w.active && w.label == "Fenwick 5G");
        let b = bluetooth_tile(&Bluetooth::On {
            device: Some("WH-1000XM5".into()),
        });
        assert!(b.active && b.label == "WH-1000XM5");
        let p = profile_tile(Some(Profile::Balanced));
        assert!(!p.active && p.label == "Balanced");
        assert!(!wifi_tile(&Wifi::Absent).available);
        assert!(dark_style_tile(Some(true)).active);
        assert!(!dark_style_tile(Some(false)).active && dark_style_tile(Some(false)).available);
        assert!(!dark_style_tile(None).available);
    }

    #[test]
    fn battery_line() {
        let b = Battery {
            percent: 82,
            charging: false,
            seconds: 5 * 3600 + 20 * 60,
        };
        assert_eq!(b.lines(), ("82%".into(), "about 5 h 20 min left".into()));
        let c = Battery {
            percent: 40,
            charging: true,
            seconds: 45 * 60,
        };
        assert_eq!(c.lines().1, "45 min until full");
        assert_eq!(
            Battery {
                percent: 9,
                charging: false,
                seconds: 0
            }
            .lines()
            .1,
            ""
        );
    }

    #[test]
    fn profiles_cycle_among_those_offered() {
        let all = Profile::ALL;
        assert_eq!(Profile::PowerSaver.next_in(&all), Profile::Balanced);
        assert_eq!(Profile::Performance.next_in(&all), Profile::PowerSaver);
        let two = [Profile::PowerSaver, Profile::Balanced];
        assert_eq!(Profile::Balanced.next_in(&two), Profile::PowerSaver);
        assert_eq!(Profile::Performance.next_in(&two), Profile::Performance);
        assert_eq!(Profile::from_id("balanced"), Some(Profile::Balanced));
        assert_eq!(Profile::from_id("x"), None);
    }

    #[test]
    fn status_group_has_a_battery_only_when_there_is_one() {
        let v = Volume {
            percent: 50,
            muted: false,
        };
        assert_eq!(status_icons(&Wifi::Absent, v, None).len(), 2);
        let b = Battery {
            percent: 82,
            charging: false,
            seconds: 0,
        };
        assert_eq!(status_icons(&Wifi::Absent, v, Some(b)).len(), 3);
    }

    proptest! {
        #[test]
        fn volume_stays_in_range(f in -5.0f64..5.0, muted in any::<bool>()) {
            let v = Volume::from_fraction(f, muted);
            prop_assert!(v.percent <= 100);
            prop_assert!(v.fraction() >= 0.0 && v.fraction() <= 1.0);
        }

        #[test]
        fn a_louder_volume_never_draws_fewer_waves(a in 0u8..=100, b in 0u8..=100) {
            let at = |percent| waves(Volume { percent, muted: false });
            prop_assert!(at(a.min(b)) <= at(a.max(b)));
            prop_assert_eq!(at(a) == 0, a == 0);
        }

        #[test]
        fn a_fuller_battery_never_draws_fewer_bars(a in 0u8..=100, b in 0u8..=100) {
            let at = |percent| bars(Battery { percent, charging: false, seconds: 0 });
            prop_assert!(at(a.min(b)) <= at(a.max(b)) && at(a.max(b)) < 4);
        }

        #[test]
        fn muted_always_shows_muted(p in 0u8..=100) {
            prop_assert_eq!(Volume { percent: p, muted: true }.icon(), icon_name!("volume-x"));
        }

        #[test]
        fn next_profile_is_always_offered_or_current(i in 0usize..3, mask in 1u8..8) {
            let offered: Vec<Profile> = Profile::ALL.iter().enumerate()
                .filter(|(k, _)| mask & (1 << k) != 0).map(|(_, p)| *p).collect();
            let cur = Profile::ALL.get(i).copied().unwrap_or(Profile::Balanced);
            let n = cur.next_in(&offered);
            prop_assert!(offered.contains(&n) || n == cur);
        }
    }
}
