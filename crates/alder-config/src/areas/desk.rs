//! `desk.toml`: the taskbar, the launcher, the quick settings and how windows behave.
//!
//! Every default is what a fresh desk does today: the taskbar pins are Files, Terminal, Editor and Settings
//! (the order of the launcher's pinned grid in `design/v3.md`; one that is not installed is skipped),
//! and the window behaviour is KWin's own (#120 lists what Alder changes; until
//! it does, these are KWin's).

use crate::schema::{Area, Fallback, Key, Schema};
use crate::value::Kind;

pub const AREA: Area = Area::new("desk");

const BUTTONS: Kind = Kind::OneOf(&[
    "menu",
    "on_all_desktops",
    "keep_above",
    "keep_below",
    "shade",
    "help",
    "minimize",
    "maximize",
    "close",
]);

pub static PINS: Key = Key {
    path: "taskbar.pins",
    kind: Kind::List(&Kind::App),
    fallback: Fallback::Texts(&[
        "dev.alderlinux.Files",
        "dev.alderlinux.Terminal",
        "dev.alderlinux.Editor",
        "dev.alderlinux.Settings",
    ]),
    description: "The apps pinned to the taskbar, in order, by application id.",
    earlier: &[],
};

pub static GRID_BUTTON: Key = Key {
    path: "taskbar.grid_button",
    kind: Kind::Bool,
    fallback: Fallback::Bool(true),
    description: "Whether the taskbar has the grid button that opens the full-screen grid of every app.",
    earlier: &[],
};
pub static PAGER_NAMES: Key = Key {
    path: "taskbar.pager_names",
    kind: Kind::Bool,
    fallback: Fallback::Bool(false),
    description: "Whether the taskbar's pager names every workspace instead of showing the others as dots.",
    earlier: &[],
};

pub static BATTERY_PERCENT: Key = Key {
    path: "taskbar.battery_percent",
    kind: Kind::Bool,
    fallback: Fallback::Bool(false),
    description: "Whether the taskbar shows the battery's percentage beside its glyph.",
    earlier: &[],
};

pub static LAUNCHER_FILES: Key = Key {
    path: "launcher.files",
    kind: Kind::Bool,
    fallback: Fallback::Bool(true),
    description: "Whether the launcher searches your files.",
    earlier: &[],
};
pub static LAUNCHER_RECENTS: Key = Key {
    path: "launcher.recents",
    kind: Kind::Bool,
    fallback: Fallback::Bool(true),
    description: "Whether the launcher's start page shows the files you opened recently, from the desktop's recent-files list. Off, the start page shows only open windows.",
    earlier: &[],
};
pub static LAUNCHER_WINDOWS: Key = Key {
    path: "launcher.windows",
    kind: Kind::Bool,
    fallback: Fallback::Bool(true),
    description: "Whether the launcher lists open windows.",
    earlier: &[],
};
pub static LAUNCHER_GROVES: Key = Key {
    path: "launcher.groves",
    kind: Kind::Bool,
    fallback: Fallback::Bool(true),
    description: "Whether the launcher lists your groves and what each can open.",
    earlier: &[],
};

pub static QUICK_TILES: Key = Key {
    path: "quick_settings.tiles",
    kind: Kind::List(&Kind::OneOf(&[
        "wifi",
        "bluetooth",
        "do_not_disturb",
        "night_light",
        "dark_style",
        "power_profile",
    ])),
    fallback: Fallback::Texts(&[
        "wifi",
        "bluetooth",
        "do_not_disturb",
        "night_light",
        "dark_style",
        "power_profile",
    ]),
    description: "The tiles of the quick settings panel, in order.",
    earlier: &[],
};

pub static BUTTONS_LEFT: Key = Key {
    path: "windows.buttons_left",
    kind: Kind::List(&BUTTONS),
    fallback: Fallback::Texts(&["menu", "on_all_desktops"]),
    description: "The title-bar buttons on the left, in order.",
    earlier: &[],
};
pub static BUTTONS_RIGHT: Key = Key {
    path: "windows.buttons_right",
    kind: Kind::List(&BUTTONS),
    fallback: Fallback::Texts(&["minimize", "maximize", "close"]),
    description: "The title-bar buttons on the right, in order.",
    earlier: &[],
};
pub static DOUBLE_CLICK: Key = Key {
    path: "windows.double_click",
    kind: Kind::OneOf(&["maximize", "minimize", "shade", "lower", "none"]),
    fallback: Fallback::Text("maximize"),
    description: "What double-clicking a title bar does.",
    earlier: &[],
};
pub static MIDDLE_CLICK: Key = Key {
    path: "windows.middle_click",
    kind: Kind::OneOf(&["none", "lower", "shade", "close"]),
    fallback: Fallback::Text("none"),
    description: "What middle-clicking a title bar does.",
    earlier: &[],
};
pub static FOCUS: Key = Key {
    path: "windows.focus",
    kind: Kind::OneOf(&[
        "click",
        "follows_mouse",
        "under_mouse",
        "strictly_under_mouse",
    ]),
    fallback: Fallback::Text("click"),
    description: "How a window gets focus: by a click, or by the pointer.",
    earlier: &[],
};
pub static SNAPPING: Key = Key {
    path: "windows.snapping",
    kind: Kind::Bool,
    fallback: Fallback::Bool(true),
    description: "Whether dragging a window to a screen edge tiles it.",
    earlier: &[],
};

static KEYS: [Key; 15] = [
    PINS,
    GRID_BUTTON,
    PAGER_NAMES,
    BATTERY_PERCENT,
    LAUNCHER_FILES,
    LAUNCHER_RECENTS,
    LAUNCHER_WINDOWS,
    LAUNCHER_GROVES,
    QUICK_TILES,
    BUTTONS_LEFT,
    BUTTONS_RIGHT,
    DOUBLE_CLICK,
    MIDDLE_CLICK,
    FOCUS,
    SNAPPING,
];

pub static SCHEMA: Schema = Schema::new(AREA, &KEYS);
