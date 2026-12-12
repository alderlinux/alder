use crate::{Label, Permille, SeriesSlot, Text, Tint};

/// How far something has got.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgressState {
    /// Working, with no way to say how far.
    Indeterminate,
    /// Working, this far.
    Running(Permille),
    /// Stopped until the user decides something, this far (the ring's warning dot).
    Attention(Permille),
}

/// A progress ring or bar: one job's state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Progress {
    /// What is being done ("Copying 14 photos"). Required.
    pub label: Label,
    /// How far.
    pub state: ProgressState,
    /// A second line ("3 of 14 · 38 MB/s").
    pub detail: Option<Text>,
}

/// A horizontal meter: free space, a process's share.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Meter {
    /// How full.
    pub value: Permille,
    /// What colours it.
    pub tint: Tint,
    /// What it measures, with its value ("Memory, 52 percent"). Required.
    pub label: Label,
}

/// One line of a chart. Points run oldest to newest, each a fraction of the chart's axis;
/// the app scales its own units, so the kit knows no unit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Series {
    /// The colour slot.
    pub slot: SeriesSlot,
    /// The legend text.
    pub name: Text,
    /// The text alternative ("Processor, 12 percent now, peak 61"). Required.
    pub label: Label,
    /// The samples; empty while loading.
    pub points: Vec<Permille>,
}
