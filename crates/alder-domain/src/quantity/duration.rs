use core::fmt;

use super::{Amount, Form, div, rem};
use crate::units::Millis;

const SECOND: u64 = 1000;
const MINUTE: u64 = 60 * SECOND;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;

/// A unit of time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TimeUnit {
    /// Under a second.
    Millisecond,
    /// Seconds.
    Second,
    /// Minutes.
    Minute,
    /// Hours.
    Hour,
    /// Days.
    Day,
}

impl TimeUnit {
    const fn compact(self) -> &'static str {
        match self {
            Self::Millisecond => "ms",
            Self::Second => "s",
            Self::Minute => "min",
            Self::Hour => "h",
            Self::Day => "day",
        }
    }
    const fn prose(self) -> &'static str {
        match self {
            Self::Millisecond => "millisecond",
            Self::Second => "second",
            Self::Minute => "minute",
            Self::Hour => "hour",
            Self::Day => "day",
        }
    }
}

/// One counted unit: "12 s", "1.2 seconds".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Part {
    /// How many.
    pub amount: Amount,
    /// Of what.
    pub unit: TimeUnit,
}

impl Part {
    const fn whole(n: u64, unit: TimeUnit) -> Self {
        Self {
            amount: Amount::whole(n),
            unit,
        }
    }

    fn write(self, f: &mut fmt::Formatter<'_>, form: Form) -> fmt::Result {
        // "day" is spelled out in both forms; plural unless exactly one.
        let short = form == Form::Compact && self.unit != TimeUnit::Day;
        if short {
            write!(f, "{} {}", self.amount, self.unit.compact())
        } else {
            let s = if self.amount.is_one() { "" } else { "s" };
            write!(f, "{} {}{s}", self.amount, self.unit.prose())
        }
    }
}

/// A length of time, as shown: a larger part and, if not zero, the next smaller one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DurationText {
    /// The larger unit.
    pub major: Part,
    /// The next smaller unit, when not zero.
    pub minor: Option<Part>,
    /// Spelled out or short.
    pub form: Form,
}

impl fmt::Display for DurationText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.major.write(f, self.form)?;
        if let Some(minor) = self.minor {
            f.write_str(" ")?;
            minor.write(f, self.form)?;
        }
        Ok(())
    }
}

/// How a length of time is shown: see the table in the [module documentation](super). Total.
pub fn duration(d: Millis, form: Form) -> DurationText {
    let ms = d.get();
    let (major, minor) = if ms < SECOND {
        (Part::whole(ms, TimeUnit::Millisecond), None)
    } else if ms < 10 * SECOND {
        let part = Part {
            amount: Amount::from_tenths(div(ms, 100)),
            unit: TimeUnit::Second,
        };
        (part, None)
    } else if ms < MINUTE {
        (Part::whole(div(ms, SECOND), TimeUnit::Second), None)
    } else if ms < HOUR {
        two(ms, (MINUTE, TimeUnit::Minute), (SECOND, TimeUnit::Second))
    } else if ms < DAY {
        two(ms, (HOUR, TimeUnit::Hour), (MINUTE, TimeUnit::Minute))
    } else {
        two(ms, (DAY, TimeUnit::Day), (HOUR, TimeUnit::Hour))
    };
    DurationText { major, minor, form }
}

fn two(ms: u64, big: (u64, TimeUnit), small: (u64, TimeUnit)) -> (Part, Option<Part>) {
    let minor = div(rem(ms, big.0), small.0);
    (
        Part::whole(div(ms, big.0), big.1),
        (minor > 0).then(|| Part::whole(minor, small.1)),
    )
}

/// Time left, as shown: "50 s left", "about 5 h 20 min left".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RemainingText {
    /// An estimate of an hour or more says "about".
    pub about: bool,
    /// The time left, in the form asked for.
    pub span: DurationText,
}

impl fmt::Display for RemainingText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.about {
            f.write_str("about ")?;
        }
        write!(f, "{} left", self.span)
    }
}

/// How the time left is shown: rounded up to a whole second (never less than is left), "about"
/// from an hour. Total.
pub fn remaining(left: Millis, form: Form) -> RemainingText {
    let secs = div(left.get(), SECOND).saturating_add(u64::from(rem(left.get(), SECOND) > 0));
    let rounded = Millis(secs.saturating_mul(SECOND));
    let mut span = duration(rounded, form);
    if secs == 0 {
        // "0 s left", not "0 ms left": the estimate is in whole seconds.
        span.major = Part::whole(0, TimeUnit::Second);
    }
    RemainingText {
        about: rounded.get() >= HOUR,
        span,
    }
}
