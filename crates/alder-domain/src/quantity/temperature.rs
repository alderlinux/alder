use core::fmt;

/// Which temperature scale to display. Passed in from the desk's region setting;
/// this module never reads the environment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TemperatureUnit {
    /// Degrees Celsius: "71 °C".
    #[default]
    Celsius,
    /// Degrees Fahrenheit: "160 °F".
    Fahrenheit,
}

impl TemperatureUnit {
    const fn symbol(self) -> &'static str {
        match self {
            Self::Celsius => "°C",
            Self::Fahrenheit => "°F",
        }
    }
}

/// A measured temperature in millidegrees Celsius, as Linux hwmon and thermal
/// zone interfaces report (`71_000` is 71 °C).
///
/// An absent sensor stays `None` at the caller (`Option<Temperature>`): never
/// construct `Temperature::from_millidegrees_celsius(0)` to stand for missing
/// data.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Temperature(i32);

impl Temperature {
    /// From millidegrees Celsius (`-40_000` is -40 °C, `71_000` is 71 °C).
    pub const fn from_millidegrees_celsius(millidegrees: i32) -> Self {
        Self(millidegrees)
    }

    /// The reading in millidegrees Celsius.
    pub const fn millidegrees_celsius(self) -> i32 {
        self.0
    }
}

/// A formatted whole-degree temperature: "71 °C", "-40 °F", "0 °C".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TemperatureText {
    /// Rounded whole degrees in `unit`. Never produces `-0`.
    pub degrees: i64,
    /// The scale shown.
    pub unit: TemperatureUnit,
}

impl fmt::Display for TemperatureText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.degrees, self.unit.symbol())
    }
}

/// Signed integer division rounded half away from zero.
///
/// `den` must be positive. Never overflows for any `num` derived from `i32`
/// millidegrees.
const fn div_round_half_away(num: i64, den: i64) -> i64 {
    let half = den / 2;
    let biased = if num >= 0 {
        num.saturating_add(half)
    } else {
        num.saturating_sub(half)
    };
    match biased.checked_div(den) {
        Some(q) => q,
        None => 0,
    }
}

/// How a temperature is shown in the caller's chosen unit.
///
/// Pure and total over all `i32` millidegrees Celsius:
/// - **Celsius:** rounds `millidegrees / 1000` to the nearest whole degree,
///   halves away from zero (`499 m°C` -> `0 °C`, `500 m°C` -> `1 °C`,
///   `-499 m°C` -> `0 °C`, `-500 m°C` -> `-1 °C`).
/// - **Fahrenheit:** exact rational conversion `(millidegrees * 9 + 160_000) / 5_000`,
///   rounded half away from zero (`0 °C` -> `32 °F`, `-40 °C` -> `-40 °F`,
///   `100 °C` -> `212 °F`, `150 °C` -> `302 °F`).
///
/// Monotonic in `temp` for both units.
pub const fn temperature(temp: Temperature, unit: TemperatureUnit) -> TemperatureText {
    let milli = temp.millidegrees_celsius() as i64;
    let degrees = match unit {
        TemperatureUnit::Celsius => div_round_half_away(milli, 1_000),
        TemperatureUnit::Fahrenheit => {
            // F = C * 9 / 5 + 32 = (milli * 9 + 32 * 5_000) / 5_000.
            let num = milli.saturating_mul(9).saturating_add(160_000);
            div_round_half_away(num, 5_000)
        }
    };
    TemperatureText { degrees, unit }
}
