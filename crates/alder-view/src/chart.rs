use crate::{Chip, Label, Permille, Series, Text, ViewError};

/// One line of a [`Chart`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// The data and its colour slot.
    pub series: Series,
    /// Drawn dashed and a little fainter (the network card's second series, the limit line).
    pub dashed: bool,
}

/// A line chart: one or more lines on the same axis, with optional horizontal guides.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chart {
    /// What the chart shows, for assistive technology ("Processor load, last 60 seconds"). Required.
    pub label: Label,
    /// The lines, the first being the main one (the one an area chart fills).
    pub lines: Vec<Line>,
    /// Horizontal guide lines, as fractions of the axis.
    pub guides: Vec<Permille>,
}

/// One band of a [`StackedChart`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layer {
    /// The data (this layer's own height, not the running total) and its colour slot.
    pub series: Series,
    /// How solid the band is.
    pub opacity: Permille,
}

/// Layers of one quantity, each drawn on top of the sum below it (memory by use).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StackedChart {
    /// What the chart shows. Required.
    pub label: Label,
    /// The layers, bottom first.
    pub layers: Vec<Layer>,
    /// Horizontal guide lines, as fractions of the axis.
    pub guides: Vec<Permille>,
}

impl StackedChart {
    /// Refuses layers of different lengths, and layers that add to more than the whole axis at
    /// any sample, with [`ViewError::OutOfRange`].
    pub fn new(label: Label, layers: Vec<Layer>, guides: Vec<Permille>) -> Result<Self, ViewError> {
        let len = layers.first().map_or(0, |l| l.series.points.len());
        if layers.iter().any(|l| l.series.points.len() != len) {
            return Err(ViewError::OutOfRange);
        }
        for at in 0..len {
            let total: u32 = layers
                .iter()
                .filter_map(|l| l.series.points.get(at))
                .map(|p| u32::from(p.get()))
                .sum();
            if total > 1000 {
                return Err(ViewError::OutOfRange);
            }
        }
        Ok(Self {
            label,
            layers,
            guides,
        })
    }
}

/// One core's card of a [`CoreGrid`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Core {
    /// The card's title ("Core 3").
    pub name: Text,
    /// The current load as the caller formats it ("42%").
    pub load: Text,
    /// The recent load, drawn along the card's foot.
    pub history: Series,
    /// A grove marked as running here.
    pub mark: Option<Chip>,
    /// The card's text alternative ("Core 3, 42 percent, running the rust grove"). Required.
    pub label: Label,
}

/// The processor's cores as a grid of small cards.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreGrid {
    /// The grid's name ("Cores"). Required.
    pub label: Label,
    /// The cores, in order.
    pub cores: Vec<Core>,
    /// How many cards across.
    pub columns: u8,
}
