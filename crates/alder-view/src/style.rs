/// A colour role. `alder-ui` maps each to tokens (`--ok`, `--warn`, `--danger`, `--info`,
/// `--accent`, the neutral ink); a view never carries a colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// No emphasis.
    Neutral,
    /// Fine, done, running.
    Ok,
    /// Needs attention soon.
    Warn,
    /// Failed, or destroys something.
    Danger,
    /// Information.
    Info,
    /// The accent: here, selected, the primary action. Never a grove's dye.
    Accent,
}

/// A grove's colour: the six of `color.grove` in `design/tokens.json`, never copper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dye {
    /// `color.grove.ochre`.
    Ochre,
    /// `color.grove.fen`.
    Fen,
    /// `color.grove.slate`.
    Slate,
    /// `color.grove.clay`.
    Clay,
    /// `color.grove.moss`.
    Moss,
    /// `color.grove.heather`.
    Heather,
}

impl Dye {
    /// Every dye, in the order of the tokens.
    pub const ALL: [Self; 6] = [
        Self::Ochre,
        Self::Fen,
        Self::Slate,
        Self::Clay,
        Self::Moss,
        Self::Heather,
    ];

    /// The key under `color.grove` in `design/tokens.json`.
    pub const fn token(self) -> &'static str {
        match self {
            Self::Ochre => "ochre",
            Self::Fen => "fen",
            Self::Slate => "slate",
            Self::Clay => "clay",
            Self::Moss => "moss",
            Self::Heather => "heather",
        }
    }
}

/// A chart series slot: the same colour for the same thing in every app
/// (`color.chart.order` in `design/tokens.json`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeriesSlot {
    /// `chart.processor`.
    Processor,
    /// `chart.memory`.
    Memory,
    /// `chart.graphics`.
    Graphics,
    /// `chart.network`.
    Network,
    /// `chart.storage`.
    Storage,
}

impl SeriesSlot {
    /// Every slot, in the order the tokens assign them.
    pub const ALL: [Self; 5] = [
        Self::Processor,
        Self::Memory,
        Self::Graphics,
        Self::Network,
        Self::Storage,
    ];

    /// The key under `color.chart.light` and `color.chart.dark`.
    pub const fn token(self) -> &'static str {
        match self {
            Self::Processor => "processor",
            Self::Memory => "memory",
            Self::Graphics => "graphics",
            Self::Network => "network",
            Self::Storage => "storage",
        }
    }
}

/// What a meter or a bar is coloured by: a role, a grove's dye, or a series slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tint {
    /// A colour role.
    Tone(Tone),
    /// A grove's dye.
    Dye(Dye),
    /// A chart series slot.
    Series(SeriesSlot),
}
