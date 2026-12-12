//! Honest stats: a number is shown only when it can be measured. All
//! integer arithmetic; a value that cannot be known is `None` and the card
//! shows a dash.

use crate::wire::ContainerStats;

/// CPU use between two samples, in tenths of a percent of the cores the
/// grove may use (`allowed_cores`: its limit, or all the host's).
///
/// `None` when the samples are not ordered, or no time passed, or no cores.
#[must_use]
pub fn cpu_tenths_percent(
    earlier: &ContainerStats,
    later: &ContainerStats,
    allowed_cores: u32,
) -> Option<u32> {
    let wall = later.system_nano.checked_sub(earlier.system_nano)?;
    let used = later.cpu_nano.checked_sub(earlier.cpu_nano)?;
    if wall == 0 || allowed_cores == 0 {
        return None;
    }
    let capacity = u128::from(wall).checked_mul(u128::from(allowed_cores))?;
    let tenths = u128::from(used).checked_mul(1000)?.checked_div(capacity)?;
    let capped = tenths.min(1000);
    u32::try_from(capped).ok()
}

/// What the card shows for memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Memory {
    /// Resident bytes.
    pub used: u64,
    /// The limit, or `None` when there is none (Podman reports the host's
    /// total memory as the limit then).
    pub limit: Option<u64>,
}

/// Interpret a sample. A limit at or above the host's memory is no limit.
#[must_use]
pub fn memory(sample: &ContainerStats, host_total: u64) -> Memory {
    let limit = if sample.mem_limit == 0 || sample.mem_limit >= host_total {
        None
    } else {
        Some(sample.mem_limit)
    };
    Memory {
        used: sample.mem_usage,
        limit,
    }
}

/// A series' samples scaled to `0.0..=1.0` against `ceiling` (or the series' own
/// maximum when that is larger), so a flat low line stays low.
#[must_use]
pub fn scaled(values: &[u64], ceiling: u64) -> Vec<f64> {
    let top = values.iter().copied().fold(ceiling, u64::max);
    if top == 0 {
        return values.iter().map(|_| 0.0).collect();
    }
    values
        .iter()
        .map(|v| {
            let millionths = u128::from(*v)
                .saturating_mul(1_000_000)
                .checked_div(u128::from(top))
                .unwrap_or(0);
            f64::from(u32::try_from(millionths.min(1_000_000)).unwrap_or(1_000_000)) / 1_000_000.0
        })
        .collect()
}
