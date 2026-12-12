use core::fmt;

use super::{Timestamp, UtcOffset};

const DAY_MS: i64 = 86_400_000;

/// A calendar month.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Month {
    /// The month, shown by its three-letter English name.
    Jan,
    /// The month, shown by its three-letter English name.
    Feb,
    /// The month, shown by its three-letter English name.
    Mar,
    /// The month, shown by its three-letter English name.
    Apr,
    /// The month, shown by its three-letter English name.
    May,
    /// The month, shown by its three-letter English name.
    Jun,
    /// The month, shown by its three-letter English name.
    Jul,
    /// The month, shown by its three-letter English name.
    Aug,
    /// The month, shown by its three-letter English name.
    Sep,
    /// The month, shown by its three-letter English name.
    Oct,
    /// The month, shown by its three-letter English name.
    Nov,
    /// The month, shown by its three-letter English name.
    Dec,
}

impl Month {
    /// Month 1 to 12; anything else is December (total, and not reachable from [`day_and_time`]).
    pub const fn from_number(n: u8) -> Self {
        match n {
            1 => Self::Jan,
            2 => Self::Feb,
            3 => Self::Mar,
            4 => Self::Apr,
            5 => Self::May,
            6 => Self::Jun,
            7 => Self::Jul,
            8 => Self::Aug,
            9 => Self::Sep,
            10 => Self::Oct,
            11 => Self::Nov,
            _ => Self::Dec,
        }
    }
}

/// Which day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DayKind {
    /// The same local day as now.
    Today,
    /// The local day before now.
    Yesterday,
    /// Any other day; the year is shown only when it is not the current one.
    Date {
        /// Day of the month, 1 to 31.
        day: u8,
        /// The month.
        month: Month,
        /// The year, when it is not the current one.
        year: Option<i64>,
    },
}

/// A day and time, as shown: "Today, 08:02", "3 Dec", "3 Dec 2025". A date has no time shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DayTimeText {
    /// Which day.
    pub kind: DayKind,
    /// Hour of the local day, 0 to 23.
    pub hour: u8,
    /// Minute, 0 to 59.
    pub minute: u8,
}

impl fmt::Display for DayTimeText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (h, m) = (self.hour, self.minute);
        match self.kind {
            DayKind::Today => write!(f, "Today, {h:02}:{m:02}"),
            DayKind::Yesterday => write!(f, "Yesterday, {h:02}:{m:02}"),
            DayKind::Date {
                day,
                month,
                year: None,
            } => write!(f, "{day} {month:?}"),
            DayKind::Date {
                day,
                month,
                year: Some(y),
            } => write!(f, "{day} {month:?} {y}"),
        }
    }
}

/// A local calendar day: its number since 1970-01-01, its date and the minute of that day.
struct Local {
    day: i64,
    year: i64,
    month: u8,
    date: u8,
    minute_of_day: i64,
}

fn local(t: Timestamp, offset: UtcOffset) -> Local {
    let ms = i64::try_from(t.millis())
        .unwrap_or(i64::MAX)
        .saturating_add(i64::from(offset.minutes()).saturating_mul(60_000));
    let day = ms.div_euclid(DAY_MS);
    let minute_of_day = ms.rem_euclid(DAY_MS).checked_div(60_000).unwrap_or(0);
    let (year, month, date) = civil(day);
    Local {
        day,
        year,
        month,
        date,
        minute_of_day,
    }
}

fn q(n: i64, d: i64) -> i64 {
    n.checked_div(d).unwrap_or(0)
}

/// The proleptic Gregorian date of a day number (days since 1970-01-01), after Howard Hinnant's
/// `civil_from_days`. Every intermediate is far inside `i64` for any `u64` millisecond count.
fn civil(days: i64) -> (i64, u8, u8) {
    let z = days.saturating_add(719_468);
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = q(
        doe.saturating_sub(q(doe, 1460))
            .saturating_add(q(doe, 36_524))
            .saturating_sub(q(doe, 146_096)),
        365,
    );
    let doy = doe.saturating_sub(
        yoe.saturating_mul(365)
            .saturating_add(q(yoe, 4))
            .saturating_sub(q(yoe, 100)),
    );
    let mp = q(doy.saturating_mul(5).saturating_add(2), 153);
    let date = doy
        .saturating_sub(q(mp.saturating_mul(153).saturating_add(2), 5))
        .saturating_add(1);
    let month = if mp < 10 {
        mp.saturating_add(3)
    } else {
        mp.saturating_sub(9)
    };
    let year = yoe
        .saturating_add(era.saturating_mul(400))
        .saturating_add(i64::from(month <= 2));
    (
        year,
        u8::try_from(month).unwrap_or(12),
        u8::try_from(date).unwrap_or(1),
    )
}

/// How `then` is shown to a viewer at `offset` when it is `now`: see the
/// [module documentation](super). Total over every instant and offset.
pub fn day_and_time(now: Timestamp, then: Timestamp, offset: UtcOffset) -> DayTimeText {
    let (n, t) = (local(now, offset), local(then, offset));
    let kind = match n.day.saturating_sub(t.day) {
        0 => DayKind::Today,
        1 => DayKind::Yesterday,
        _ => DayKind::Date {
            day: t.date,
            month: Month::from_number(t.month),
            year: (t.year != n.year).then_some(t.year),
        },
    };
    DayTimeText {
        kind,
        hour: u8::try_from(q(t.minute_of_day, 60)).unwrap_or(0),
        minute: u8::try_from(t.minute_of_day.rem_euclid(60)).unwrap_or(0),
    }
}
