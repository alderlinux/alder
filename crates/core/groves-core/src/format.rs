//! Words and numbers for cards, in integers only.

/// Bytes as the mockups write them: `6.8 GB`, `212 MB`, `1.4 GB`. Decimal
/// units; one decimal from 1 GB, none below.
#[must_use]
pub fn bytes(n: u64) -> String {
    const UNITS: [(&str, u64); 4] = [
        ("TB", 1_000_000_000_000),
        ("GB", 1_000_000_000),
        ("MB", 1_000_000),
        ("kB", 1_000),
    ];
    for (label, size) in UNITS {
        if n >= size {
            if size >= 1_000_000_000 {
                let tenths = n.saturating_mul(10).checked_div(size).unwrap_or(0);
                let whole = tenths.checked_div(10).unwrap_or(0);
                let frac = tenths.checked_rem(10).unwrap_or(0);
                return format!("{whole}.{frac} {label}");
            }
            let whole = n.checked_div(size).unwrap_or(0);
            return format!("{whole} {label}");
        }
    }
    format!("{n} B")
}

/// Tenths of a percent as `12%` (no decimals above 10%, one below).
#[must_use]
pub fn percent(tenths: u32) -> String {
    if tenths >= 100 {
        format!("{}%", tenths.checked_div(10).unwrap_or(0))
    } else {
        format!(
            "{}.{}%",
            tenths.checked_div(10).unwrap_or(0),
            tenths.checked_rem(10).unwrap_or(0)
        )
    }
}

/// "updated 2 days ago" style age from seconds, coarse and honest.
#[must_use]
pub fn age(seconds: u64) -> String {
    let (n, unit) = if seconds < 90 {
        return "just now".to_owned();
    } else if seconds < 5400 {
        (seconds.checked_div(60).unwrap_or(0), "minute")
    } else if seconds < 129_600 {
        (seconds.checked_div(3600).unwrap_or(0), "hour")
    } else {
        (seconds.checked_div(86_400).unwrap_or(0), "day")
    };
    let plural = if n == 1 { "" } else { "s" };
    format!("{n} {unit}{plural} ago")
}
