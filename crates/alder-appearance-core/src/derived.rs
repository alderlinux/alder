//! What is derived from the settings besides colours (#598): fonts, icons, cursor, window
//! behaviour and the keyboard, in the formats KDE, KWin and GTK read.
//!
//! Alder owns the whole of a file only where it generates it (`settings.ini`, `gtk.css`, colour
//! schemes). In KDE's shared files it owns the keys named in [`derived`] and nothing else: the
//! writer ([`set_keys`]) changes those lines and leaves every other byte alone. No derived file or
//! key is ever an input: the functions here take configurations and nothing else (claim CF6).
//! The probe behind the design is `docs/evidence/config/2026-12-12-derived-files-probe.md`.

use alder_config::areas::{appearance, desk, input, power};
use alder_config::{Config, Value};

/// The shared KDE files Alder writes named keys into.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KdeFile {
    Kdeglobals,
    Kwinrc,
    Kcminputrc,
    Kxkbrc,
    Powerdevilrc,
}

impl KdeFile {
    pub fn name(self) -> &'static str {
        match self {
            KdeFile::Kdeglobals => "kdeglobals",
            KdeFile::Kwinrc => "kwinrc",
            KdeFile::Kcminputrc => "kcminputrc",
            KdeFile::Kxkbrc => "kxkbrc",
            KdeFile::Powerdevilrc => "powerdevilrc",
        }
    }
}

/// One key to set in a shared KDE file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyWrite {
    pub file: KdeFile,
    pub group: &'static str,
    pub key: &'static str,
    pub value: String,
}

/// The effective configuration of the areas the derived files come from.
#[derive(Clone, Copy, Debug)]
pub struct Inputs<'a> {
    pub appearance: &'a Config,
    pub desk: &'a Config,
    pub input: &'a Config,
    pub power: &'a Config,
}

/// A row of the table of derived files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub target: &'static str,
    pub format: &'static str,
    pub from: &'static str,
    /// `whole file` or `named keys`.
    pub owns: &'static str,
}

const fn row(
    target: &'static str,
    format: &'static str,
    from: &'static str,
    owns: &'static str,
) -> Row {
    Row {
        target,
        format,
        from,
        owns,
    }
}

/// Every derived file or key: its format, where it comes from, and what Alder owns of it.
pub fn derived() -> &'static [Row] {
    &ROWS
}

const WHOLE: &str = "whole file";
const KEYS: &str = "named keys";

static ROWS: [Row; 20] = [
    row(
        "~/.config/gtk-4.0/gtk.css",
        "CSS",
        "appearance: accent",
        WHOLE,
    ),
    row(
        "~/.config/gtk-3.0/gtk.css",
        "CSS",
        "appearance: style, accent",
        WHOLE,
    ),
    row(
        "~/.config/gtk-4.0/settings.ini",
        "INI",
        "appearance: style, icon_theme, fonts.*, cursor.*; desk: windows.buttons_*",
        WHOLE,
    ),
    row(
        "~/.config/gtk-3.0/settings.ini",
        "INI",
        "appearance: style, icon_theme, fonts.*, cursor.*; desk: windows.buttons_*",
        WHOLE,
    ),
    row(
        "~/.local/share/color-schemes/AlderLight.colors",
        "INI",
        "appearance: accent",
        WHOLE,
    ),
    row(
        "~/.local/share/color-schemes/AlderDark.colors",
        "INI",
        "appearance: accent",
        WHOLE,
    ),
    row(
        "kdeglobals [General] font, menuFont, toolBarFont, fixed; [WM] activeFont, inactiveFont",
        "INI",
        "appearance: fonts.interface, fonts.monospace",
        KEYS,
    ),
    row(
        "kdeglobals [General] XftAntialias, XftHintStyle, XftSubPixel",
        "INI",
        "appearance: fonts.antialiasing, fonts.hinting",
        KEYS,
    ),
    row(
        "kdeglobals [Icons] Theme",
        "INI",
        "appearance: icon_theme",
        KEYS,
    ),
    row(
        "kcminputrc [Mouse] cursorTheme, cursorSize",
        "INI",
        "appearance: cursor.theme, cursor.size",
        KEYS,
    ),
    row(
        "kcminputrc [Keyboard] RepeatDelay, RepeatRate",
        "INI",
        "input: keyboard.repeat_delay, keyboard.repeat_rate",
        KEYS,
    ),
    row(
        "kxkbrc [Layout] Use, LayoutList, VariantList, Options",
        "INI",
        "input: keyboard.layouts, keyboard.switch",
        KEYS,
    ),
    row(
        "kwinrc [org.kde.kdecoration2] ButtonsOnLeft, ButtonsOnRight",
        "INI",
        "desk: windows.buttons_left, windows.buttons_right",
        KEYS,
    ),
    row(
        "kwinrc [Windows] FocusPolicy, TitlebarDoubleClickCommand, CommandTitlebarWheel",
        "INI",
        "desk: windows.focus, windows.double_click, windows.middle_click",
        KEYS,
    ),
    row(
        "kwinrc [Windows] ElectricBorderMaximize, ElectricBorderTiling",
        "INI",
        "desk: windows.snapping",
        KEYS,
    ),
    row(
        "powerdevilrc screen off, sleep, lid and power button keys",
        "INI",
        "power: screen_off.*, sleep.*, lid, power_button",
        KEYS,
    ),
    row(
        "gsettings org.gnome.desktop.interface color-scheme, gtk-theme, accent-color",
        "GSettings",
        "appearance: style, accent",
        KEYS,
    ),
    row(
        "gsettings org.gnome.desktop.interface font-name, document-font-name, monospace-font-name, text-scaling-factor, font-antialiasing, font-hinting, icon-theme, cursor-theme, cursor-size",
        "GSettings",
        "appearance: fonts.*, icon_theme, cursor.*",
        KEYS,
    ),
    row(
        "gsettings org.gnome.desktop.wm.preferences button-layout",
        "GSettings",
        "desk: windows.buttons_left, windows.buttons_right",
        KEYS,
    ),
    row(
        "KWin InputDevice properties (pointer and touchpad, live, per device)",
        "D-Bus",
        "input: pointer.*, touchpad.*",
        KEYS,
    ),
];

/// A font as `Family Size` split into its family and size; the size is the last word if it is a
/// number, and 11 otherwise.
pub fn split_font(font: &str) -> (String, String) {
    let font = font.trim();
    match font.rsplit_once(' ') {
        Some((family, size))
            if !family.trim().is_empty()
                && !size.is_empty()
                && size.chars().all(|c| c.is_ascii_digit() || c == '.') =>
        {
            (family.trim().to_owned(), size.to_owned())
        }
        Some(_) | None => (font.to_owned(), "11".to_owned()),
    }
}

/// KDE's font string: `Family,size,-1,5,weight,italic,underline,strikeout,fixed pitch,...`.
pub fn kde_font(font: &str, fixed: bool) -> String {
    let (family, size) = split_font(font);
    let pitch = if fixed { "1" } else { "0" };
    format!("{family},{size},-1,5,50,0,0,0,{pitch},0")
}

/// KWin's letter for a title-bar button.
fn button_letter(name: &str) -> Option<char> {
    match name {
        "menu" => Some('M'),
        "on_all_desktops" => Some('S'),
        "keep_above" => Some('F'),
        "keep_below" => Some('B'),
        "shade" => Some('L'),
        "help" => Some('H'),
        "minimize" => Some('I'),
        "maximize" => Some('A'),
        "close" => Some('X'),
        _ => None,
    }
}

/// The names in a list-valued key.
fn names(config: &Config, key: &alder_config::Key) -> Vec<String> {
    config
        .list(key)
        .into_iter()
        .filter_map(|v| match v {
            Value::Text(t) => Some(t),
            Value::Bool(_) | Value::Int(_) | Value::Num(_) | Value::List(_) | Value::Table(_) => {
                None
            }
        })
        .collect()
}

fn buttons(config: &Config, key: &alder_config::Key) -> String {
    names(config, key)
        .iter()
        .filter_map(|n| button_letter(n))
        .collect()
}

/// GTK's `gtk-decoration-layout`: `left:right`, in GTK's names.
pub(crate) fn decoration_layout(config: &Config) -> String {
    let word = |n: &str| match n {
        "menu" => Some("icon"),
        "minimize" => Some("minimize"),
        "maximize" => Some("maximize"),
        "close" => Some("close"),
        _ => None,
    };
    let side = |key| {
        names(config, key)
            .iter()
            .filter_map(|n| word(n))
            .collect::<Vec<_>>()
            .join(",")
    };
    format!(
        "{}:{}",
        side(&desk::BUTTONS_LEFT),
        side(&desk::BUTTONS_RIGHT)
    )
}

fn yes(b: bool) -> String {
    if b { "true" } else { "false" }.to_owned()
}

fn kw(file: KdeFile, group: &'static str, key: &'static str, value: String) -> KeyWrite {
    KeyWrite {
        file,
        group,
        key,
        value,
    }
}

/// The keys to set in KDE's shared files. Total; the same inputs give the same list.
pub fn key_writes(inputs: &Inputs<'_>) -> Vec<KeyWrite> {
    use KdeFile::{Kcminputrc, Kdeglobals, Kwinrc, Kxkbrc};
    let (a, d, i) = (inputs.appearance, inputs.desk, inputs.input);
    let interface = a.text(&appearance::FONT_INTERFACE);
    let mono = a.text(&appearance::FONT_MONOSPACE);
    let mut out = vec![
        kw(Kdeglobals, "General", "font", kde_font(&interface, false)),
        kw(
            Kdeglobals,
            "General",
            "menuFont",
            kde_font(&interface, false),
        ),
        kw(
            Kdeglobals,
            "General",
            "toolBarFont",
            kde_font(&interface, false),
        ),
        kw(Kdeglobals, "General", "fixed", kde_font(&mono, true)),
        kw(Kdeglobals, "WM", "activeFont", kde_font(&interface, false)),
        kw(
            Kdeglobals,
            "WM",
            "inactiveFont",
            kde_font(&interface, false),
        ),
        kw(
            Kdeglobals,
            "General",
            "XftAntialias",
            yes(a.text(&appearance::ANTIALIASING) != "none"),
        ),
        kw(
            Kdeglobals,
            "General",
            "XftHintStyle",
            match a.text(&appearance::HINTING).as_str() {
                "none" => "hintnone",
                "medium" => "hintmedium",
                "full" => "hintfull",
                _ => "hintslight",
            }
            .to_owned(),
        ),
        kw(
            Kdeglobals,
            "General",
            "XftSubPixel",
            if a.text(&appearance::ANTIALIASING) == "rgba" {
                "rgb"
            } else {
                "none"
            }
            .to_owned(),
        ),
        kw(
            Kdeglobals,
            "Icons",
            "Theme",
            a.text(&appearance::ICON_THEME),
        ),
        kw(
            Kcminputrc,
            "Mouse",
            "cursorTheme",
            a.text(&appearance::CURSOR_THEME),
        ),
        kw(
            Kcminputrc,
            "Mouse",
            "cursorSize",
            a.int(&appearance::CURSOR_SIZE).to_string(),
        ),
        kw(
            Kcminputrc,
            "Keyboard",
            "RepeatDelay",
            i.int(&input::REPEAT_DELAY).to_string(),
        ),
        kw(
            Kcminputrc,
            "Keyboard",
            "RepeatRate",
            format!("{}", i.num(&input::REPEAT_RATE)),
        ),
        kw(
            Kwinrc,
            "org.kde.kdecoration2",
            "ButtonsOnLeft",
            buttons(d, &desk::BUTTONS_LEFT),
        ),
        kw(
            Kwinrc,
            "org.kde.kdecoration2",
            "ButtonsOnRight",
            buttons(d, &desk::BUTTONS_RIGHT),
        ),
        kw(
            Kwinrc,
            "Windows",
            "FocusPolicy",
            match d.text(&desk::FOCUS).as_str() {
                "follows_mouse" => "FocusFollowsMouse",
                "under_mouse" => "FocusUnderMouse",
                "strictly_under_mouse" => "FocusStrictlyUnderMouse",
                _ => "ClickToFocus",
            }
            .to_owned(),
        ),
        kw(
            Kwinrc,
            "Windows",
            "TitlebarDoubleClickCommand",
            match d.text(&desk::DOUBLE_CLICK).as_str() {
                "minimize" => "Minimize",
                "shade" => "Shade",
                "lower" => "Lower",
                "none" => "Nothing",
                _ => "Maximize",
            }
            .to_owned(),
        ),
        kw(
            Kwinrc,
            "Windows",
            "CommandTitlebarWheel",
            match d.text(&desk::MIDDLE_CLICK).as_str() {
                "lower" => "Lower",
                "shade" => "Shade",
                "close" => "Close",
                _ => "Nothing",
            }
            .to_owned(),
        ),
        kw(
            Kwinrc,
            "Windows",
            "ElectricBorderMaximize",
            yes(d.bool(&desk::SNAPPING)),
        ),
        kw(
            Kwinrc,
            "Windows",
            "ElectricBorderTiling",
            yes(d.bool(&desk::SNAPPING)),
        ),
    ];
    // Layouts: "layout" or "layout(variant)".
    let layouts = names(i, &input::LAYOUTS);
    let split = |l: &str| match l.split_once('(') {
        Some((name, rest)) => (name.to_owned(), rest.trim_end_matches(')').to_owned()),
        None => (l.to_owned(), String::new()),
    };
    let (list, variants): (Vec<String>, Vec<String>) = layouts.iter().map(|l| split(l)).unzip();
    out.push(kw(Kxkbrc, "Layout", "Use", "true".to_owned()));
    out.push(kw(Kxkbrc, "Layout", "LayoutList", list.join(",")));
    out.push(kw(Kxkbrc, "Layout", "VariantList", variants.join(",")));
    // KWin ignores `Options` in kxkbrc unless `ResetOldOptions=true` is also set (#1481).
    out.push(kw(Kxkbrc, "Layout", "ResetOldOptions", "true".to_owned()));
    out.push(kw(
        Kxkbrc,
        "Layout",
        "Options",
        match i.text(&input::SWITCH).as_str() {
            "ctrl_shift" => "grp:ctrl_shift_toggle",
            "super_space" => "grp:win_space_toggle",
            "caps_lock" => "grp:caps_toggle",
            "none" => "",
            _ => "grp:alt_shift_toggle",
        }
        .to_owned(),
    ));
    out.extend(power_writes(inputs.power));
    out
}

/// PowerDevil's actions, by its own numbers.
fn power_action(word: &str) -> &'static str {
    match word {
        "sleep" => "1",
        "shut_down" => "8",
        "ask" => "16",
        "lock" => "32",
        "screen_off" => "64",
        _ => "0",
    }
}

/// The idle times, the lid and the power button, for each of PowerDevil's profiles that a
/// person sets: on battery, and plugged in. Low battery keeps PowerDevil's own.
fn power_writes(p: &Config) -> Vec<KeyWrite> {
    use KdeFile::Powerdevilrc;
    let mut out = Vec::new();
    for (display, sleeping, screen, sleep) in [
        (
            "AC][Display",
            "AC][SuspendAndShutdown",
            &power::SCREEN_OFF_PLUGGED_IN,
            &power::SLEEP_PLUGGED_IN,
        ),
        (
            "Battery][Display",
            "Battery][SuspendAndShutdown",
            &power::SCREEN_OFF_BATTERY,
            &power::SLEEP_BATTERY,
        ),
    ] {
        let seconds = |minutes: i64| minutes.saturating_mul(60).to_string();
        let (screen, sleep) = (p.int(screen), p.int(sleep));
        let mut set = |group, key, value: String| out.push(kw(Powerdevilrc, group, key, value));
        set(display, "TurnOffDisplayWhenIdle", yes(screen > 0));
        if screen > 0 {
            set(display, "TurnOffDisplayIdleTimeoutSec", seconds(screen));
        }
        set(
            sleeping,
            "AutoSuspendAction",
            power_action(if sleep > 0 { "sleep" } else { "nothing" }).to_owned(),
        );
        if sleep > 0 {
            set(sleeping, "AutoSuspendIdleTimeoutSec", seconds(sleep));
        }
        set(
            sleeping,
            "LidAction",
            power_action(&p.text(&power::LID)).to_owned(),
        );
        set(
            sleeping,
            "InhibitLidActionWhenExternalMonitorPresent",
            yes(true),
        );
        set(
            sleeping,
            "PowerButtonAction",
            power_action(&p.text(&power::POWER_BUTTON)).to_owned(),
        );
    }
    out
}

/// GTK's `settings.ini` for the active style, with Alder's first line.
pub fn gtk_settings_ini(inputs: &Inputs<'_>, dark: bool) -> String {
    let a = inputs.appearance;
    let font = |f: &str| {
        let (family, size) = split_font(f);
        format!("{family} {size}")
    };
    let aa = a.text(&appearance::ANTIALIASING);
    let hinting = a.text(&appearance::HINTING);
    let xft_antialias = i32::from(aa != "none");
    let xft_hinting = i32::from(hinting != "none");
    let xft_hintstyle = match hinting.as_str() {
        "none" => "hintnone",
        "medium" => "hintmedium",
        "full" => "hintfull",
        _ => "hintslight",
    };
    let xft_rgba = if aa == "rgba" { "rgb" } else { "none" };
    let hint_metrics = xft_hinting;
    format!(
        "{first}\n\n[Settings]\ngtk-application-prefer-dark-theme={dark}\ngtk-font-name={font}\ngtk-icon-theme-name={icons}\ngtk-cursor-theme-name={cursor}\ngtk-cursor-theme-size={size}\ngtk-decoration-layout={layout}\ngtk-xft-antialias={xft_antialias}\ngtk-xft-hinting={xft_hinting}\ngtk-xft-hintstyle={xft_hintstyle}\ngtk-xft-rgba={xft_rgba}\ngtk-hint-font-metrics={hint_metrics}\n",
        first = alder_theme_bridges::GENERATED_INI_COMMENT,
        font = font(&a.text(&appearance::FONT_INTERFACE)),
        icons = a.text(&appearance::ICON_THEME),
        cursor = a.text(&appearance::CURSOR_THEME),
        size = a.int(&appearance::CURSOR_SIZE),
        layout = decoration_layout(inputs.desk),
    )
}

/// Set the named keys in `text` (an INI file) and change nothing else: lines of other keys,
/// comments, blank lines, other groups and their order stay byte for byte. A key that is there is
/// replaced in place; a missing key is added at the end of its group; a missing group is added at
/// the end of the file.
pub fn set_keys(text: &str, writes: &[&KeyWrite]) -> String {
    let mut lines: Vec<String> = text.split_inclusive('\n').map(str::to_owned).collect();
    for w in writes {
        let header = format!("[{}]", w.group);
        let new = format!("{}={}\n", w.key, w.value);
        let start = lines.iter().position(|l| l.trim_end() == header);
        let Some(start) = start else {
            if lines.last().is_some_and(|l| !l.ends_with('\n'))
                && let Some(last) = lines.last_mut()
            {
                last.push('\n');
            }
            if !lines.is_empty() {
                lines.push("\n".to_owned());
            }
            lines.push(format!("{header}\n"));
            lines.push(new);
            continue;
        };
        let body_start = start.saturating_add(1);
        let end = lines
            .iter()
            .enumerate()
            .skip(body_start)
            .find(|(_, l)| l.trim_start().starts_with('['))
            .map_or(lines.len(), |(i, _)| i);
        let found = lines
            .iter()
            .enumerate()
            .take(end)
            .skip(body_start)
            .find(|(_, l)| l.split_once('=').is_some_and(|(k, _)| k.trim() == w.key))
            .map(|(i, _)| i);
        match found {
            Some(i) => {
                if let Some(slot) = lines.get_mut(i)
                    && slot.trim_end_matches('\n').split_once('=').map(|(_, v)| v) != Some(&w.value)
                {
                    *slot = new;
                }
            }
            None => {
                // After the group's last key line, before trailing blank lines.
                let mut at = end;
                while at > body_start
                    && lines
                        .get(at.saturating_sub(1))
                        .is_some_and(|l| l.trim().is_empty())
                {
                    at = at.saturating_sub(1);
                }
                if at > 0
                    && lines
                        .get(at.saturating_sub(1))
                        .is_some_and(|l| !l.ends_with('\n'))
                    && let Some(prev) = lines.get_mut(at.saturating_sub(1))
                {
                    prev.push('\n');
                }
                lines.insert(at, new);
            }
        }
    }
    lines.concat()
}
