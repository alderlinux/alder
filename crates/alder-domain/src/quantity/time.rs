use crate::units::Millis;

/// An instant: milliseconds since 1970-01-01T00:00:00Z. Always a parameter; nothing here reads a
/// clock. (`Millis` is a point on a logical, monotonic clock; this one is the wall clock's.)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Timestamp(pub u64);

impl Timestamp {
    /// An instant from milliseconds since the epoch.
    pub const fn from_millis(ms: u64) -> Self {
        Self(ms)
    }
    /// Milliseconds since the epoch.
    pub const fn millis(self) -> u64 {
        self.0
    }
    /// How long after `earlier` this is, zero if it is not after it.
    pub const fn since(self, earlier: Timestamp) -> Millis {
        Millis(self.0.saturating_sub(earlier.0))
    }
}

/// The viewer's offset from UTC, in minutes east, less than a day either way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct UtcOffset(i16);

impl UtcOffset {
    /// No offset.
    pub const UTC: Self = Self(0);

    /// `None` outside minus 23:59 to plus 23:59.
    pub fn from_minutes(minutes: i32) -> Option<Self> {
        let m = i16::try_from(minutes).ok()?;
        (m.unsigned_abs() < 24 * 60).then_some(Self(m))
    }
    /// Minutes east of UTC.
    pub const fn minutes(self) -> i16 {
        self.0
    }
}
