//! `~/.config/alder/apps/terminal.toml`: the area `apps/terminal` (Terminal RFC, "Configuration").
//! The keys are `16d`'s controls. The default grove is Groves' setting and shortcuts live in the
//! desk's key file, so neither is a key here. Reading, writing and following the file belong to
//! `alder-config`'s `ConfigStore`; this module re-exports the schema and builds the typed view of
//! one reading.
use alder_config::Config;
pub use alder_config::areas::apps::terminal::{
    COLOUR_BY_GROVE, CURSOR_BLINK, CURSOR_SHAPE, FONT, LIGATURES, MARKS, NOTIFY, NOTIFY_AFTER,
    SCHEMA, SCROLLBACK, SIZE, THEME, WHEN_STOPPED, WITHOUT_GROVE,
};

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
