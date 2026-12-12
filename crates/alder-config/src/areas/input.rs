//! `input.toml`: the keyboard, the pointer and the touchpad.
//!
//! A setting a device decides for itself (tapping, natural scrolling, typing detection) is
//! `"default"`, `"on"` or `"off"`: `"default"` leaves libinput's own choice for that device, which
//! is what a fresh desk does today. Not checked on a device.

use crate::schema::{Area, Fallback, Key, Schema};
use crate::value::Kind;

pub const AREA: Area = Area::new("input");

const THREE: Kind = Kind::OneOf(&["default", "on", "off"]);

pub static LAYOUTS: Key = Key {
    path: "keyboard.layouts",
    kind: Kind::List(&Kind::Text),
    fallback: Fallback::Texts(&["us"]),
    description: "The keyboard layouts, as \"layout\" or \"layout(variant)\", such as \"de(nodeadkeys)\".",
    earlier: &[],
};
pub static SWITCH: Key = Key {
    path: "keyboard.switch",
    kind: Kind::OneOf(&[
        "alt_shift",
        "ctrl_shift",
        "super_space",
        "caps_lock",
        "none",
    ]),
    fallback: Fallback::Text("alt_shift"),
    description: "The shortcut that switches between layouts.",
    earlier: &[],
};
pub static REPEAT_DELAY: Key = Key {
    path: "keyboard.repeat_delay",
    kind: Kind::Int {
        min: 100,
        max: 2000,
    },
    fallback: Fallback::Int(600),
    description: "Milliseconds a key is held before it repeats.",
    earlier: &[],
};
pub static REPEAT_RATE: Key = Key {
    path: "keyboard.repeat_rate",
    kind: Kind::Num {
        min: 1.0,
        max: 100.0,
    },
    fallback: Fallback::Num(25.0),
    description: "Repeats per second while a key is held.",
    earlier: &[],
};

pub static POINTER_SPEED: Key = Key {
    path: "pointer.speed",
    kind: Kind::Num {
        min: -1.0,
        max: 1.0,
    },
    fallback: Fallback::Num(0.0),
    description: "Pointer speed from -1 (slowest) to 1 (fastest).",
    earlier: &[],
};
pub static POINTER_ACCELERATION: Key = Key {
    path: "pointer.acceleration",
    kind: Kind::OneOf(&["adaptive", "flat"]),
    fallback: Fallback::Text("adaptive"),
    description: "\"adaptive\" speeds the pointer up with the hand; \"flat\" does not.",
    earlier: &[],
};
pub static LEFT_HANDED: Key = Key {
    path: "pointer.left_handed",
    kind: Kind::Bool,
    fallback: Fallback::Bool(false),
    description: "Swaps the primary and secondary buttons.",
    earlier: &[],
};

pub static TAP_TO_CLICK: Key = Key {
    path: "touchpad.tap_to_click",
    kind: THREE,
    fallback: Fallback::Text("default"),
    description: "Tapping the touchpad clicks.",
    earlier: &[],
};
pub static NATURAL_SCROLLING: Key = Key {
    path: "touchpad.natural_scrolling",
    kind: THREE,
    fallback: Fallback::Text("default"),
    description: "Content follows the fingers, as on a phone.",
    earlier: &[],
};
pub static TOUCHPAD_SPEED: Key = Key {
    path: "touchpad.speed",
    kind: Kind::Num {
        min: -1.0,
        max: 1.0,
    },
    fallback: Fallback::Num(0.0),
    description: "Touchpad speed from -1 (slowest) to 1 (fastest).",
    earlier: &[],
};
pub static DISABLE_WHILE_TYPING: Key = Key {
    path: "touchpad.disable_while_typing",
    kind: THREE,
    fallback: Fallback::Text("default"),
    description: "The touchpad ignores the palm while you type.",
    earlier: &[],
};

static KEYS: [Key; 11] = [
    LAYOUTS,
    SWITCH,
    REPEAT_DELAY,
    REPEAT_RATE,
    POINTER_SPEED,
    POINTER_ACCELERATION,
    LEFT_HANDED,
    TAP_TO_CLICK,
    NATURAL_SCROLLING,
    TOUCHPAD_SPEED,
    DISABLE_WHILE_TYPING,
];

pub static SCHEMA: Schema = Schema::new(AREA, &KEYS);
