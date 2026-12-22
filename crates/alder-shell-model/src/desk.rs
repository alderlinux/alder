//! What the shell takes from `desk.toml`: the pinned apps and the quick settings tiles, as the
//! configuration (`alder-config`, #593) gives them.
//!
//! The configuration keeps the last good value of every key (claim CF2), so a [`Desk`] that only
//! ever sees `Apply` commands shows what the last good file said, whatever was written since.
//! "Pin" and "unpin" are functions of the list: the app writes the result with the store.
//!
//! `$ALDER_PINS` (comma separated) overrides the file. It exists for tests and fixtures that
//! start a shell on a bare machine; nothing a person sets up should use it.

use alder_config::areas::desk;
use alder_config::reload::Command;
use alder_config::{Config, Value};

/// A tile of the quick settings panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuickTile {
    Wifi,
    Bluetooth,
    DoNotDisturb,
    NightLight,
    DarkStyle,
    PowerProfile,
}

impl QuickTile {
    /// The tile named in `desk.toml`.
    pub fn from_id(id: &str) -> Option<QuickTile> {
        match id {
            "wifi" => Some(QuickTile::Wifi),
            "bluetooth" => Some(QuickTile::Bluetooth),
            "do_not_disturb" => Some(QuickTile::DoNotDisturb),
            "night_light" => Some(QuickTile::NightLight),
            "dark_style" => Some(QuickTile::DarkStyle),
            "power_profile" => Some(QuickTile::PowerProfile),
            _ => None,
        }
    }
}

impl QuickTile {
    /// Every tile there is, in the order the panel offers them when none is chosen.
    pub const ALL: [QuickTile; 6] = [
        QuickTile::Wifi,
        QuickTile::Bluetooth,
        QuickTile::DoNotDisturb,
        QuickTile::NightLight,
        QuickTile::DarkStyle,
        QuickTile::PowerProfile,
    ];

    /// The name in `desk.toml`; `from_id` reads it back.
    pub fn id(self) -> &'static str {
        match self {
            QuickTile::Wifi => "wifi",
            QuickTile::Bluetooth => "bluetooth",
            QuickTile::DoNotDisturb => "do_not_disturb",
            QuickTile::NightLight => "night_light",
            QuickTile::DarkStyle => "dark_style",
            QuickTile::PowerProfile => "power_profile",
        }
    }

    /// What the edit list calls it.
    pub fn name(self) -> &'static str {
        match self {
            QuickTile::Wifi => "Wi-Fi",
            QuickTile::Bluetooth => "Bluetooth",
            QuickTile::DoNotDisturb => "Do not disturb",
            QuickTile::NightLight => "Night light",
            QuickTile::DarkStyle => "Dark style",
            QuickTile::PowerProfile => "Power mode",
        }
    }
}

/// Which way a tile moves in the edit list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shift {
    Earlier,
    Later,
}

/// `shown` with `tile` moved one place; at the end of the list it stays where it is.
pub fn shifted(shown: &[QuickTile], tile: QuickTile, by: Shift) -> Vec<QuickTile> {
    let mut next = shown.to_vec();
    let Some(at) = next.iter().position(|t| *t == tile) else {
        return next;
    };
    let to = match by {
        Shift::Earlier => at.checked_sub(1),
        Shift::Later => at.checked_add(1).filter(|i| *i < next.len()),
    };
    if let Some(to) = to {
        next.swap(at, to);
    }
    next
}

/// `shown` without `tile`.
pub fn hidden_from(shown: &[QuickTile], tile: QuickTile) -> Vec<QuickTile> {
    shown.iter().copied().filter(|t| *t != tile).collect()
}

/// `shown` with `tile` added at the end, if it is not there already.
pub fn shown_with(shown: &[QuickTile], tile: QuickTile) -> Vec<QuickTile> {
    let mut next = shown.to_vec();
    if !next.contains(&tile) {
        next.push(tile);
    }
    next
}

/// The tiles that are not shown, in the order of [`QuickTile::ALL`].
pub fn not_shown(shown: &[QuickTile]) -> Vec<QuickTile> {
    QuickTile::ALL
        .into_iter()
        .filter(|t| !shown.contains(t))
        .collect()
}

fn texts(values: Vec<Value>) -> Vec<String> {
    values
        .into_iter()
        .filter_map(|v| match v {
            Value::Text(t) => Some(t),
            Value::Bool(_) | Value::Int(_) | Value::Num(_) | Value::List(_) | Value::Table(_) => {
                None
            }
        })
        .collect()
}

/// The pinned apps of a configuration, in order, without repeats.
pub fn pins(config: &Config) -> Vec<String> {
    let mut seen = Vec::new();
    for pin in texts(config.list(&desk::PINS)) {
        if !seen.contains(&pin) {
            seen.push(pin);
        }
    }
    seen
}

/// The quick settings tiles of a configuration, in order, without repeats.
pub fn tiles(config: &Config) -> Vec<QuickTile> {
    let mut shown = Vec::new();
    for id in texts(config.list(&desk::QUICK_TILES)) {
        if let Some(tile) = QuickTile::from_id(&id)
            && !shown.contains(&tile)
        {
            shown.push(tile);
        }
    }
    shown
}

/// `$ALDER_PINS`, when it is set: the pins it names, trimmed, without empty entries.
pub fn pins_override(from_env: Option<&str>) -> Option<Vec<String>> {
    from_env.map(|s| {
        s.split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect()
    })
}

/// `pins` with `app` added at the end, if it is not there already.
pub fn pinned(pins: &[String], app: &str) -> Vec<String> {
    let mut next = pins.to_vec();
    if !next.iter().any(|p| p == app) {
        next.push(app.to_owned());
    }
    next
}

/// `pins` without `app`.
pub fn unpinned(pins: &[String], app: &str) -> Vec<String> {
    pins.iter().filter(|p| *p != app).cloned().collect()
}

/// What the shell says when a pin cannot be written because `desk.toml` is a link into a place a
/// dotfiles tool owns: the file, where it leads, and that nothing was changed.
pub fn managed_notice(file: &str, target: &str) -> String {
    format!("{file} is managed by a dotfiles tool ({target}). Nothing was changed.")
}

/// The desk settings in force, as the shell shows them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Desk {
    pins: Vec<String>,
    tiles: Vec<QuickTile>,
}

impl Desk {
    pub fn from_config(config: &Config) -> Desk {
        Desk {
            pins: pins(config),
            tiles: tiles(config),
        }
    }

    /// Take what the reload machine says to apply; anything else changes nothing.
    pub fn apply(&mut self, command: &Command) {
        match command {
            Command::Apply { config, .. } => *self = Desk::from_config(config),
            Command::Report(_) | Command::Rewatch(_) => {}
        }
    }

    pub fn pins(&self) -> &[String] {
        &self.pins
    }

    pub fn tiles(&self) -> &[QuickTile] {
        &self.tiles
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AppId;
    use crate::WindowList;
    use alder_config::areas::desk::SCHEMA;
    use alder_config::reload::{Event, State, step};
    use alder_config::{Source, resolve};
    use proptest::prelude::*;

    fn default_desk() -> Desk {
        let (c, _) = resolve(&SCHEMA, &[]);
        Desk::from_config(&c)
    }

    #[test]
    fn a_fresh_desk_pins_the_everyday_apps_and_shows_every_tile() {
        let d = default_desk();
        assert_eq!(
            d.pins(),
            [
                "dev.alderlinux.Files",
                "dev.alderlinux.Terminal",
                "dev.alderlinux.Editor",
                "dev.alderlinux.Settings"
            ]
        );
        assert_eq!(
            d.tiles(),
            [
                QuickTile::Wifi,
                QuickTile::Bluetooth,
                QuickTile::DoNotDisturb,
                QuickTile::NightLight,
                QuickTile::DarkStyle,
                QuickTile::PowerProfile
            ]
        );
    }

    #[test]
    fn the_environment_override_is_trimmed_and_may_be_empty() {
        assert_eq!(pins_override(None), None);
        assert_eq!(pins_override(Some("")), Some(Vec::new()));
        assert_eq!(
            pins_override(Some(" a, b ,,c")),
            Some(vec!["a".into(), "b".into(), "c".into()])
        );
    }

    fn some_tiles() -> impl Strategy<Value = Vec<QuickTile>> {
        proptest::sample::subsequence(QuickTile::ALL.to_vec(), 0..=6).prop_shuffle()
    }

    #[test]
    fn every_tile_name_reads_back() {
        for t in QuickTile::ALL {
            assert_eq!(QuickTile::from_id(t.id()), Some(t));
        }
    }

    proptest! {
        // Editing never loses or repeats a tile: what is shown and what is not always make the whole.
        #[test]
        fn editing_keeps_every_tile_exactly_once(
            shown in some_tiles(),
            tile in proptest::sample::select(QuickTile::ALL.to_vec()),
            later in any::<bool>(),
        ) {
            let moved = shifted(&shown, tile, if later { Shift::Later } else { Shift::Earlier });
            let mut a = moved.clone();
            let mut b = shown.clone();
            a.sort_by_key(|t| t.id());
            b.sort_by_key(|t| t.id());
            prop_assert_eq!(a, b);
            for edited in [hidden_from(&shown, tile), shown_with(&shown, tile)] {
                let mut all: Vec<&str> = edited.iter().chain(not_shown(&edited).iter()).map(|t| t.id()).collect();
                let n = all.len();
                all.sort_unstable();
                all.dedup();
                prop_assert_eq!(all.len(), n);
                prop_assert_eq!(n, QuickTile::ALL.len());
            }
            prop_assert!(shown_with(&shown, tile).contains(&tile));
            prop_assert!(!hidden_from(&shown, tile).contains(&tile));
        }
    }

    #[test]
    fn a_tile_moves_one_place_and_stops_at_the_ends() {
        let l = [QuickTile::Wifi, QuickTile::Bluetooth, QuickTile::DarkStyle];
        assert_eq!(
            shifted(&l, QuickTile::Bluetooth, Shift::Earlier)[0],
            QuickTile::Bluetooth
        );
        assert_eq!(shifted(&l, QuickTile::Wifi, Shift::Earlier), l);
        assert_eq!(shifted(&l, QuickTile::DarkStyle, Shift::Later), l);
        assert_eq!(
            shifted(&l, QuickTile::NightLight, Shift::Later),
            l,
            "a tile not shown does not move"
        );
    }

    proptest! {
        #[test]
        fn pinning_twice_is_pinning_once_and_unpinning_undoes_it(
            list in proptest::collection::vec("[a-z]{1,6}", 0..6),
            app in "[a-z]{1,6}",
        ) {
            let once = pinned(&list, &app);
            prop_assert_eq!(pinned(&once, &app), once.clone());
            prop_assert!(once.contains(&app));
            prop_assert!(!unpinned(&once, &app).contains(&app));
            if !list.contains(&app) {
                prop_assert_eq!(unpinned(&once, &app), list);
            }
        }
    }

    #[derive(Clone, Debug)]
    enum Edit {
        Pins(Vec<String>),
        BrokenSyntax,
        WrongType,
        Gone,
    }

    fn edit() -> impl Strategy<Value = Edit> {
        prop_oneof![
            proptest::collection::vec("[a-z]{1,5}(\\.[a-z]{1,5}){0,2}", 0..5).prop_map(Edit::Pins),
            Just(Edit::BrokenSyntax),
            Just(Edit::WrongType),
            Just(Edit::Gone),
        ]
    }

    proptest! {
        /// Claim: the taskbar shown is the taskbar of the pins of the last good configuration,
        /// whatever was written to the file in between.
        #[test]
        fn the_taskbar_shown_follows_the_last_good_pins(edits in proptest::collection::vec(edit(), 0..12)) {
            let mut state = State::new(SCHEMA);
            let mut shown = default_desk();
            let mut good: Vec<String> = shown.pins().to_vec();
            let list = WindowList::new();
            for e in edits {
                let event = match &e {
                    Edit::Pins(names) => {
                        good = names.iter().fold(Vec::new(), |acc, n| pinned(&acc, n));
                        let quoted: Vec<String> = names.iter().map(|n| format!("\"{n}\"")).collect();
                        Event::Text { source: Source::User, text: format!("[taskbar]\npins = [{}]\n", quoted.join(", ")) }
                    }
                    Edit::BrokenSyntax => Event::Text { source: Source::User, text: "[taskbar\npins = [".into() },
                    Edit::WrongType => Event::Text { source: Source::User, text: "[taskbar]\npins = 5\n".into() },
                    Edit::Gone => {
                        good = default_desk().pins().to_vec();
                        Event::Gone { source: Source::User }
                    }
                };
                let (next, commands) = step(state, event);
                state = next;
                for c in &commands {
                    shown.apply(c);
                }
                let ids = |p: &[String]| p.iter().map(|s| AppId::new(s)).collect::<Vec<_>>();
                prop_assert_eq!(
                    list.taskbar(&ids(shown.pins())),
                    list.taskbar(&ids(&good))
                );
            }
        }
    }
}
