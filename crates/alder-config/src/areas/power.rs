//! `power.toml`: what the computer does when it is left alone, when its lid is closed and when
//! its power button is pressed (#418). PowerDevil does it; `powerdevilrc` is derived from this.
//!
//! The power mode is not here: it is power-profiles-daemon's, and Settings and quick settings ask
//! it.

use crate::schema::{Area, Fallback, Key, Schema};
use crate::value::Kind;

pub const AREA: Area = Area::new("power");

/// Minutes; 0 is never. A day is the most.
const MINUTES: Kind = Kind::Int { min: 0, max: 1440 };

pub static SCREEN_OFF_BATTERY: Key = Key {
    path: "screen_off.battery",
    kind: MINUTES,
    fallback: Fallback::Int(5),
    description: "Minutes without input before the screen turns off on battery; 0 never.",
    earlier: &[],
};
pub static SCREEN_OFF_PLUGGED_IN: Key = Key {
    path: "screen_off.plugged_in",
    kind: MINUTES,
    fallback: Fallback::Int(10),
    description: "Minutes without input before the screen turns off when plugged in, which a computer without a battery always is; 0 never.",
    earlier: &[],
};
pub static SLEEP_BATTERY: Key = Key {
    path: "sleep.battery",
    kind: MINUTES,
    fallback: Fallback::Int(15),
    description: "Minutes without input before the computer sleeps on battery; 0 never.",
    earlier: &[],
};
pub static SLEEP_PLUGGED_IN: Key = Key {
    path: "sleep.plugged_in",
    kind: MINUTES,
    fallback: Fallback::Int(0),
    description: "Minutes without input before the computer sleeps when plugged in; 0 never.",
    earlier: &[],
};
pub static LID: Key = Key {
    path: "lid",
    kind: Kind::OneOf(&["sleep", "screen_off", "lock", "nothing"]),
    fallback: Fallback::Text("sleep"),
    description: "What closing the lid does. With another display connected the computer keeps running.",
    earlier: &[],
};
pub static POWER_BUTTON: Key = Key {
    path: "power_button",
    kind: Kind::OneOf(&["ask", "sleep", "shut_down", "nothing"]),
    fallback: Fallback::Text("ask"),
    description: "What pressing the power button does.",
    earlier: &[],
};

// The keys with no table first: TOML writes them above the tables.
static KEYS: [Key; 6] = [
    LID,
    POWER_BUTTON,
    SCREEN_OFF_BATTERY,
    SCREEN_OFF_PLUGGED_IN,
    SLEEP_BATTERY,
    SLEEP_PLUGGED_IN,
];

pub static SCHEMA: Schema = Schema::new(AREA, &KEYS);
