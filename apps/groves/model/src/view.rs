//! The card as a view model. A GTK component maps this to widgets and
//! decides nothing: what is shown, in which words, and which actions are
//! offered are all fixed here.

use crate::format;
use crate::stats::{Memory, MemoryLimit};
use groves_core::curated::{Tile, identify};
use groves_core::definition::Definition;
use groves_kernel::{Actions, Operation, State, offered};
use std::num::NonZeroU32;

/// Colour meaning of a pill or a value. Colour is never the only cue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// Grey.
    Neutral,
    /// Green.
    Ok,
    /// Accent.
    Accent,
    /// Ochre.
    Warn,
    /// Red.
    Danger,
}

/// A state pill: a word and a dot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pill {
    /// The word.
    pub word: &'static str,
    /// Its tone.
    pub tone: Tone,
}

/// One of the four stat cells.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stat {
    /// `DISK`, `CPU`, `MEMORY`, `UPDATES`.
    pub label: &'static str,
    /// The value, or `—`.
    pub value: String,
    /// The line below.
    pub sub: String,
    /// Tone of the value.
    pub tone: Tone,
}

/// What replaces the stats strip when something is happening or wrong, in a
/// block of the same height.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    /// First line, e.g. `Downloading fedora-toolbox:45`.
    pub title: String,
    /// Second line.
    pub detail: String,
    /// Tone.
    pub tone: Tone,
    /// Whether a progress bar is shown.
    pub busy: bool,
}

/// What fills the middle row of a card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Middle {
    /// The four stats.
    Stats(Box<[Stat; 4]>),
    /// A block.
    Block(Block),
}

/// Disk figures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Disk {
    /// The container's writable layer, measured separately from its image.
    pub grove: Option<u64>,
    /// The base image's size when its ID matched the snapshot.
    pub image: Option<u64>,
}

impl Disk {
    fn sub(self) -> String {
        match (self.grove, self.image) {
            (_, Some(image)) => format!("{} image", format::bytes(image)),
            (Some(_), None) => String::new(),
            (None, None) => "not measured".to_owned(),
        }
    }

    /// Fraction for the detail bar, at the same precision as the sparklines.
    /// No split is defined when either part is unknown or both are zero.
    #[must_use]
    pub fn share(self) -> Option<f64> {
        let rw = u128::from(self.grove?);
        let total = rw.checked_add(u128::from(self.image?))?;
        let millionths = rw.checked_mul(1_000_000)?.checked_div(total)?;
        Some(f64::from(u32::try_from(millionths).ok()?) / 1_000_000.0)
    }

    /// Detail can break down the total only when both parts are known.
    #[must_use]
    pub fn detail(self) -> String {
        match (self.grove, self.image) {
            (Some(rw), Some(_)) => format!("{} · {} writable", self.sub(), format::bytes(rw)),
            (None, None) => "not measured yet".to_owned(),
            _ => self.sub(),
        }
    }
}

fn core_count(n: u32) -> String {
    if n == 1 {
        "1 core".to_owned()
    } else {
        format!("{n} cores")
    }
}

/// Configured CPU limit on the detail page. Zero is not a host capacity.
#[must_use]
pub fn cpu_limit(limit: Option<u32>, host: Option<u32>) -> String {
    match (limit, host.and_then(NonZeroU32::new)) {
        (None, _) => "No limit".to_owned(),
        (Some(0), _) => "Limit: —".to_owned(),
        (Some(n), Some(total)) => format!("Limit: {n} of {}", core_count(total.get())),
        (Some(n), None) => format!("Limit: {}", core_count(n)),
    }
}

/// Configured memory limit on the detail page, with host memory if known.
#[must_use]
pub fn memory_limit(limit: Option<u64>, host: Option<u64>) -> String {
    match (limit, host.filter(|n| *n > 0)) {
        (None, _) => "No limit".to_owned(),
        (Some(n), Some(total)) => {
            format!("Limit: {} of {}", format::bytes(n), format::bytes(total))
        }
        (Some(n), None) => format!("Limit: {}", format::bytes(n)),
    }
}

/// What is known about updates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Updates {
    /// How many packages can be updated.
    pub available: u32,
    /// Seconds since the check.
    pub checked_ago: u64,
}

/// Everything a card needs from outside.
#[derive(Clone, Debug)]
pub struct CardInput<'a> {
    /// Definition.
    pub def: &'a Definition,
    /// Lifecycle state.
    pub state: &'a State,
    /// Independent disk readings.
    pub disk: Disk,
    /// CPU in tenths of a percent, when measured.
    pub cpu_tenths: Option<u32>,
    /// Cores the percentage is of.
    pub cores: Option<NonZeroU32>,
    /// Memory, when measured.
    pub memory: Option<Memory>,
    /// Updates, when checked.
    pub updates: Option<Updates>,
    /// Progress text for Creating, Updating, Deleting.
    pub progress: Option<(String, String)>,
    /// New tabs open here.
    pub is_default: bool,
}

/// The card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardView {
    /// Name.
    pub name: String,
    /// One letter.
    pub monogram: char,
    /// Tile colour.
    pub tile: Tile,
    /// Release in words.
    pub title: String,
    /// Short image name, in the monospace face.
    pub image_short: String,
    /// State pill.
    pub pill: Pill,
    /// The Default chip.
    pub is_default: bool,
    /// Stats or block.
    pub middle: Middle,
    /// Offered actions.
    pub actions: Actions,
    /// Packages that can be updated, for the Update button's count.
    pub update_count: Option<u32>,
}

fn pill(state: &State) -> Pill {
    let (word, tone) = match state {
        State::Creating => ("Creating", Tone::Accent),
        State::Stopped => ("Stopped", Tone::Neutral),
        State::Running => ("Running", Tone::Ok),
        State::Updating(_) => ("Updating", Tone::Accent),
        State::Error(..) => ("Needs attention", Tone::Danger),
        State::ImageMissing => ("Image missing", Tone::Warn),
        State::Deleting => ("Deleting", Tone::Neutral),
    };
    Pill { word, tone }
}

const DASH: &str = "—";

fn middle(i: &CardInput<'_>) -> Middle {
    let progress = |fallback: &str| {
        let (a, b) = i
            .progress
            .clone()
            .unwrap_or_else(|| (fallback.to_owned(), String::new()));
        (a, b)
    };
    match i.state {
        State::Creating => {
            let (title, detail) = progress("Creating");
            Middle::Block(Block {
                title,
                detail,
                tone: Tone::Accent,
                busy: true,
            })
        }
        State::Updating(_) => {
            let (title, detail) = progress("Updating packages");
            Middle::Block(Block {
                title,
                detail,
                tone: Tone::Accent,
                busy: true,
            })
        }
        State::Deleting => {
            let (title, detail) = progress("Deleting");
            Middle::Block(Block {
                title,
                detail,
                tone: Tone::Neutral,
                busy: true,
            })
        }
        State::Error(op, cause) => {
            let what = match op {
                Operation::Creating => "Creating failed",
                Operation::Starting => "Starting failed",
                Operation::Updating(_) => "Updating failed",
                Operation::Deleting => "Deleting failed",
            };
            let left = match op {
                Operation::Creating => "Nothing was left half-made.",
                Operation::Starting => "The grove is as it was.",
                Operation::Updating(_) => "Packages are as they were.",
                Operation::Deleting => "Your home and Projects are untouched.",
            };
            Middle::Block(Block {
                title: what.to_owned(),
                detail: format!("{} {left}", cause.0),
                tone: Tone::Danger,
                busy: false,
            })
        }
        State::ImageMissing => Middle::Block(Block {
            title: "The container is not on this computer".to_owned(),
            detail: format!(
                "Home and Projects are intact. Recreate downloads {}.",
                i.def.image.short()
            ),
            tone: Tone::Warn,
            busy: false,
        }),
        State::Stopped | State::Running => Middle::Stats(Box::new(stats(i))),
    }
}

fn stats(i: &CardInput<'_>) -> [Stat; 4] {
    let running = matches!(i.state, State::Running);
    let disk = Stat {
        label: "DISK",
        value: i.disk.grove.map_or_else(|| DASH.to_owned(), format::bytes),
        sub: i.disk.sub(),
        tone: Tone::Neutral,
    };
    let cpu = match (running, i.cpu_tenths) {
        (true, Some(t)) => Stat {
            label: "CPU",
            value: format::percent(t),
            sub: i
                .cores
                .map_or_else(String::new, |n| format!("of {}", core_count(n.get()))),
            tone: Tone::Neutral,
        },
        (true, None) => Stat {
            label: "CPU",
            value: DASH.to_owned(),
            sub: "measuring".to_owned(),
            tone: Tone::Neutral,
        },
        (false, _) => Stat {
            label: "CPU",
            value: DASH.to_owned(),
            sub: "stopped".to_owned(),
            tone: Tone::Neutral,
        },
    };
    let mem = match (running, i.memory) {
        (true, Some(m)) => Stat {
            label: "MEMORY",
            value: format::bytes(m.used),
            sub: match m.limit {
                MemoryLimit::Unknown => String::new(),
                MemoryLimit::Unlimited => "no limit".to_owned(),
                MemoryLimit::Bytes(n) => format!("of {}", format::bytes(n)),
            },
            tone: Tone::Neutral,
        },
        _ => Stat {
            label: "MEMORY",
            value: DASH.to_owned(),
            sub: String::new(),
            tone: Tone::Neutral,
        },
    };
    let updates = match i.updates {
        None => Stat {
            label: "UPDATES",
            value: "Not checked".to_owned(),
            sub: if running {
                "checking soon".to_owned()
            } else {
                "start to check".to_owned()
            },
            tone: Tone::Neutral,
        },
        Some(u) => {
            let when = if running {
                format!("checked {}", format::age(u.checked_ago))
            } else {
                format!("as of {}", format::age(u.checked_ago))
            };
            if u.available == 0 {
                Stat {
                    label: "UPDATES",
                    value: "Up to date".to_owned(),
                    sub: when,
                    tone: Tone::Neutral,
                }
            } else {
                Stat {
                    label: "UPDATES",
                    value: format!("{} available", u.available),
                    sub: when,
                    tone: Tone::Warn,
                }
            }
        }
    };
    [disk, cpu, mem, updates]
}

/// Build the card.
#[must_use]
pub fn card(i: &CardInput<'_>) -> CardView {
    let id = identify(&i.def.image, &i.def.name);
    let update_count = i
        .updates
        .map(|u| u.available)
        .filter(|n| *n > 0 && matches!(i.state, State::Running));
    let mut actions = offered(i.state);
    if i.def.adopted {
        // An adopted box is never changed (P8): no rebuild from its image.
        actions.reset = false;
    }
    CardView {
        name: i.def.name.to_string(),
        monogram: i.def.name.monogram(),
        tile: id.tile,
        title: id.title,
        image_short: i.def.image.short().to_owned(),
        pill: pill(i.state),
        is_default: i.is_default,
        middle: middle(i),
        actions,
        update_count,
    }
}
