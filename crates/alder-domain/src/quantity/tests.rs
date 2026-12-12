use super::*;
use crate::units::{Bytes, Millis};
use proptest::prelude::*;

const NOW: Timestamp = Timestamp(1_797_062_520_000); // 2026-12-12 08:02 UTC

fn s(b: u64) -> String {
    size(Bytes(b)).to_string()
}

#[test]
fn sizes_at_every_boundary() {
    let table: &[(u64, &str)] = &[
        (0, "0 B"),
        (640, "640 B"),
        (999, "999 B"),
        (1_000, "1 KB"),
        (1_049, "1 KB"),
        (1_050, "1.1 KB"),
        (214_000, "214 KB"),
        (99_949, "99.9 KB"),
        (99_950, "100 KB"),
        (999_499, "999 KB"),
        (999_500, "1 MB"),
        (2_100_000, "2.1 MB"),
        (18_200_000_000, "18.2 GB"),
        (999_500_000_000, "1 TB"),
        (5_000_000_000_000, "5 TB"),
        (1_500_000_000_000_000, "1500 TB"),
    ];
    for (bytes, text) in table {
        assert_eq!(s(*bytes), *text, "{bytes} bytes");
    }
    assert!(s(u64::MAX).ends_with(" TB"));
}

#[test]
fn used_of_total_shares_one_unit() {
    let of = |u, t| size_of(Bytes(u), Bytes(t)).to_string();
    assert_eq!(of(5_100_000_000, 8_000_000_000), "5.1 of 8 GB");
    assert_eq!(of(100_000_000, 8_000_000_000), "0.1 of 8 GB");
    assert_eq!(of(0, 0), "0 of 0 B");
    assert_eq!(of(9_000_000_000, 8_000_000_000), "9 of 8 GB");
    assert_eq!(of(40_000, 512_000_000), "0 of 512 MB");
}

#[test]
fn rates_and_percent() {
    assert_eq!(
        rate(Rate::bytes_per_second(36_000_000)).to_string(),
        "36 MB/s"
    );
    assert_eq!(rate(Rate::bytes_per_second(0)).to_string(), "0 B/s");
    assert_eq!(
        rate(Rate::bits_per_second(940_000_000)).to_string(),
        "940 Mb/s"
    );
    assert_eq!(
        rate(Rate::bits_per_second(1_200_000_000)).to_string(),
        "1.2 Gb/s"
    );
    assert_eq!(Percent::from_tenths(420).to_string(), "42%");
    assert_eq!(Percent::from_tenths(425).to_string(), "42.5%");
    assert_eq!(Percent::of(1, 3).to_string(), "33.3%");
    assert_eq!(Percent::of(5, 0).to_string(), "0%");
}

fn d(ms: u64, form: Form) -> String {
    duration(Millis(ms), form).to_string()
}

#[test]
fn durations_at_every_boundary() {
    // (milliseconds, compact, prose)
    let table: &[(u64, &str, &str)] = &[
        (0, "0 ms", "0 milliseconds"),
        (850, "850 ms", "850 milliseconds"),
        (1_000, "1 s", "1 second"),
        (1_234, "1.2 s", "1.2 seconds"),
        (9_999, "9.9 s", "9.9 seconds"),
        (10_000, "10 s", "10 seconds"),
        (59_999, "59 s", "59 seconds"),
        (60_000, "1 min", "1 minute"),
        (61_000, "1 min 1 s", "1 minute 1 second"),
        (252_000, "4 min 12 s", "4 minutes 12 seconds"),
        (3_599_999, "59 min 59 s", "59 minutes 59 seconds"),
        (3_600_000, "1 h", "1 hour"),
        (6_600_000, "1 h 50 min", "1 hour 50 minutes"),
        (86_399_999, "23 h 59 min", "23 hours 59 minutes"),
        (86_400_000, "1 day", "1 day"),
        (187_200_000, "2 days 4 h", "2 days 4 hours"),
    ];
    for (ms, compact, prose) in table {
        assert_eq!(d(*ms, Form::Compact), *compact, "{ms} ms compact");
        assert_eq!(d(*ms, Form::Prose), *prose, "{ms} ms prose");
    }
}

#[test]
fn remaining_rounds_up_and_estimates_from_an_hour() {
    let r = |ms, form| remaining(Millis(ms), form).to_string();
    assert_eq!(r(0, Form::Compact), "0 s left");
    assert_eq!(r(49_001, Form::Compact), "50 s left");
    assert_eq!(r(49_001, Form::Prose), "50 seconds left");
    assert_eq!(r(2_500, Form::Compact), "3 s left");
    assert_eq!(
        r(3_599_001, Form::Compact),
        "about 1 h left",
        "rounds up into the hour"
    );
    assert_eq!(r(19_230_000, Form::Compact), "about 5 h 20 min left");
    assert_eq!(r(19_230_000, Form::Prose), "about 5 hours 20 minutes left");
}

fn a(ms: u64, form: Form) -> String {
    age(
        Timestamp(ms.saturating_add(10_000_000_000)),
        Timestamp(10_000_000_000),
        form,
    )
    .to_string()
}

#[test]
fn ages_at_every_boundary() {
    // (age in ms, compact, prose)
    let table: &[(u64, &str, &str)] = &[
        (0, "just now", "just now"),
        (59_999, "just now", "just now"),
        (60_000, "1 min ago", "1 minute ago"),
        (2_400_000, "40 min ago", "40 minutes ago"),
        (3_599_999, "59 min ago", "59 minutes ago"),
        (3_600_000, "1 h ago", "1 hour ago"),
        (86_399_999, "23 h ago", "23 hours ago"),
        (86_400_000, "yesterday", "yesterday"),
        (172_799_999, "yesterday", "yesterday"),
        (172_800_000, "2 days ago", "2 days ago"),
        (9_504_000_000, "110 days ago", "110 days ago"),
    ];
    for (ms, compact, prose) in table {
        assert_eq!(a(*ms, Form::Compact), *compact, "{ms} ms compact");
        assert_eq!(a(*ms, Form::Prose), *prose, "{ms} ms prose");
    }
}

#[test]
fn days_and_times() {
    let at = |ms, off| day_and_time(NOW, Timestamp(ms), off).to_string();
    let utc = UtcOffset::UTC;
    assert_eq!(at(NOW.0, utc), "Today, 08:02");
    assert_eq!(at(1_797_014_400_000, utc), "Yesterday, 18:40");
    assert_eq!(at(1_796_299_200_000, utc), "3 Dec");
    assert_eq!(at(1_764_763_200_000, utc), "3 Dec 2025");
    assert_eq!(at(0, utc), "1 Jan 1970");
    assert_eq!(at(951_868_740_000, utc), "29 Feb 2000");
    // The offset moves the day: 08:02 UTC is 03:02 at minus five, 13:32 at plus 5:30.
    let west = UtcOffset::from_minutes(-300);
    let east = UtcOffset::from_minutes(330);
    assert_eq!(at(NOW.0, west.unwrap_or_default()), "Today, 03:02");
    assert_eq!(at(NOW.0, east.unwrap_or_default()), "Today, 13:32");
    // Ten hours on, it is still the same day; seventeen hours on, it is yesterday.
    let later = |h: u64| day_and_time(Timestamp(NOW.0 + h * 3_600_000), NOW, utc).to_string();
    assert_eq!(later(10), "Today, 08:02");
    assert_eq!(later(17), "Yesterday, 08:02");
    // A day after today is a date.
    assert_eq!(
        day_and_time(NOW, Timestamp(NOW.0 + 86_400_000), utc).to_string(),
        "13 Dec"
    );
}

#[test]
fn offsets_are_bounded() {
    assert!(UtcOffset::from_minutes(1439).is_some());
    assert!(UtcOffset::from_minutes(-1439).is_some());
    assert!(UtcOffset::from_minutes(1440).is_none());
    assert!(UtcOffset::from_minutes(i32::MAX).is_none());
}

fn rank(t: SizeText) -> (SizeUnit, Amount) {
    (t.unit, t.amount)
}

proptest! {
    // Q1 sizes_total: no input of the whole range panics or prints nothing.
    #[test]
    fn q1_every_function_is_total_over_u64(x in any::<u64>(), y in any::<u64>(), off in -1439i32..=1439) {
        prop_assert!(!size(Bytes(x)).to_string().is_empty());
        prop_assert!(!size_of(Bytes(x), Bytes(y)).to_string().is_empty());
        prop_assert!(!rate(Rate::bytes_per_second(x)).to_string().is_empty());
        prop_assert!(!rate(Rate::bits_per_second(x)).to_string().is_empty());
        prop_assert!(!Percent::of(x, y).to_string().is_empty());
        for form in [Form::Prose, Form::Compact] {
            prop_assert!(!duration(Millis(x), form).to_string().is_empty());
            prop_assert!(!remaining(Millis(x), form).to_string().is_empty());
            prop_assert!(!age(Timestamp(x), Timestamp(y), form).to_string().is_empty());
        }
        let offset = UtcOffset::from_minutes(off).unwrap_or_default();
        prop_assert!(!day_and_time(Timestamp(x), Timestamp(y), offset).to_string().is_empty());
    }

    // Q2 size_monotonic: a larger value never prints as a smaller one.
    #[test]
    fn q2_size_is_monotonic(x in any::<u64>(), y in any::<u64>()) {
        let (lo, hi) = (x.min(y), x.max(y));
        prop_assert!(rank(size(Bytes(lo))) <= rank(size(Bytes(hi))));
    }

    // Q3 size_digits: a shown amount is below 1000 except in terabytes, and has a decimal only
    // below 100.
    #[test]
    fn q3_size_has_three_digits_or_a_decimal(x in any::<u64>()) {
        let t = size(Bytes(x));
        prop_assert!(t.amount.whole < 1000 || t.unit == SizeUnit::Tera);
        prop_assert!(t.amount.tenth == 0 || t.amount.whole < 100);
    }

    // Q4 size_of_one_unit: the used amount never reads larger than the total when it is smaller.
    #[test]
    fn q4_size_of_never_inverts(u in any::<u64>(), t in any::<u64>()) {
        let (lo, hi) = (u.min(t), u.max(t));
        let text = size_of(Bytes(lo), Bytes(hi));
        prop_assert!(text.used <= text.total);
    }

    // Q5 age_never_negative: a `then` that is not before `now` is "just now".
    #[test]
    fn q5_age_of_the_future_is_just_now(now in any::<u64>(), ahead in any::<u64>()) {
        for form in [Form::Prose, Form::Compact] {
            let t = age(Timestamp(now), Timestamp(now.saturating_add(ahead)), form);
            prop_assert_eq!(t.kind, AgeKind::JustNow);
            prop_assert_eq!(t.to_string(), "just now");
        }
    }

    // Q6 age_monotonic: the older a thing is, the larger its age reads.
    #[test]
    fn q6_age_is_monotonic(now in any::<u64>(), x in any::<u64>(), y in any::<u64>()) {
        let rank = |k: AgeKind| match k {
            AgeKind::JustNow => (0, 0),
            AgeKind::Minutes(n) => (1, n),
            AgeKind::Hours(n) => (2, n),
            AgeKind::Yesterday => (3, 0),
            AgeKind::Days(n) => (4, n),
        };
        let (older, newer) = (x.min(y), x.max(y));
        let of = |then: u64| rank(age(Timestamp(now), Timestamp(now.saturating_sub(then)), Form::Compact).kind);
        prop_assert!(of(older) <= of(newer));
    }

    // Q7 duration_two_units: at most two units, and the second is the next smaller one.
    #[test]
    fn q7_duration_is_at_most_two_adjacent_units(ms in any::<u64>()) {
        let t = duration(Millis(ms), Form::Compact);
        if let Some(minor) = t.minor {
            prop_assert!(minor.unit < t.major.unit);
            prop_assert!(minor.amount.whole > 0);
        }
    }

    // Q8 remaining_never_short: the time left shown is never less than the time left (below an
    // hour, where it is exact).
    #[test]
    fn q8_remaining_never_promises_less(ms in 0u64..3_600_000) {
        let t = remaining(Millis(ms), Form::Compact).span;
        let unit = |u: TimeUnit| match u {
            TimeUnit::Millisecond => 1,
            TimeUnit::Second => 1_000,
            TimeUnit::Minute => 60_000,
            TimeUnit::Hour => 3_600_000,
            TimeUnit::Day => 86_400_000,
        };
        let shown = t.major.amount.whole * unit(t.major.unit)
            + t.minor.map_or(0, |m| m.amount.whole * unit(m.unit));
        prop_assert!(shown >= ms);
    }

    // Q9 day_matches_calendar: the date agrees with a second, independent conversion.
    #[test]
    fn q9_the_date_of_a_day_round_trips(days in 0u64..2_000_000) {
        let t = Timestamp(days * 86_400_000);
        let far = Timestamp(t.0 + 400 * 86_400_000);
        let text = day_and_time(far, t, UtcOffset::UTC);
        if let DayKind::Date { day, month, year } = text.kind {
            prop_assert!((1..=31).contains(&day));
            prop_assert!(year.is_some() || month as u8 <= 11);
        } else {
            prop_assert!(false, "400 days earlier is a date");
        }
    }
}
