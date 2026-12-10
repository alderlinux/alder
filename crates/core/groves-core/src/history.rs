//! A grove's history: what happened to it and when, kept as a JSON-lines log
//! per grove. Pure: parsing, rendering and the words; the engine stores it.

use serde::{Deserialize, Serialize};

/// The most entries kept per grove.
pub const KEEP: usize = 50;

/// What happened.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Kind {
    /// The grove was made from this base image (short form).
    Created {
        /// Short image name.
        image: String,
    },
    /// A check found this many updates.
    UpdatesFound {
        /// How many.
        count: u32,
    },
    /// An update installed this many packages.
    Updated {
        /// How many.
        packages: u32,
    },
    /// An app or command was exported.
    Exported {
        /// Its name.
        name: String,
    },
    /// An export was removed.
    Unexported {
        /// Its name.
        name: String,
    },
    /// Rebuilt from its base image.
    Reset,
    /// The resource limits changed.
    LimitsChanged,
}

/// One entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// Unix time, seconds.
    pub at: u64,
    /// What happened.
    #[serde(flatten)]
    pub kind: Kind,
}

impl Entry {
    /// The sentence shown in the History list.
    #[must_use]
    pub fn describe(&self) -> String {
        match &self.kind {
            Kind::Created { image } => format!("Created from {image}"),
            Kind::UpdatesFound { count: 1 } => "1 update found".to_owned(),
            Kind::UpdatesFound { count } => format!("{count} updates found"),
            Kind::Updated { packages: 1 } => "Updated 1 package".to_owned(),
            Kind::Updated { packages } => format!("Updated {packages} packages"),
            Kind::Exported { name } => format!("Exported {name}"),
            Kind::Unexported { name } => format!("Stopped exporting {name}"),
            Kind::Reset => "Reset to the base image".to_owned(),
            Kind::LimitsChanged => "Changed the resource limits".to_owned(),
        }
    }
}

/// Parse a log: one JSON object per line. A line that does not parse is
/// skipped (a log written by a newer version must not break an older one).
/// Newest first, at most [`KEEP`].
#[must_use]
pub fn parse_log(text: &str) -> Vec<Entry> {
    let mut entries: Vec<Entry> = text
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    entries.sort_by_key(|e| std::cmp::Reverse(e.at));
    entries.truncate(KEEP);
    entries
}

/// One line to append (with its newline).
///
/// # Errors
///
/// Serialisation failure, which cannot happen for these types.
pub fn render_line(entry: &Entry) -> Result<String, serde_json::Error> {
    Ok(format!("{}\n", serde_json::to_string(entry)?))
}

/// Whether a check that found `count` updates is news: it is not when the
/// newest entry about updates already says the same, and not at all for zero.
#[must_use]
pub fn finding_is_news(history: &[Entry], count: u32) -> bool {
    if count == 0 {
        return false;
    }
    let latest = history
        .iter()
        .find(|e| matches!(e.kind, Kind::UpdatesFound { .. } | Kind::Updated { .. }));
    !matches!(latest, Some(Entry { kind: Kind::UpdatesFound { count: c }, .. }) if *c == count)
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// Days since 1970-01-01 to (year, month 1..=12, day 1..=31), proleptic Gregorian.
/// Hinnant's civil-from-days; every step saturates, which only matters for
/// days billions of years away.
#[must_use]
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days.saturating_add(719_468);
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = doe
        .saturating_sub(doe.div_euclid(1460))
        .saturating_add(doe.div_euclid(36_524))
        .saturating_sub(doe.div_euclid(146_096))
        .div_euclid(365);
    let year = yoe.saturating_add(era.saturating_mul(400));
    let doy = doe.saturating_sub(
        yoe.saturating_mul(365)
            .saturating_add(yoe.div_euclid(4))
            .saturating_sub(yoe.div_euclid(100)),
    );
    let mp = doy.saturating_mul(5).saturating_add(2).div_euclid(153);
    let day = doy
        .saturating_sub(mp.saturating_mul(153).saturating_add(2).div_euclid(5))
        .saturating_add(1);
    let month = if mp < 10 {
        mp.saturating_add(3)
    } else {
        mp.saturating_sub(9)
    };
    (
        if month <= 2 {
            year.saturating_add(1)
        } else {
            year
        },
        u32::try_from(month).unwrap_or(1),
        u32::try_from(day).unwrap_or(1),
    )
}

/// "Today 08:02", "Yesterday", "3 Dec", or "3 Dec 2025" for another year.
/// `offset` is the local time zone's offset from UTC in seconds.
#[must_use]
pub fn when(now: u64, at: u64, offset: i64) -> String {
    let local = |t: u64| i64::try_from(t).unwrap_or(i64::MAX).saturating_add(offset);
    let (now_l, at_l) = (local(now), local(at));
    let (today, day) = (now_l.div_euclid(86_400), at_l.div_euclid(86_400));
    if day == today {
        let secs = at_l.rem_euclid(86_400);
        return format!(
            "Today {:02}:{:02}",
            secs.div_euclid(3600),
            secs.rem_euclid(3600).div_euclid(60)
        );
    }
    if day == today.saturating_sub(1) {
        return "Yesterday".to_owned();
    }
    let (y, m, d) = civil_from_days(day);
    let (ny, _, _) = civil_from_days(today);
    let month = MONTHS
        .get(usize::try_from(m.saturating_sub(1)).unwrap_or(0))
        .copied()
        .unwrap_or("");
    if y == ny {
        format!("{d} {month}")
    } else {
        format!("{d} {month} {y}")
    }
}
