//! Sizes, rates, durations, ages and days: the one rule for how Alder prints a quantity.
//!
//! **This module's documentation is the one place the rule is written.** Every app, the shell and
//! Groves print through it, so "2.1 MB" and "4 min 12 s" read the same everywhere.
//!
//! # Shape
//!
//! Each function is pure and total over its whole input (all of `u64`; none panics, none reads a
//! clock, the filesystem or the environment). It does not return a `String`: it returns plain data
//! that says what is shown (a [`SizeText`], an [`AgeText`], ...), whose [`Display`](core::fmt::Display)
//! is the one English string. A caller that wants to test or restyle a choice reads the fields; a
//! widget calls `to_string()`. "Now" is always a parameter ([`Timestamp`]); ring 4 reads the clock.
//!
//! # Forms
//!
//! [`Form::Prose`] is for sentences and tooltips, spelled out ("40 minutes ago", "4 minutes
//! 12 seconds"). [`Form::Compact`] is for meters, columns and badges ("40 min ago", "4 min 12 s").
//! Sizes, rates, percentages and dates read the same in both forms and take no `Form`.
//!
//! # One English rendering now
//!
//! The strings are English and final until gettext (#211): the catalogue then replaces the strings,
//! not this rule (which unit, which digits, which bucket).
//!
//! # Sizes and rates
//!
//! Decimal units, `B`, `KB`, `MB`, `GB`, `TB` (powers of 1000; never GiB). Below 1000 the value is
//! whole bytes ("640 B"). Above, the smallest unit whose rounded value is below 1000 is used. The
//! digits rule: a value below 100 in its unit shows one decimal, a value of 100 or more shows none
//! ("2.1 MB", "18.2 GB", "214 KB"); a decimal of zero is dropped ("8 GB", never "8.0 GB"). Rounding
//! is half up, and a value that rounds up to 1000 moves to the next unit ("999.5 KB" is "1 MB").
//! Terabytes have no larger unit, so they may have more than three digits.
//! [`size_of`] ("5.1 of 8 GB") writes both numbers in the unit of the larger. A [`Rate`] uses the
//! same rule and adds "/s" ("36 MB/s"); in bits the units are `b`, `Kb`, `Mb`, `Gb`, `Tb`
//! ("940 Mb/s"). [`Percent`] is tenths of a percent: "42%", "42.5%".
//!
//! # Durations
//!
//! At most two adjacent units, the larger first, truncating (never rounding up) and leaving out a
//! zero second unit:
//!
//! | Length | Compact | Prose |
//! |---|---|---|
//! | under 1 s | `850 ms` | `850 milliseconds` |
//! | 1 s to under 10 s | `1.2 s` | `1.2 seconds` |
//! | 10 s to under 1 min | `42 s` | `42 seconds` |
//! | 1 min to under 1 h | `4 min 12 s` | `4 minutes 12 seconds` |
//! | 1 h to under 1 day | `1 h 50 min` | `1 hour 50 minutes` |
//! | 1 day and more | `2 days 4 h` | `2 days 4 hours` |
//!
//! A value of exactly one is singular in prose ("1 minute"), and "day" is spelled out in both
//! forms. [`remaining`] rounds the time up to a whole second first (it must not promise less than
//! is left) and, from an hour on, says "about" ("about 5 h 20 min left"), since such an estimate is
//! not exact.
//!
//! # Ages
//!
//! [`age`] counts whole elapsed units and truncates: under a minute, and any `then` that is not
//! before `now`, is "just now"; then minutes ("5 min ago" or "5 minutes ago"), hours up to 24,
//! "yesterday" from 24 to under 48 hours, then days ("3 days ago", in both forms). It does not know
//! about calendars; a caller that wants "Today, 08:02" uses [`day_and_time`].
//!
//! # Days and times
//!
//! [`day_and_time`] takes the viewer's [`UtcOffset`]. The same local day as `now` is "Today, 08:02"
//! (a comma, 24-hour clock); the day before is "Yesterday, 18:40"; any other day in the year of
//! `now` is "3 Dec", and one in another year "3 Dec 2025". A day after today is a date too: the
//! words are for today and yesterday only.

//! # Temperature and power
//!
//! [`temperature`] converts millidegrees Celsius into whole degrees in the caller's chosen
//! [`TemperatureUnit`] (`"71 °C"`, `"160 °F"`), rounding half away from zero so `-499 m°C` reads
//! `"0 °C"` and `-500 m°C` reads `"-1 °C"`. [`power`] formats milliwatts with the same decimal
//! digits rule as sizes (`"450 mW"`, `"12.5 W"`, `"31 W"`, `"1.2 kW"`). Absent sensors stay
//! `None` at the caller and are never fabricated as zero.

mod age;
mod amount;
mod daytime;
mod duration;
mod power;
mod size;
mod temperature;
mod time;

pub use age::{AgeKind, AgeText, age};
pub use amount::Amount;
pub use daytime::{DayKind, DayTimeText, Month, day_and_time};
pub use duration::{DurationText, Part, RemainingText, TimeUnit, duration, remaining};
pub use power::{Power, PowerText, PowerUnit, power};
pub use size::{Percent, Rate, RateText, SizeOfText, SizeText, SizeUnit, rate, size, size_of};
pub use temperature::{Temperature, TemperatureText, TemperatureUnit, temperature};
pub use time::{Timestamp, UtcOffset};

/// How much to spell out: see the [module documentation](self).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Form {
    /// Words, for sentences and tooltips: "40 minutes ago".
    #[default]
    Prose,
    /// Short, for meters and columns: "40 min ago".
    Compact,
}

/// Rounded `n / d` (half up); 0 when `d` is 0. Never panics.
pub(crate) fn div_round(n: u128, d: u128) -> u128 {
    let doubled = n.saturating_mul(2).saturating_add(d);
    d.checked_mul(2)
        .and_then(|dd| doubled.checked_div(dd))
        .unwrap_or(0)
}

/// `n / d`, 0 when `d` is 0.
pub(crate) fn div(n: u64, d: u64) -> u64 {
    n.checked_div(d).unwrap_or(0)
}

/// `n % d`, 0 when `d` is 0.
pub(crate) fn rem(n: u64, d: u64) -> u64 {
    n.checked_rem(d).unwrap_or(0)
}

#[cfg(test)]
mod tests;
