//! Words and numbers for cards. The rule is `alder_domain::quantity` (one for every app); these
//! are the Groves-shaped entry points, one call each.

use alder_domain::quantity::{self, Form, Percent, Timestamp};
use alder_domain::Bytes;

/// Bytes as the mockups write them: `6.8 GB`, `212 MB`. See `alder_domain::quantity`.
#[must_use]
pub fn bytes(n: u64) -> String {
    quantity::size(Bytes(n)).to_string()
}

/// Tenths of a percent as `12%` or `4.5%`.
#[must_use]
pub fn percent(tenths: u32) -> String {
    Percent::from_tenths(tenths).to_string()
}

/// "2 days ago" from seconds.
#[must_use]
pub fn age(seconds: u64) -> String {
    let now = Timestamp(seconds.saturating_mul(1000));
    quantity::age(now, Timestamp(0), Form::Prose).to_string()
}
