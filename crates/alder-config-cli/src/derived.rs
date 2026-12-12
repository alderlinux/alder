//! What Alder generates from the settings. Until the derived-file generator (#598) owns this table
//! (and the command reads it from there), it lists what the appearance service writes today.

/// A derived file or key, and where it comes from.
struct Row {
    target: &'static str,
    area: &'static str,
    keys: &'static str,
}

const ROWS: [Row; 6] = [
    Row {
        target: "~/.config/gtk-4.0/gtk.css",
        area: "appearance",
        keys: "accent",
    },
    Row {
        target: "~/.config/gtk-3.0/gtk.css",
        area: "appearance",
        keys: "style, accent",
    },
    Row {
        target: "~/.local/share/color-schemes/AlderLight.colors",
        area: "appearance",
        keys: "accent",
    },
    Row {
        target: "~/.local/share/color-schemes/AlderDark.colors",
        area: "appearance",
        keys: "accent",
    },
    Row {
        target: "gsettings org.gnome.desktop.interface color-scheme",
        area: "appearance",
        keys: "style",
    },
    Row {
        target: "gsettings org.gnome.desktop.interface gtk-theme",
        area: "appearance",
        keys: "style",
    },
];

pub fn table() -> String {
    let mut out = String::from(
        "Generated from your settings at sign-in and on every change. Keep the settings, not these.\n\n",
    );
    for r in &ROWS {
        out.push_str(&format!("{:<56}{}: {}\n", r.target, r.area, r.keys));
    }
    out
}
