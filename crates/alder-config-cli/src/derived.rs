//! What Alder generates from the settings: the table is `alder_appearance_core::derived()`.

pub fn table() -> String {
    let mut out = String::from(
        "Generated from your settings at sign-in and on every change. Keep the settings, not these.\n\n",
    );
    for r in alder_appearance_core::derived() {
        out.push_str(&format!(
            "{:<72}{} ({}): {}\n",
            r.target, r.owns, r.format, r.from
        ));
    }
    out
}
