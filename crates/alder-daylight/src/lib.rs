//! Which wallpaper mood an instant belongs to.
//!
//! The wallpaper changes with the sun: the day picture (Fen at dawn) from sunrise until an hour
//! before sunset, dusk from an hour before sunset to an hour after it, night until the next
//! sunrise. Sunrise and sunset are computed offline (NOAA's approximation, good to a couple of
//! minutes) for the coordinates of the system timezone ([`place_for_zone`], from the tzdata file
//! `zone1970.tab`). With no usable timezone the schedule falls back to fixed clock hours
//! ([`Schedule::Clock`]).
//!
//! Core tier: no clock, no files, no environment. The edge passes the instant, the UTC offset and
//! the contents of the tzdata table in. Every instant maps to exactly one [`Mood`]
//! ([`Schedule::mood_at`] is total), the day's boundaries are ordered by construction
//! ([`Bounds`]), and polar day and polar night are whole-day moods.
//!
//! Settings hook: [`Choice`] is what a later Settings page (#283, #148) stores: `Automatic`, or
//! one mood pinned. [`Choice::mood`] is the single place that decides between the two.

use std::fmt;

/// Seconds in a day.
const DAY: i64 = 86_400;
const HOUR: i64 = 3_600;

/// The wallpaper to show. `Dawn` is the daytime picture (Fen at dawn).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Mood {
    Dawn,
    Dusk,
    Night,
}

impl Mood {
    pub const ALL: [Mood; 3] = [Mood::Dawn, Mood::Dusk, Mood::Night];

    /// The name used in file names (`fen-<name>.svg`) and in `$ALDER_WALLPAPER_MOOD`.
    pub fn name(self) -> &'static str {
        match self {
            Mood::Dawn => "dawn",
            Mood::Dusk => "dusk",
            Mood::Night => "night",
        }
    }

    pub fn parse(s: &str) -> Option<Mood> {
        Mood::ALL.into_iter().find(|m| m.name() == s.trim())
    }
}

impl fmt::Display for Mood {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// What the user chose: follow the sun, or keep one picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Choice {
    #[default]
    Automatic,
    Fixed(Mood),
}

impl Choice {
    /// `auto`/`automatic`, or a mood name. Anything else is `None`.
    pub fn parse(s: &str) -> Option<Choice> {
        match s.trim() {
            "auto" | "automatic" => Some(Choice::Automatic),
            other => Mood::parse(other).map(Choice::Fixed),
        }
    }

    /// The mood to show, given what the schedule says for now.
    pub fn mood(self, scheduled: Mood) -> Mood {
        match self {
            Choice::Automatic => scheduled,
            Choice::Fixed(m) => m,
        }
    }
}

/// An instant: seconds since 1970-01-01T00:00:00Z.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct UnixSecs(pub i64);

/// Degrees north, within -90..=90.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Latitude(f64);

/// Degrees east, within -180..=180.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Longitude(f64);

impl Latitude {
    pub fn new(deg: f64) -> Option<Latitude> {
        (-90.0..=90.0).contains(&deg).then_some(Latitude(deg))
    }
    pub fn degrees(self) -> f64 {
        self.0
    }
}

impl Longitude {
    pub fn new(deg: f64) -> Option<Longitude> {
        (-180.0..=180.0).contains(&deg).then_some(Longitude(deg))
    }
    pub fn degrees(self) -> f64 {
        self.0
    }
}

/// Where the sun is computed for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub lat: Latitude,
    pub lon: Longitude,
}

/// Fixed hours used when no place is known: sunrise 06:30 and sunset 18:30, local clock.
pub const FALLBACK_RISE: i64 = 6 * HOUR + 1_800;
pub const FALLBACK_SET: i64 = 18 * HOUR + 1_800;

/// How the day is cut into moods.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Schedule {
    /// The sun at a place. The day is the local mean solar day.
    Solar(Place),
    /// Fixed hours on the wall clock, `utc_offset` seconds east of UTC.
    Clock { utc_offset: i32 },
}

/// One day's cut points, in seconds since the start of the day: `0 <= dawn_from <= dusk_from <=
/// night_from <= 86400`. Night is `[0, dawn_from)`, Dawn `[dawn_from, dusk_from)`, Dusk
/// `[dusk_from, night_from)` and Night again `[night_from, 86400)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    dawn_from: i64,
    dusk_from: i64,
    night_from: i64,
}

impl Bounds {
    /// Cut a day at sunrise and sunset (seconds into the day; any value is clamped into it).
    pub fn from_sun(rise: i64, set: i64) -> Bounds {
        let dawn_from = rise.clamp(0, DAY);
        let dusk_from = set.saturating_sub(HOUR).clamp(dawn_from, DAY);
        let night_from = set.saturating_add(HOUR).clamp(dusk_from, DAY);
        Bounds {
            dawn_from,
            dusk_from,
            night_from,
        }
    }

    /// The sun never sets: the day picture all day.
    pub const POLAR_DAY: Bounds = Bounds {
        dawn_from: 0,
        dusk_from: DAY,
        night_from: DAY,
    };

    /// The sun never rises: night all day.
    pub const POLAR_NIGHT: Bounds = Bounds {
        dawn_from: DAY,
        dusk_from: DAY,
        night_from: DAY,
    };

    pub fn cuts(self) -> [i64; 3] {
        [self.dawn_from, self.dusk_from, self.night_from]
    }

    /// The mood at `second` of the day (clamped into the day).
    pub fn mood(self, second: i64) -> Mood {
        let s = second.clamp(0, DAY - 1);
        if s < self.dawn_from || s >= self.night_from {
            Mood::Night
        } else if s < self.dusk_from {
            Mood::Dawn
        } else {
            Mood::Dusk
        }
    }
}

impl Schedule {
    /// Seconds to add to a UTC instant to get this schedule's day-clock.
    fn shift(self) -> i64 {
        match self {
            Schedule::Solar(p) => whole_secs(p.lon.degrees() * 240.0),
            Schedule::Clock { utc_offset } => i64::from(utc_offset),
        }
    }

    /// The cut points of day number `day` (days since 1970-01-01 on this schedule's clock).
    pub fn bounds(self, day: i64) -> Bounds {
        match self {
            Schedule::Clock { .. } => Bounds::from_sun(FALLBACK_RISE, FALLBACK_SET),
            Schedule::Solar(place) => match sun_events(place.lat, day) {
                Sun::Day(rise, set) => Bounds::from_sun(rise, set),
                Sun::PolarDay => Bounds::POLAR_DAY,
                Sun::PolarNight => Bounds::POLAR_NIGHT,
            },
        }
    }

    /// The mood at an instant. Total: every instant has exactly one.
    pub fn mood_at(self, now: UnixSecs) -> Mood {
        let local = now.0.saturating_add(self.shift());
        let day = local.div_euclid(DAY);
        self.bounds(day).mood(local.rem_euclid(DAY))
    }
}

enum Sun {
    /// Sunrise and sunset, seconds into the local mean solar day.
    Day(i64, i64),
    PolarDay,
    PolarNight,
}

/// Days since 1970-01-01 to (is the year a leap year, day of year starting at 1). Uses the
/// four-year cycle that starts in 1970 (leap year third), exact for 1901 to 2099 and off by at
/// most a day outside it, which moves sunrise by seconds.
fn leap_and_ordinal(days: i64) -> (bool, i64) {
    let cycle = days.rem_euclid(1_461);
    let (leap, start) = match cycle {
        0..=364 => (false, 0),
        365..=729 => (false, 365),
        730..=1_095 => (true, 730),
        _ => (false, 1_096),
    };
    (leap, cycle.saturating_sub(start).saturating_add(1))
}

/// Round to whole seconds, clamped to +-1e9 (the schedule clamps every value into the day
/// anyway); NaN is 0. Goes through text because a float-to-integer `as` cast is not allowed here
/// and the standard library has no checked conversion.
fn whole_secs(x: f64) -> i64 {
    format!("{:.0}", x.clamp(-1.0e9, 1.0e9))
        .parse::<i64>()
        .unwrap_or(0)
}

/// NOAA's solar position approximation: sunrise and sunset (centre of the sun at 90.833 degrees)
/// as local mean solar time.
fn sun_events(lat: Latitude, day: i64) -> Sun {
    let (leap, ordinal) = leap_and_ordinal(day);
    let len = if leap { 366.0 } else { 365.0 };
    let g = std::f64::consts::TAU / len * (f64::from(i32::try_from(ordinal).unwrap_or(1)) - 0.5);
    let eqtime = 229.18
        * (0.000075 + 0.001868 * g.cos()
            - 0.032077 * g.sin()
            - 0.014615 * (2.0 * g).cos()
            - 0.040849 * (2.0 * g).sin());
    let decl = 0.006918 - 0.399912 * g.cos() + 0.070257 * g.sin() - 0.006758 * (2.0 * g).cos()
        + 0.000907 * (2.0 * g).sin()
        - 0.002697 * (3.0 * g).cos()
        + 0.00148 * (3.0 * g).sin();
    let phi = lat.degrees().to_radians();
    let cos_ha = 90.833_f64.to_radians().cos() / (phi.cos() * decl.cos()) - phi.tan() * decl.tan();
    if cos_ha.is_nan() {
        // At a pole tan/cos degenerate; the sign of latitude times declination decides.
        return if lat.degrees() * decl > 0.0 {
            Sun::PolarDay
        } else {
            Sun::PolarNight
        };
    }
    if cos_ha > 1.0 {
        return Sun::PolarNight;
    }
    if cos_ha < -1.0 {
        return Sun::PolarDay;
    }
    let ha = cos_ha.acos().to_degrees();
    let rise = (720.0 - 4.0 * ha - eqtime) * 60.0;
    let set = (720.0 + 4.0 * ha - eqtime) * 60.0;
    Sun::Day(whole_secs(rise), whole_secs(set))
}

/// The place for a timezone name such as `Africa/Cairo`, from the text of tzdata's
/// `zone1970.tab` (or `zone.tab`, whose names cover more aliases): tab-separated country codes,
/// ISO 6709 coordinates, zone name, comments.
pub fn place_for_zone(zone: &str, table: &str) -> Option<Place> {
    table
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let mut f = l.split('\t');
            let (_countries, coords, name) = (f.next()?, f.next()?, f.next()?);
            (name == zone).then(|| parse_iso6709(coords))?
        })
        .next()
}

/// `+DDMM+DDDMM`, `+DDMMSS+DDDMMSS` (sign, degrees, minutes, optional seconds, twice).
pub fn parse_iso6709(s: &str) -> Option<Place> {
    let split = s
        .char_indices()
        .skip(1)
        .find(|(_, c)| *c == '+' || *c == '-')?
        .0;
    let (lat_s, lon_s) = s.split_at(split);
    let lat = dms(lat_s, 2)?;
    let lon = dms(lon_s, 3)?;
    Some(Place {
        lat: Latitude::new(lat)?,
        lon: Longitude::new(lon)?,
    })
}

fn dms(s: &str, deg_digits: usize) -> Option<f64> {
    let sign = match s.chars().next()? {
        '+' => 1.0,
        '-' => -1.0,
        _ => return None,
    };
    let digits = s.get(1..)?;
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n = digits.len();
    let min_end = deg_digits.checked_add(2)?;
    let sec_end = deg_digits.checked_add(4)?;
    if n != min_end && n != sec_end {
        return None;
    }
    let part = |a: usize, b: usize| digits.get(a..b)?.parse::<f64>().ok();
    let d = part(0, deg_digits)?;
    let m = part(deg_digits, min_end)?;
    let sec = if n > min_end {
        part(min_end, sec_end)?
    } else {
        0.0
    };
    Some(sign * (d + m / 60.0 + sec / 3600.0))
}

#[cfg(test)]
mod tests;
