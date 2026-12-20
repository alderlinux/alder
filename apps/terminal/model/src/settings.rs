//! `~/.config/alder/apps/terminal.toml`: the area `apps/terminal` (Terminal RFC, "Configuration").
//! The keys are `16d`'s controls. The default grove is Groves' setting and shortcuts live in the
//! desk's key file, so neither is a key here. Reading, writing and following the file belong to
//! `alder-config`'s `ConfigStore`; this module is the schema and the typed view of one reading.
use alder_config::{Area, Config, Fallback, Key, Kind, Schema};

/// What a tab does when its grove is stopped.
pub static WHEN_STOPPED: Key = Key {
    path: "tabs.when-stopped",
    kind: Kind::OneOf(&["start", "ask"]),
    fallback: Fallback::Text("start"),
    description: "A tab in a stopped grove: \"start\" the grove, or \"ask\" first.",
    earlier: &[],
};
/// What a tab does when there is no grove.
pub static WITHOUT_GROVE: Key = Key {
    path: "tabs.without-grove",
    kind: Kind::OneOf(&["host", "groves"]),
    fallback: Fallback::Text("host"),
    description: "With no grove: \"host\" opens Alder (system) and offers to make a grove, \"groves\" opens Groves.",
    earlier: &[],
};
/// The colour line under the current tab.
pub static COLOUR_BY_GROVE: Key = Key {
    path: "tabs.colour-by-grove",
    kind: Kind::Bool,
    fallback: Fallback::Bool(true),
    description: "Colour the line under the current tab, and the split labels, by grove.",
    earlier: &[],
};
/// The text family.
pub static FONT: Key = Key {
    path: "text.font",
    kind: Kind::Text,
    fallback: Fallback::Text(""),
    description: "The text family; empty is Alder's mono family.",
    earlier: &[],
};
/// The text size.
pub static SIZE: Key = Key {
    path: "text.size",
    kind: Kind::Num {
        min: 6.0,
        max: 72.0,
    },
    fallback: Fallback::Num(13.5),
    description: "The text size in points. Ctrl+ and Ctrl- change one window and are not saved.",
    earlier: &[],
};
/// Ligatures.
pub static LIGATURES: Key = Key {
    path: "text.ligatures",
    kind: Kind::Bool,
    fallback: Fallback::Bool(true),
    description: "Draw ligatures where the font has them.",
    earlier: &[],
};
/// The colour theme.
pub static THEME: Key = Key {
    path: "colours.theme",
    kind: Kind::OneOf(&["desk", "light", "dark"]),
    fallback: Fallback::Text("desk"),
    description: "\"desk\" follows the desk; \"light\" is Alder Light; \"dark\" is Alder Dark.",
    earlier: &[],
};
/// The cursor's shape.
pub static CURSOR_SHAPE: Key = Key {
    path: "cursor.shape",
    kind: Kind::OneOf(&["block", "bar", "underline"]),
    fallback: Fallback::Text("block"),
    description: "The cursor: \"block\", \"bar\" or \"underline\".",
    earlier: &[],
};
/// Whether the cursor blinks.
pub static CURSOR_BLINK: Key = Key {
    path: "cursor.blink",
    kind: Kind::Bool,
    fallback: Fallback::Bool(false),
    description: "Blink the cursor; it stops after 10 seconds without typing.",
    earlier: &[],
};
/// The gutter.
pub static MARKS: Key = Key {
    path: "commands.marks",
    kind: Kind::Bool,
    fallback: Fallback::Bool(true),
    description: "The gutter: each command's status, and its time when over a second.",
    earlier: &[],
};
/// Finish notifications.
pub static NOTIFY: Key = Key {
    path: "commands.notify",
    kind: Kind::Bool,
    fallback: Fallback::Bool(true),
    description: "Notify when a command finishes in a hidden tab.",
    earlier: &[],
};
/// How long a command must have run to notify.
pub static NOTIFY_AFTER: Key = Key {
    path: "commands.notify-after",
    kind: Kind::Int {
        min: 0,
        max: 86_400,
    },
    fallback: Fallback::Int(10),
    description: "Seconds a command must have run before it notifies.",
    earlier: &[],
};
/// Scrollback.
pub static SCROLLBACK: Key = Key {
    path: "scrollback.lines",
    kind: Kind::Int {
        min: 0,
        max: 1_000_000,
    },
    fallback: Fallback::Int(10_000),
    description: "Lines kept above the screen.",
    earlier: &[],
};

static KEYS: [Key; 13] = [
    WHEN_STOPPED,
    WITHOUT_GROVE,
    COLOUR_BY_GROVE,
    FONT,
    SIZE,
    LIGATURES,
    THEME,
    CURSOR_SHAPE,
    CURSOR_BLINK,
    MARKS,
    NOTIFY,
    NOTIFY_AFTER,
    SCROLLBACK,
];
/// Terminal's configuration area.
pub static SCHEMA: Schema = Schema::new(Area::new("apps/terminal"), &KEYS);

/// What a tab does in a stopped grove.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhenStopped {
    /// Start the grove.
    Start,
    /// Ask first.
    Ask,
}

/// What a tab does with no grove.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WithoutGrove {
    /// Open Alder (system).
    Host,
    /// Open Groves.
    Groves,
}

/// Which colours the grid uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    /// As the desk is.
    Desk,
    /// Alder Light.
    Light,
    /// Alder Dark.
    Dark,
}

impl Theme {
    /// Whether the grid is dark, given whether the desk is.
    pub const fn dark(self, desk_dark: bool) -> bool {
        match self {
            Self::Desk => desk_dark,
            Self::Light => false,
            Self::Dark => true,
        }
    }
}

/// The cursor's shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorShape {
    /// A filled cell.
    Block,
    /// A vertical bar.
    Bar,
    /// A line under the cell.
    Underline,
}

/// One reading of the area, typed. Every field has a value: a file that is missing, partial or
/// wrong gives the defaults, or the last good values, in the store before it reaches here.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// A tab in a stopped grove.
    pub when_stopped: WhenStopped,
    /// A tab with no grove.
    pub without_grove: WithoutGrove,
    /// Colour the tab line and split labels by grove.
    pub colour_by_grove: bool,
    /// The family, or empty for Alder's mono family.
    pub font: String,
    /// Points.
    pub size: f64,
    /// Ligatures.
    pub ligatures: bool,
    /// The grid's colours.
    pub theme: Theme,
    /// The cursor's shape.
    pub cursor: CursorShape,
    /// Whether the cursor blinks.
    pub blink: bool,
    /// The gutter.
    pub marks: bool,
    /// Notify when a command ends in a hidden tab.
    pub notify: bool,
    /// Seconds a command must have run to notify.
    pub notify_after: u32,
    /// Lines of scrollback.
    pub scrollback: u32,
}

impl Settings {
    /// The typed values of a reading.
    pub fn from_config(config: &Config) -> Self {
        Self {
            when_stopped: match config.text(&WHEN_STOPPED).as_str() {
                "ask" => WhenStopped::Ask,
                _ => WhenStopped::Start,
            },
            without_grove: match config.text(&WITHOUT_GROVE).as_str() {
                "groves" => WithoutGrove::Groves,
                _ => WithoutGrove::Host,
            },
            colour_by_grove: config.bool(&COLOUR_BY_GROVE),
            font: config.text(&FONT).trim().to_owned(),
            size: config.num(&SIZE),
            ligatures: config.bool(&LIGATURES),
            theme: match config.text(&THEME).as_str() {
                "light" => Theme::Light,
                "dark" => Theme::Dark,
                _ => Theme::Desk,
            },
            cursor: match config.text(&CURSOR_SHAPE).as_str() {
                "bar" => CursorShape::Bar,
                "underline" => CursorShape::Underline,
                _ => CursorShape::Block,
            },
            blink: config.bool(&CURSOR_BLINK),
            marks: config.bool(&MARKS),
            notify: config.bool(&NOTIFY),
            notify_after: u32::try_from(config.int(&NOTIFY_AFTER)).unwrap_or(10),
            scrollback: u32::try_from(config.int(&SCROLLBACK)).unwrap_or(10_000),
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            when_stopped: WhenStopped::Start,
            without_grove: WithoutGrove::Host,
            colour_by_grove: true,
            font: String::new(),
            size: 13.5,
            ligatures: true,
            theme: Theme::Desk,
            cursor: CursorShape::Block,
            blink: false,
            marks: true,
            notify: true,
            notify_after: 10,
            scrollback: 10_000,
        }
    }
}

#[cfg(test)]
mod tests;
