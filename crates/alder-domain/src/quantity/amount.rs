use core::fmt;

/// A non-negative number with at most one decimal digit: "18.2", "214", "8".
///
/// A decimal of zero is not shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Amount {
    /// The part before the point.
    pub whole: u64,
    /// The decimal digit, 0 to 9.
    pub tenth: u8,
}

impl Amount {
    /// A whole number.
    pub const fn whole(whole: u64) -> Self {
        Self { whole, tenth: 0 }
    }

    /// A number given in tenths (so 21 is "2.1").
    pub fn from_tenths(tenths: u64) -> Self {
        Self {
            whole: super::div(tenths, 10),
            tenth: u8::try_from(super::rem(tenths, 10)).unwrap_or(0),
        }
    }

    /// Exactly one, which prose gives a singular noun.
    pub const fn is_one(self) -> bool {
        self.whole == 1 && self.tenth == 0
    }

    /// `v / unit` under the digits rule: one decimal below 100, none from 100 up.
    pub(crate) fn of_ratio(v: u64, unit: u128) -> Self {
        let tenths = super::div_round(u128::from(v).saturating_mul(10), unit);
        if tenths < 1000 {
            Self::from_tenths(u64::try_from(tenths).unwrap_or(u64::MAX))
        } else {
            let whole = super::div_round(u128::from(v), unit);
            Self::whole(u64::try_from(whole).unwrap_or(u64::MAX))
        }
    }
}

impl fmt::Display for Amount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.tenth == 0 {
            write!(f, "{}", self.whole)
        } else {
            write!(f, "{}.{}", self.whole, self.tenth)
        }
    }
}
