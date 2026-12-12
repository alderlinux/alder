//! The bounded series behind every chart.
//!
//! A [`Series`] is a fixed-capacity ring of samples for one [`Range`]; a [`StackedSeries`] keeps
//! one aligned ring per group, so Monitor can stack apps and groves in one chart.
//! [`StackedSeries::to_view`] produces the kit's [`alder_view::Series`] values.

use std::collections::{BTreeMap, VecDeque};

use alder_view::{Label, Permille, SeriesSlot, Text, ViewError};

use crate::{GroupKey, Millis};

/// How much history a chart shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Range {
    /// One minute, one sample a second.
    Minute,
}

impl Range {
    /// How many samples the range holds.
    pub const fn capacity(self) -> usize {
        match self {
            Range::Minute => 60,
        }
    }

    /// The time between samples.
    pub const fn step(self) -> Millis {
        match self {
            Range::Minute => Millis::new(1_000),
        }
    }
}

/// A fixed-capacity ring of samples, oldest first. A push to a full ring drops the oldest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Series {
    range: Range,
    samples: VecDeque<u64>,
}

impl Series {
    pub fn new(range: Range) -> Self {
        Self {
            range,
            samples: VecDeque::with_capacity(range.capacity()),
        }
    }

    pub fn range(&self) -> Range {
        self.range
    }

    pub fn push(&mut self, sample: u64) {
        if self.samples.len() >= self.range.capacity() {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }

    pub fn len(&self) -> usize {
        self.samples.len()
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    /// The samples, oldest first.
    pub fn values(&self) -> Vec<u64> {
        self.samples.iter().copied().collect()
    }

    pub fn peak(&self) -> Option<u64> {
        self.samples.iter().copied().max()
    }

    pub fn latest(&self) -> Option<u64> {
        self.samples.back().copied()
    }
}

/// What the top of a chart's axis is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// A fixed top (100 % of the cores, the machine's memory).
    Fixed(u64),
    /// The largest stacked total in the window, at least 1.
    Fit,
}

/// How a group appears in the chart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Legend {
    pub slot: SeriesSlot,
    pub name: Text,
    pub label: Label,
}

/// One aligned [`Series`] per group. Every tick pushes one sample to every group, 0 for a group
/// absent from the tick, so the rings always have the same length and a group that appears late
/// is back-filled with zeros.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StackedSeries {
    range: Range,
    ticks: usize,
    groups: BTreeMap<GroupKey, Series>,
}

impl StackedSeries {
    pub fn new(range: Range) -> Self {
        Self {
            range,
            ticks: 0,
            groups: BTreeMap::new(),
        }
    }

    /// Records one tick: `(group, value)` pairs. A group listed twice is summed (saturating).
    /// A group that was seen before and is absent now gets 0.
    pub fn tick(&mut self, values: &[(GroupKey, u64)]) {
        let mut now: BTreeMap<&GroupKey, u64> = BTreeMap::new();
        for (key, value) in values {
            let slot = now.entry(key).or_insert(0);
            *slot = slot.saturating_add(*value);
        }
        for key in now.keys() {
            if !self.groups.contains_key(*key) {
                let mut series = Series::new(self.range);
                for _ in 0..self.ticks.min(self.range.capacity()) {
                    series.push(0);
                }
                self.groups.insert((*key).clone(), series);
            }
        }
        for (key, series) in &mut self.groups {
            series.push(now.get(key).copied().unwrap_or(0));
        }
        self.ticks = self.ticks.saturating_add(1).min(self.range.capacity());
    }

    /// How many samples each group holds.
    pub fn len(&self) -> usize {
        self.ticks
    }

    pub fn is_empty(&self) -> bool {
        self.ticks == 0
    }

    pub fn get(&self, key: &GroupKey) -> Option<&Series> {
        self.groups.get(key)
    }

    /// Each group's own samples, in group order.
    pub fn groups(&self) -> impl Iterator<Item = (&GroupKey, &Series)> {
        self.groups.iter()
    }

    /// The cumulative values: the first group's own, then the first two groups' sum, and so on,
    /// in group order. The last one is the total at each tick. Saturating.
    pub fn stacked(&self) -> Vec<(GroupKey, Vec<u64>)> {
        let mut running = vec![0u64; self.ticks];
        let mut out = Vec::new();
        for (key, series) in &self.groups {
            for (sum, value) in running.iter_mut().zip(series.values()) {
                *sum = sum.saturating_add(value);
            }
            out.push((key.clone(), running.clone()));
        }
        out
    }

    /// The kit's series, one per group in group order, each point the cumulative value as a
    /// fraction of the axis (values above it clamp to full). A group `legend` returns `None` for
    /// is left out of the drawing but still counts in the stack.
    pub fn to_view(
        &self,
        axis: Axis,
        legend: impl Fn(&GroupKey) -> Option<Legend>,
    ) -> Result<Vec<alder_view::Series>, ViewError> {
        let stacked = self.stacked();
        let top = match axis {
            Axis::Fixed(n) => n.max(1),
            Axis::Fit => stacked
                .last()
                .and_then(|(_, v)| v.iter().copied().max())
                .unwrap_or(1)
                .max(1),
        };
        let mut out = Vec::new();
        for (key, cumulative) in stacked {
            let Some(l) = legend(&key) else { continue };
            out.push(alder_view::Series {
                slot: l.slot,
                name: l.name,
                label: l.label,
                points: cumulative
                    .iter()
                    .map(|v| Permille::of(*v, top).unwrap_or(Permille::ZERO))
                    .collect(),
            });
        }
        Ok(out)
    }
}
