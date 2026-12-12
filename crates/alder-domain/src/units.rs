//! Quantities: lengths in logical and physical pixels, the scale between them, bytes and time.

use core::fmt;

/// A length (or point, or size) in logical pixels: what the design and the toolkit speak.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Logical<T>(pub T);

/// A length in physical pixels: what the display shows. Never added to a [`Logical`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Physical<T>(pub T);

/// A fractional output scale in 120ths, as `wp-fractional-scale-v1` reports it (so 1.25 is 150).
/// Never 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Scale(u32);

impl Scale {
    /// The protocol's denominator.
    pub const DENOMINATOR: u32 = 120;
    /// One physical pixel per logical pixel.
    pub const ONE: Scale = Scale(Self::DENOMINATOR);

    /// A scale from the protocol's numerator. `None` for 0.
    pub const fn from_120ths(n: u32) -> Option<Self> {
        if n == 0 { None } else { Some(Self(n)) }
    }
    pub const fn as_120ths(self) -> u32 {
        self.0
    }
    /// A whole-number scale (an integer `wl_output.scale`). `None` for 0 or one too large to
    /// express.
    pub fn from_integer(n: u32) -> Option<Self> {
        n.checked_mul(Self::DENOMINATOR).and_then(Self::from_120ths)
    }
}

impl Default for Scale {
    fn default() -> Self {
        Self::ONE
    }
}

impl fmt::Display for Scale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Three decimals are exact for the denominators 120 reaches in practice (1.25, 1.5, 1.75).
        let whole = self.0.checked_div(Self::DENOMINATOR).unwrap_or(0);
        let frac = self.0.checked_rem(Self::DENOMINATOR).unwrap_or(0);
        let thousandths = u64::from(frac)
            .saturating_mul(1000)
            .checked_div(120)
            .unwrap_or(0);
        write!(f, "{whole}.{thousandths:03}")
    }
}

impl Logical<i32> {
    /// The physical length for this logical one at `scale`, rounded to the nearest pixel (halves
    /// away from zero). `None` if it does not fit. Monotone in the length (claim G1).
    pub fn to_physical(self, scale: Scale) -> Option<Physical<i32>> {
        let num = i64::from(self.0).checked_mul(i64::from(scale.0))?;
        let den = i64::from(Scale::DENOMINATOR);
        let half = den.checked_div(2)?;
        let biased = if num >= 0 {
            num.checked_add(half)?
        } else {
            num.checked_sub(half)?
        };
        i32::try_from(biased.checked_div(den)?).ok().map(Physical)
    }
}

impl Physical<i32> {
    /// The logical length for this physical one at `scale`, rounded to the nearest unit (halves
    /// away from zero). `None` if it does not fit.
    pub fn to_logical(self, scale: Scale) -> Option<Logical<i32>> {
        let num = i64::from(self.0).checked_mul(i64::from(Scale::DENOMINATOR))?;
        let den = i64::from(scale.0);
        let half = den.checked_div(2)?;
        let biased = if num >= 0 {
            num.checked_add(half)?
        } else {
            num.checked_sub(half)?
        };
        i32::try_from(biased.checked_div(den)?).ok().map(Logical)
    }
}

/// A size in bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Bytes(pub u64);

impl Bytes {
    pub const fn get(self) -> u64 {
        self.0
    }
    #[must_use]
    pub const fn saturating_add(self, other: Bytes) -> Bytes {
        Bytes(self.0.saturating_add(other.0))
    }
}

/// A time in milliseconds. Used as a point on a logical clock the caller reads from a monotonic
/// source, and as a duration; the model never reads a clock itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Millis(pub u64);

impl Millis {
    pub const fn new(ms: u64) -> Self {
        Self(ms)
    }
    pub const fn get(self) -> u64 {
        self.0
    }
    /// This instant plus a duration, saturating.
    #[must_use]
    pub const fn after(self, d: Millis) -> Millis {
        Millis(self.0.saturating_add(d.0))
    }
    /// This instant plus `ms` milliseconds, saturating.
    #[must_use]
    pub const fn plus(self, ms: u64) -> Millis {
        Millis(self.0.saturating_add(ms))
    }
}
