use core::fmt;

use super::{Amount, div, rem};
use crate::units::Bytes;

/// A unit of size or rate. Decimal: each is 1000 of the one before.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SizeUnit {
    /// Bytes (or bits).
    Unit,
    /// Thousands.
    Kilo,
    /// Millions.
    Mega,
    /// Thousands of millions.
    Giga,
    /// Millions of millions.
    Tera,
}

impl SizeUnit {
    const ALL: [SizeUnit; 5] = [Self::Unit, Self::Kilo, Self::Mega, Self::Giga, Self::Tera];

    const fn exponent(self) -> u32 {
        match self {
            Self::Unit => 0,
            Self::Kilo => 1,
            Self::Mega => 2,
            Self::Giga => 3,
            Self::Tera => 4,
        }
    }

    fn divisor(self) -> u128 {
        1000u128.checked_pow(self.exponent()).unwrap_or(u128::MAX)
    }

    const fn prefix(self) -> &'static str {
        match self {
            Self::Unit => "",
            Self::Kilo => "K",
            Self::Mega => "M",
            Self::Giga => "G",
            Self::Tera => "T",
        }
    }

    /// The smallest unit in which `v` rounds to below 1000 (the largest unit if none does).
    fn fitting(v: u64) -> Self {
        for unit in Self::ALL {
            if unit == Self::Tera || unit.amount(v).whole < 1000 {
                return unit;
            }
        }
        Self::Tera
    }

    /// `v` in this unit under the digits rule. A byte count is whole.
    fn amount(self, v: u64) -> Amount {
        if self == Self::Unit {
            Amount::whole(v)
        } else {
            Amount::of_ratio(v, self.divisor())
        }
    }
}

/// A size, as shown: "214 KB". Compare by `(unit, amount)` to order sizes as they read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SizeText {
    /// The number shown.
    pub amount: Amount,
    /// Its unit.
    pub unit: SizeUnit,
}

impl fmt::Display for SizeText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}B", self.amount, self.unit.prefix())
    }
}

/// How a size is shown. Total; monotonic: a larger size never reads as a smaller one.
pub fn size(bytes: Bytes) -> SizeText {
    let unit = SizeUnit::fitting(bytes.get());
    SizeText {
        amount: unit.amount(bytes.get()),
        unit,
    }
}

/// "5.1 of 8 GB": a used amount of a total, both in the unit of the larger.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SizeOfText {
    /// The used amount, in `unit`.
    pub used: Amount,
    /// The total, in `unit`.
    pub total: Amount,
    /// The unit both are written in.
    pub unit: SizeUnit,
}

impl fmt::Display for SizeOfText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} of {} {}B", self.used, self.total, self.unit.prefix())
    }
}

/// How `used` of `total` is shown, in one unit. Total (a `used` above `total` still reads right).
pub fn size_of(used: Bytes, total: Bytes) -> SizeOfText {
    let unit = SizeUnit::fitting(used.get().max(total.get()));
    SizeOfText {
        used: unit.amount(used.get()),
        total: unit.amount(total.get()),
        unit,
    }
}

/// A speed: bytes or bits per second.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rate {
    per_second: u64,
    bits: bool,
}

impl Rate {
    /// So many bytes per second.
    pub const fn bytes_per_second(n: u64) -> Self {
        Self {
            per_second: n,
            bits: false,
        }
    }
    /// So many bits per second (network links).
    pub const fn bits_per_second(n: u64) -> Self {
        Self {
            per_second: n,
            bits: true,
        }
    }
    /// The count per second.
    pub const fn get(self) -> u64 {
        self.per_second
    }
    /// Whether the count is bits, not bytes.
    pub const fn is_bits(self) -> bool {
        self.bits
    }
}

/// A rate, as shown: "36 MB/s", "940 Mb/s".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RateText {
    /// The number shown.
    pub amount: Amount,
    /// Its unit.
    pub unit: SizeUnit,
    /// Bits per second, not bytes.
    pub bits: bool,
}

impl fmt::Display for RateText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let b = if self.bits { 'b' } else { 'B' };
        write!(f, "{} {}{b}/s", self.amount, self.unit.prefix())
    }
}

/// How a rate is shown. Total; monotonic within bytes and within bits.
pub fn rate(r: Rate) -> RateText {
    let unit = SizeUnit::fitting(r.get());
    RateText {
        amount: unit.amount(r.get()),
        unit,
        bits: r.is_bits(),
    }
}

/// A share in tenths of a percent, which may exceed 100 (a process using two cores is 200%).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Percent(u32);

impl Percent {
    /// A share given in tenths of a percent (425 is 42.5%).
    pub const fn from_tenths(tenths: u32) -> Self {
        Self(tenths)
    }
    /// The share in tenths of a percent.
    pub const fn tenths(self) -> u32 {
        self.0
    }
    /// `part` as a share of `whole`, rounded to a tenth; 0% of nothing; saturating.
    pub fn of(part: u64, whole: u64) -> Self {
        let t = super::div_round(u128::from(part).saturating_mul(1000), u128::from(whole));
        Self(u32::try_from(t).unwrap_or(u32::MAX))
    }
}

impl fmt::Display for Percent {
    /// "42%", or "42.5%" when there is a tenth.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let a = Amount {
            whole: div(u64::from(self.0), 10),
            tenth: u8::try_from(rem(u64::from(self.0), 10)).unwrap_or(0),
        };
        write!(f, "{a}%")
    }
}
