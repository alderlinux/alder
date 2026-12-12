use core::fmt;

use super::{Form, Timestamp, div};

const MINUTE: u64 = 60_000;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;

/// How long ago, as shown. `Minutes(n)` is 1 to 59, `Hours(n)` 1 to 23, `Days(n)` 2 or more.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AgeKind {
    /// Under a minute.
    JustNow,
    /// 1 to 59 whole minutes.
    Minutes(u64),
    /// 1 to 23 whole hours.
    Hours(u64),
    /// 24 to under 48 hours.
    Yesterday,
    /// 2 or more whole days.
    Days(u64),
}

/// An age, as shown: "just now", "40 min ago", "3 days ago".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AgeText {
    /// Which bucket.
    pub kind: AgeKind,
    /// Spelled out or short.
    pub form: Form,
}

fn plural(n: u64) -> &'static str {
    if n == 1 { "" } else { "s" }
}

impl fmt::Display for AgeText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let compact = self.form == Form::Compact;
        match self.kind {
            AgeKind::JustNow => f.write_str("just now"),
            AgeKind::Yesterday => f.write_str("yesterday"),
            AgeKind::Minutes(n) if compact => write!(f, "{n} min ago"),
            AgeKind::Minutes(n) => write!(f, "{n} minute{} ago", plural(n)),
            AgeKind::Hours(n) if compact => write!(f, "{n} h ago"),
            AgeKind::Hours(n) => write!(f, "{n} hour{} ago", plural(n)),
            AgeKind::Days(n) => write!(f, "{n} day{} ago", plural(n)),
        }
    }
}

/// How long ago `then` was at `now`: see the [module documentation](super). Total, and a `then`
/// that is not before `now` is "just now", never a negative.
pub fn age(now: Timestamp, then: Timestamp, form: Form) -> AgeText {
    let ms = now.since(then).get();
    let kind = if ms < MINUTE {
        AgeKind::JustNow
    } else if ms < HOUR {
        AgeKind::Minutes(div(ms, MINUTE))
    } else if ms < DAY {
        AgeKind::Hours(div(ms, HOUR))
    } else if ms < 2 * DAY {
        AgeKind::Yesterday
    } else {
        AgeKind::Days(div(ms, DAY))
    };
    AgeText { kind, form }
}
