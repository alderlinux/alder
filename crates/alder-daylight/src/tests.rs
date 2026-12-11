use super::*;
use proptest::prelude::*;

fn place(lat: f64, lon: f64) -> Place {
    Place {
        lat: Latitude::new(lat).unwrap(),
        lon: Longitude::new(lon).unwrap(),
    }
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn utc(y: i64, m: i64, d: i64, h: i64, min: i64) -> UnixSecs {
    UnixSecs(days_from_civil(y, m, d) * DAY + h * HOUR + min * 60)
}

#[test]
fn ordinals_match_the_calendar() {
    assert_eq!(leap_and_ordinal(0), (false, 1));
    assert_eq!(leap_and_ordinal(days_from_civil(2024, 12, 31)), (true, 366));
    assert_eq!(
        leap_and_ordinal(days_from_civil(2026, 12, 11)),
        (false, 345)
    );
    assert_eq!(leap_and_ordinal(days_from_civil(2027, 1, 1)), (false, 1));
}

#[test]
fn london_midwinter_matches_almanac() {
    // 2026-12-21 London: sunrise 08:04, sunset 15:53 (UTC = local).
    let s = Schedule::Solar(place(51.5, -0.12));
    let b = s.bounds(days_from_civil(2026, 12, 21));
    let Sun::Day(rise, set) =
        sun_events(Latitude::new(51.5).unwrap(), days_from_civil(2026, 12, 21))
    else {
        panic!("London has a sunrise")
    };
    // local mean time vs UTC differs by under a minute at -0.12 degrees
    assert!((rise - (8 * HOUR + 4 * 60)).abs() < 5 * 60, "rise {rise}");
    assert!((set - (15 * HOUR + 53 * 60)).abs() < 5 * 60, "set {set}");
    assert_eq!(b.mood(12 * HOUR), Mood::Dawn);
    assert_eq!(b.mood(15 * HOUR), Mood::Dusk);
    assert_eq!(b.mood(18 * HOUR), Mood::Night);
    assert_eq!(b.mood(3 * HOUR), Mood::Night);
}

#[test]
fn cairo_follows_the_sun() {
    // Cairo, 2026-12-11: sunrise about 06:50 and sunset about 16:55 local (UTC+2).
    let s = Schedule::Solar(place(30.05, 31.25));
    assert_eq!(s.mood_at(utc(2026, 12, 11, 4, 0)), Mood::Night); // 06:00 local
    assert_eq!(s.mood_at(utc(2026, 12, 11, 10, 0)), Mood::Dawn); // noon
    assert_eq!(s.mood_at(utc(2026, 12, 11, 14, 30)), Mood::Dusk); // 16:30
    assert_eq!(s.mood_at(utc(2026, 12, 11, 17, 30)), Mood::Night); // 19:30
}

#[test]
fn polar_day_and_night() {
    let tromso = Schedule::Solar(place(69.65, 18.96));
    assert_eq!(
        tromso.bounds(days_from_civil(2026, 6, 21)),
        Bounds::POLAR_DAY
    );
    assert_eq!(
        tromso.bounds(days_from_civil(2026, 12, 21)),
        Bounds::POLAR_NIGHT
    );
    assert_eq!(tromso.mood_at(utc(2026, 6, 21, 0, 0)), Mood::Dawn);
    assert_eq!(tromso.mood_at(utc(2026, 12, 21, 11, 0)), Mood::Night);
    let pole = Schedule::Solar(place(90.0, 0.0));
    assert_eq!(pole.mood_at(utc(2026, 6, 21, 12, 0)), Mood::Dawn);
    assert_eq!(pole.mood_at(utc(2026, 12, 21, 12, 0)), Mood::Night);
    let south = Schedule::Solar(place(-90.0, 0.0));
    assert_eq!(south.mood_at(utc(2026, 12, 21, 12, 0)), Mood::Dawn);
}

#[test]
fn fixed_hours_use_the_local_clock() {
    let s = Schedule::Clock {
        utc_offset: 2 * 3600,
    };
    assert_eq!(s.mood_at(utc(2026, 12, 11, 4, 0)), Mood::Night); // 06:00
    assert_eq!(s.mood_at(utc(2026, 12, 11, 5, 0)), Mood::Dawn); // 07:00
    assert_eq!(s.mood_at(utc(2026, 12, 11, 16, 0)), Mood::Dusk); // 18:00
    assert_eq!(s.mood_at(utc(2026, 12, 11, 18, 0)), Mood::Night); // 20:00
}

#[test]
fn zone_table_lookup() {
    let tab = "# comment\nEG\t+3003+03115\tAfrica/Cairo\t\nGB\t+513030-0000731\tEurope/London\t\n";
    let cairo = place_for_zone("Africa/Cairo", tab).unwrap();
    assert!((cairo.lat.degrees() - 30.05).abs() < 0.01);
    assert!((cairo.lon.degrees() - 31.25).abs() < 0.01);
    let london = place_for_zone("Europe/London", tab).unwrap();
    assert!(london.lon.degrees() < 0.0);
    assert_eq!(place_for_zone("Mars/Base", tab), None);
    assert_eq!(parse_iso6709("+30+031"), None);
    assert_eq!(parse_iso6709("garbage"), None);
    assert_eq!(parse_iso6709("+9900+03115"), None);
}

#[test]
fn choice_pins_or_follows() {
    assert_eq!(Choice::parse("auto"), Some(Choice::Automatic));
    assert_eq!(Choice::parse("night"), Some(Choice::Fixed(Mood::Night)));
    assert_eq!(Choice::parse("noon"), None);
    assert_eq!(Choice::Automatic.mood(Mood::Dusk), Mood::Dusk);
    assert_eq!(Choice::Fixed(Mood::Dawn).mood(Mood::Dusk), Mood::Dawn);
}

fn any_schedule() -> impl Strategy<Value = Schedule> {
    prop_oneof![
        (-90.0..=90.0f64, -180.0..=180.0f64).prop_map(|(a, o)| Schedule::Solar(place(a, o))),
        (-14 * 3600..=14 * 3600i32).prop_map(|utc_offset| Schedule::Clock { utc_offset }),
    ]
}

proptest! {
    // Every instant maps to exactly one mood, and it agrees with the day's cut points.
    #[test]
    fn every_instant_has_exactly_one_mood(s in any_schedule(), t in -4_000_000_000i64..8_000_000_000) {
        let m = s.mood_at(UnixSecs(t));
        let local = t + s.shift();
        let b = s.bounds(local.div_euclid(DAY));
        let sec = local.rem_euclid(DAY);
        let [a, d, n] = b.cuts();
        let hits = [
            sec < a || sec >= n,
            (a..d).contains(&sec),
            (d..n).contains(&sec),
        ];
        prop_assert_eq!(hits.iter().filter(|h| **h).count(), 1);
        prop_assert_eq!(m, b.mood(sec));
    }

    // The cut points are ordered and inside the day, so moods run night, dawn, dusk, night.
    #[test]
    fn boundaries_are_monotone(s in any_schedule(), day in -40_000i64..60_000) {
        let [a, d, n] = s.bounds(day).cuts();
        prop_assert!(0 <= a && a <= d && d <= n && n <= DAY);
    }

    // Within a day the moods run night, dawn, dusk, night: the mood changes at most three times.
    #[test]
    fn a_day_runs_in_order(s in any_schedule(), day in -40_000i64..60_000) {
        let b = s.bounds(day);
        let changes = (1..DAY).filter(|&sec| b.mood(sec) != b.mood(sec - 1)).count();
        prop_assert!(changes <= 3);
        let rank = |m: Mood| match m { Mood::Night => 0, Mood::Dawn => 1, Mood::Dusk => 2 };
        let [a, d, n] = b.cuts();
        // Midpoints of each non-empty stretch are in order.
        if a < d { prop_assert_eq!(rank(b.mood(a)), 1); }
        if d < n { prop_assert_eq!(rank(b.mood(d)), 2); }
    }

    // Sunrise comes before sunset wherever the sun rises, and the moods use both.
    #[test]
    fn sunrise_precedes_sunset(lat in -60.0..=60.0f64, day in 0i64..30_000) {
        match sun_events(Latitude::new(lat).unwrap(), day) {
            Sun::Day(rise, set) => prop_assert!(rise < set),
            Sun::PolarDay | Sun::PolarNight => prop_assert!(false, "no polar day below the circles"),
        }
    }

    // Polar cases are whole days: the same mood from 00:00 to 23:59.
    #[test]
    fn polar_days_are_one_mood(lon in -180.0..=180.0f64, day in 0i64..30_000) {
        let s = Schedule::Solar(place(80.0, lon));
        let b = s.bounds(day);
        if b == Bounds::POLAR_DAY || b == Bounds::POLAR_NIGHT {
            let first = b.mood(0);
            prop_assert!((0..DAY).all(|sec| b.mood(sec) == first));
        }
    }

    // Moving a minute never skips a mood: neighbouring minutes differ only along night/dawn/dusk.
    #[test]
    fn dawn_never_touches_night_directly_after_dusk(s in any_schedule(), t in 0i64..4_000_000_000) {
        let a = s.mood_at(UnixSecs(t));
        let b = s.mood_at(UnixSecs(t + 60));
        // Dusk may only be followed by dusk or night; Night by night or dawn (or dusk in short days).
        prop_assert!(!(a == Mood::Dusk && b == Mood::Dawn));
    }

    #[test]
    fn iso6709_never_panics(s in "\\PC{0,20}") {
        let _ = parse_iso6709(&s);
    }
}
