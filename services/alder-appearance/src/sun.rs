//! The sun, for `style = "auto"`: dark from an hour before sunset to sunrise, the wallpaper's
//! dusk and night (`alder-daylight` decides, from the system timezone's coordinates; with no
//! usable timezone it falls back to fixed hours).
//!
//! The wallpaper reads the same clock and zone for its own picture (`alder-wallpaper`); the two
//! agree because both ask `alder-daylight`.

use alder_domain::daylight::{Mood, Place, Schedule, UnixSecs, place_for_zone};

/// The timezone name, from `/etc/localtime`'s target.
fn zone_name() -> Option<String> {
    let link = std::fs::read_link("/etc/localtime").ok()?;
    let link = link.to_string_lossy();
    link.split_once("zoneinfo/").map(|(_, z)| z.to_owned())
}

fn place_of(zone: &str) -> Option<Place> {
    ["zone1970.tab", "zone.tab"].iter().find_map(|t| {
        let table = std::fs::read_to_string(format!("/usr/share/zoneinfo/{t}")).ok()?;
        place_for_zone(zone, &table)
    })
}

/// Whether `mood` is one the desk is dark in.
pub fn is_dark(mood: Mood) -> bool {
    matches!(mood, Mood::Dusk | Mood::Night)
}

/// Whether it is dusk or night now, here.
pub fn night_now() -> bool {
    let now = glib::real_time().div_euclid(1_000_000);
    let schedule = match zone_name().as_deref().and_then(place_of) {
        Some(place) => Schedule::Solar(place),
        None => {
            let offset = glib::DateTime::now_local()
                .ok()
                .and_then(|d| i32::try_from(d.utc_offset().as_seconds()).ok())
                .unwrap_or(0);
            Schedule::Clock { utc_offset: offset }
        }
    };
    is_dark(schedule.mood_at(UnixSecs(now)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dusk_and_night_are_dark_and_day_is_not() {
        assert!(!is_dark(Mood::Dawn));
        assert!(is_dark(Mood::Dusk));
        assert!(is_dark(Mood::Night));
    }
}
