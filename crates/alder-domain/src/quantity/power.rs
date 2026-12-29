use core::fmt;

use super::Amount;

/// A unit of electrical power. Decimal: each is 1000 of the one before.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PowerUnit {
    /// Milliwatts (`mW`).
    Milliwatt,
    /// Watts (`W`).
    Watt,
    /// Kilowatts (`kW`).
    Kilowatt,
}

impl PowerUnit {
    const ALL: [PowerUnit; 3] = [Self::Milliwatt, Self::Watt, Self::Kilowatt];

    const fn divisor(self) -> u128 {
        match self {
            Self::Milliwatt => 1,
            Self::Watt => 1_000,
            Self::Kilowatt => 1_000_000,
        }
    }

    const fn symbol(self) -> &'static str {
        match self {
            Self::Milliwatt => "mW",
            Self::Watt => "W",
            Self::Kilowatt => "kW",
        }
    }

    fn amount(self, mw: u64) -> Amount {
        if self == Self::Milliwatt {
            Amount::whole(mw)
        } else {
            Amount::of_ratio(mw, self.divisor())
        }
    }

    fn fitting(mw: u64) -> Self {
        for unit in Self::ALL {
            if unit == Self::Kilowatt || unit.amount(mw).whole < 1000 {
                return unit;
            }
        }
        Self::Kilowatt
    }
}

/// Measured electrical power in milliwatts, as UPower and hwmon adapters report
/// (`31_000` is 31 W).
///
/// An absent sensor stays `None` at the caller (`Option<Power>`): never
/// construct `Power::from_milliwatts(0)` to stand for an unmeasured draw.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Power(u64);

impl Power {
    /// From milliwatts (`31_000` is 31 W).
    pub const fn from_milliwatts(mw: u64) -> Self {
        Self(mw)
    }

    /// From whole watts, saturating.
    pub const fn from_watts(w: u64) -> Self {
        Self(w.saturating_mul(1_000))
    }

    /// The reading in milliwatts.
    pub const fn milliwatts(self) -> u64 {
        self.0
    }
}

/// Electrical power, as shown: "450 mW", "12.5 W", "31 W", "1.2 kW".
/// Compare by `(unit, amount)` to order readings as they appear.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PowerText {
    /// The number shown.
    pub amount: Amount,
    /// Its unit.
    pub unit: PowerUnit,
}

impl fmt::Display for PowerText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.amount, self.unit.symbol())
    }
}

/// How electrical power is shown. Pure and total over `u64`; monotonic.
///
/// Follows the same decimal digits rule as [`size`](super::size):
/// - Below 1000 mW: whole milliwatts ("0 mW", "450 mW", "999 mW").
/// - From 1000 mW up: smallest unit (`W`, `kW`) whose rounded value is below
///   1000; one decimal digit below 100 with trailing `.0` dropped ("1 W",
///   "12.5 W", "31 W", "99.9 W"), whole numbers from 100 up ("100 W", "999 W"),
///   rounding half up so `999_500 mW` advances to `"1 kW"`.
pub fn power(p: Power) -> PowerText {
    let mw = p.milliwatts();
    let unit = PowerUnit::fitting(mw);
    PowerText {
        amount: unit.amount(mw),
        unit,
    }
}
