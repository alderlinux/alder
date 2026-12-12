//! A short history of one number, for the sparklines in the detail view.

use std::collections::VecDeque;

/// The last `cap` samples, oldest first.
#[derive(Clone, Debug, PartialEq)]
pub struct Series {
    cap: usize,
    values: VecDeque<f64>,
}

impl Series {
    /// Empty, keeping at most `cap` samples (at least one).
    #[must_use]
    pub fn new(cap: usize) -> Self {
        Self {
            cap: cap.max(1),
            values: VecDeque::new(),
        }
    }

    /// Add a sample, dropping the oldest when full. Non-finite values are ignored.
    pub fn push(&mut self, v: f64) {
        if !v.is_finite() {
            return;
        }
        if self.values.len() == self.cap {
            self.values.pop_front();
        }
        self.values.push_back(v);
    }

    /// Forget everything (the grove stopped).
    pub fn clear(&mut self) {
        self.values.clear();
    }

    /// The samples, oldest first.
    #[must_use]
    pub fn values(&self) -> Vec<f64> {
        self.values.iter().copied().collect()
    }

    /// Samples scaled to `0.0..=1.0` against `ceiling` (or the series' own
    /// maximum when that is larger), so a flat low line stays low.
    #[must_use]
    pub fn scaled(&self, ceiling: f64) -> Vec<f64> {
        let top = self.values.iter().copied().fold(ceiling, f64::max);
        if top <= 0.0 {
            return self.values.iter().map(|_| 0.0).collect();
        }
        self.values
            .iter()
            .map(|v| (v / top).clamp(0.0, 1.0))
            .collect()
    }
}
