//! What the status group and the quick settings panel say about the machine
//! (`m1-3-quick-settings.png`): tile labels and states, icon names, the volume range, the
//! battery line, the power profiles. Pure: the edge reads NetworkManager, BlueZ, PipeWire,
//! power-profiles-daemon and UPower and hands the readings here.

use alder_domain::Millis;
use alder_domain::quantity::{self, Form};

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
    /// The theme icon name.
    pub icon: &'static str,
    /// The line under the tile.
    pub label: String,
    /// Copper with dark text when on.
    pub active: bool,
    /// Whether the machine has the thing at all; an absent tile is drawn disabled.
    pub available: bool,
}

pub fn wifi_tile(w: &Wifi) -> Tile {
    match w {
        Wifi::Absent => Tile {
            icon: "network-wireless-disabled-symbolic",
            label: "No Wi-Fi".into(),
            active: false,
            available: false,
        },
        Wifi::Off => Tile {
            icon: "network-wireless-disabled-symbolic",
            label: "Wi-Fi off".into(),
            active: false,
            available: true,
        },
        Wifi::On { network } => Tile {
            icon: "network-wireless-symbolic",
            label: network.clone().unwrap_or_else(|| "Not connected".into()),
            active: true,
            available: true,
        },
    }
}

pub fn bluetooth_tile(b: &Bluetooth) -> Tile {
    match b {
        Bluetooth::Absent => Tile {
            icon: "bluetooth-disabled-symbolic",
            label: "No Bluetooth".into(),
            active: false,
            available: false,
        },
        Bluetooth::Off => Tile {
            icon: "bluetooth-disabled-symbolic",
            label: "Bluetooth off".into(),
            active: false,
            available: true,
        },
        Bluetooth::On { device } => Tile {
            icon: "bluetooth-symbolic",
            label: device.clone().unwrap_or_else(|| "On".into()),
            active: true,
            available: true,
        },
    }
}

/// The Dark style tile: copper while the desk is dark. `None` when the appearance service is not
/// running, which draws it disabled.
pub fn dark_style_tile(dark: Option<bool>) -> Tile {
    Tile {
        icon: "weather-clear-night-symbolic",
        label: "Dark style".into(),
        active: dark == Some(true),
        available: dark.is_some(),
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
    pub playing: bool,
    pub title: String,
    pub artist: String,
}

/// The media card (`05-quick-settings`): the player to show, or `None` and the card is absent and
/// the panel shorter. A playing player wins; among equals the first listed does. A player with no
/// title is not showing anything, so it never gets a card.
pub fn media_card(players: &[Player]) -> Option<&Player> {
    let titled = || players.iter().filter(|p| !p.title.trim().is_empty());
    titled().find(|p| p.playing).or_else(|| titled().next())
}

/// The Do not disturb tile: copper while toasts are held back. `None` when the notification
/// service is not running, which draws it disabled.
pub fn dnd_tile(on: Option<bool>) -> Tile {
    Tile {
        icon: "notifications-disabled-symbolic",
        label: "Do not disturb".into(),
        active: on == Some(true),
        available: on.is_some(),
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

/// The Night light tile: copper while it is on. Tapping an `Off` one has nothing to switch (the
/// schedule lives in Settings), so only `On` and `Paused` are tappable.
pub fn night_light_tile(n: NightLight) -> Tile {
    Tile {
        icon: "night-light-symbolic",
        label: match n {
            NightLight::Absent => "No Night light",
            NightLight::Off => "Night light off",
            NightLight::On => "Night light",
            NightLight::Paused => "Night light paused",
        }
        .into(),
        active: n == NightLight::On,
        available: matches!(n, NightLight::On | NightLight::Paused),
    }
}

/// The power-mode tile is never copper: a mode is a choice, not an on/off switch.
pub fn profile_tile(p: Option<Profile>) -> Tile {
    match p {
        Some(p) => Tile {
            icon: "speedometer-symbolic",
            label: p.label().into(),
            active: false,
            available: true,
        },
        None => Tile {
            icon: "speedometer-symbolic",
            label: "No power modes".into(),
            active: false,
            available: false,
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

    pub fn icon(self) -> &'static str {
        match (self.muted, self.percent) {
            (true, _) | (_, 0) => "audio-volume-muted-symbolic",
            (_, 1..=33) => "audio-volume-low-symbolic",
            (_, 34..=66) => "audio-volume-medium-symbolic",
            _ => "audio-volume-high-symbolic",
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
    pub fn icon(self) -> &'static str {
        match (self.charging, self.percent) {
            (true, _) => "battery-good-charging-symbolic",
            (_, 0..=10) => "battery-empty-symbolic",
            (_, 11..=30) => "battery-low-symbolic",
            (_, 31..=70) => "battery-good-symbolic",
            _ => "battery-full-symbolic",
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

/// The status group's icons, in order: network, volume, battery (when there is one).
pub fn status_icons(wifi: &Wifi, volume: Volume, battery: Option<Battery>) -> Vec<&'static str> {
    let net = match wifi {
        Wifi::On { network: Some(_) } => "network-wireless-symbolic",
        Wifi::On { network: None } => "network-wireless-offline-symbolic",
        Wifi::Off | Wifi::Absent => "network-wired-symbolic",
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

    fn player(bus: &str, playing: bool, title: &str) -> Player {
        Player {
            bus: bus.into(),
            playing,
            title: title.into(),
            artist: String::new(),
        }
    }

    #[test]
    fn the_media_card_prefers_what_is_playing_and_is_absent_with_nothing_to_show() {
        assert_eq!(media_card(&[]), None);
        let paused = player("a", false, "Paused song");
        let playing = player("b", true, "Live song");
        let blank = player("c", true, "  ");
        assert_eq!(
            media_card(&[paused.clone(), playing.clone()]),
            Some(&playing)
        );
        assert_eq!(media_card(std::slice::from_ref(&paused)), Some(&paused));
        assert_eq!(media_card(&[blank]), None);
    }

    proptest! {
        // Whatever is listed, the card is one of the listed players, and a playing titled player is
        // never passed over for a paused one.
        #[test]
        fn the_media_card_is_a_listed_player_and_playing_wins(
            flags in proptest::collection::vec((any::<bool>(), "[a-z ]{0,3}"), 0..8),
        ) {
            let players: Vec<Player> = flags
                .iter()
                .enumerate()
                .map(|(i, (on, t))| player(&i.to_string(), *on, t))
                .collect();
            let card = media_card(&players);
            prop_assert!(card.is_none_or(|c| players.contains(c)));
            let any_playing = players.iter().any(|p| p.playing && !p.title.trim().is_empty());
            prop_assert_eq!(card.is_some_and(|c| c.playing), any_playing);
        }
    }

    #[test]
    fn dnd_and_night_light_are_copper_only_when_on_and_tappable_only_when_there() {
        assert!(dnd_tile(Some(true)).active && dnd_tile(Some(true)).available);
        assert!(!dnd_tile(Some(false)).active && dnd_tile(Some(false)).available);
        assert!(!dnd_tile(None).available);
        for (n, active, available) in [
            (NightLight::Absent, false, false),
            (NightLight::Off, false, false),
            (NightLight::On, true, true),
            (NightLight::Paused, false, true),
        ] {
            let t = night_light_tile(n);
            assert_eq!((t.active, t.available), (active, available), "{n:?}");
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
        fn muted_always_shows_muted(p in 0u8..=100) {
            prop_assert_eq!(Volume { percent: p, muted: true }.icon(), "audio-volume-muted-symbolic");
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
