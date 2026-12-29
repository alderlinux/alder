//! The Appearance page as data, read from the store's last report and from nothing else.
//!
//! The words are the mockups' (`13`, `13g`, `13h`, `13k`).

use std::path::Path as StdPath;

use alder_config::areas::appearance::{self as keys, WALLPAPER_FILE, WALLPAPER_MOOD};
use alder_config::{Config, Diagnostic, Reason, Severity, Source, SourceInfo, resolve};
use alder_tokens::Tokens;
use alder_view::{Action, ActionId, Banner, IconName, Label, Text, Tone, ViewError};

use crate::{Change, Control, State, Style, Wallpaper};

const FILE: &str = "appearance.toml";

/// What a style card's picture shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preview {
    /// The desk in light.
    Light,
    /// The desk in `color.dark`.
    Dark,
    /// Half of each.
    Split,
}

/// One of the three style cards.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StyleCard {
    /// What choosing it asks for.
    pub style: Style,
    /// Its caption.
    pub title: Text,
    /// Beside the caption ("Dark at 16:12").
    pub note: Option<Text>,
    /// Its picture.
    pub preview: Preview,
    /// The file says this one.
    pub chosen: bool,
    /// Its name for assistive technology.
    pub label: Label,
}

/// One accent swatch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Swatch {
    /// The accent's name in the tokens (`color.accent`), which gives its colours.
    pub accent: String,
    /// The file says this one.
    pub chosen: bool,
    /// Its name for assistive technology.
    pub label: Label,
}

/// The accent row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccentRow {
    /// The row's title.
    pub title: Text,
    /// The line under it.
    pub hint: Text,
    /// The swatches, in the tokens' order.
    pub swatches: Vec<Swatch>,
}

/// The frost switch's row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrostRow {
    /// The row's title.
    pub title: Text,
    /// The line under it.
    pub hint: Text,
    /// What the file says.
    pub on: bool,
    /// The switch's name for assistive technology.
    pub label: Label,
}

/// What a Fen wallpaper tile's thumbnail shows (`13w`, `13x`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WallpaperPreview {
    /// Dawn and dusk split diagonally in one thumbnail (`Follows the day`).
    Split,
    /// Fen at dawn.
    Dawn,
    /// Fen at dusk.
    Dusk,
    /// Fen at night.
    Night,
}

/// The wallpaper row on Appearance, and the visual chooser dialog when open (`13w`, `13x`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WallpaperRow {
    /// The row's title.
    pub title: Text,
    /// What shows now.
    pub value: Text,
    /// The row's name for assistive technology.
    pub label: Label,
    /// Fen's four, in the order they are offered (`Follows the day`, `Dawn`, `Dusk`, `Night`).
    pub items: Vec<WallpaperItem>,
    /// The words of the tile that asks for a picture.
    pub own: Text,
    /// The Wallpaper chooser dialog, when open (`13w`, `13x`).
    pub chooser: Option<WallpaperChooser>,
}

/// One of the wallpapers the desk ships.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WallpaperItem {
    /// What choosing it asks for.
    pub wallpaper: Wallpaper,
    /// Its tile caption (`Follows the day`, `Dawn`, `Dusk`, `Night`).
    pub title: Text,
    /// Its thumbnail picture.
    pub preview: WallpaperPreview,
    /// It is what shows now.
    pub chosen: bool,
    /// Its name for assistive technology.
    pub label: Label,
}

/// A picture of the person's own, shown as a tile under "Your picture" (`13x`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnWallpaper {
    /// The absolute path stored in `appearance.toml`.
    pub path: String,
    /// The file name shown under the thumbnail.
    pub name: Text,
    /// True while this picture is in force.
    pub chosen: bool,
    /// Its name for assistive technology.
    pub label: Label,
}

/// The Wallpaper chooser dialog (`13w`, `13x`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WallpaperChooser {
    /// The dialog's title ("Wallpaper").
    pub title: Text,
    /// First group heading ("Fen").
    pub fen_heading: Text,
    /// Second group heading ("Your picture").
    pub own_heading: Text,
    /// The person's chosen picture, when one is in force (`13x`).
    pub own: Option<OwnWallpaper>,
    /// The "Choose a picture…" tile's caption.
    pub choose: Text,
    /// Quiet footer note shown while a picture of one's own is in force (`13x`).
    pub note: Option<Text>,
    /// The close button's label ("Done").
    pub done: Text,
}

/// The whole page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Appearance {
    /// What is wrong with the file, across the top.
    pub banner: Option<Banner>,
    /// The controls are drawn dimmed and do nothing.
    pub read_only: bool,
    /// The style cards.
    pub styles: Vec<StyleCard>,
    /// The accent row.
    pub accent: AccentRow,
    /// The frost row.
    pub frost: FrostRow,
    /// The wallpaper row.
    pub wallpaper: WallpaperRow,
    /// The controls that wait for the store.
    pub pending: Vec<Control>,
}

/// The person's own file does not parse: its first syntax problem.
fn unreadable(diagnostics: &[Diagnostic]) -> Option<(&Diagnostic, &str)> {
    diagnostics
        .iter()
        .filter(|d| d.source == Source::User)
        .find_map(|d| match &d.reason {
            Reason::Syntax(reason) => Some((d, reason.as_str())),
            Reason::WrongKind { .. }
            | Reason::OutOfRange { .. }
            | Reason::UnknownValue { .. }
            | Reason::UnknownKey { .. }
            | Reason::EarlierName { .. } => None,
        })
}

/// Whether the person's own file does not parse.
pub(crate) fn broken(diagnostics: &[Diagnostic]) -> bool {
    unreadable(diagnostics).is_some()
}

/// Whether a control may write: the store has been heard, the file parses and no other tool
/// keeps it.
pub(crate) fn writable(state: &State) -> bool {
    state.report.as_ref().is_some_and(|report| {
        unreadable(&report.diagnostics).is_none()
            && match &report.source {
                SourceInfo::Managed { .. } => false,
                SourceInfo::Link { writable, .. } => *writable,
                SourceInfo::Absent | SourceInfo::File(_) => true,
            }
    })
}

/// Whether the page offers this change: an accent must be one of the tokens'.
pub(crate) fn offered(change: &Change) -> bool {
    match change {
        Change::Accent(name) => accents().iter().any(|a| a == name),
        Change::Wallpaper(Wallpaper::File(path)) => StdPath::new(path).is_absolute(),
        Change::Style(_) | Change::Frost(_) | Change::Wallpaper(_) => true,
    }
}

/// The file behind the page, where its words are kept: a link's target.
pub(crate) fn file(state: &State) -> Option<String> {
    match &state.report.as_ref()?.source {
        SourceInfo::Absent => None,
        SourceInfo::File(path) => Some(path.to_string()),
        SourceInfo::Link { target, .. } | SourceInfo::Managed { target, .. } => {
            Some(target.to_string())
        }
    }
}

/// The tokens' accents in their order. The tokens are embedded, so this reads no file.
fn accents() -> Vec<String> {
    Tokens::load().map_or_else(
        |_| Vec::new(),
        |t| t.accent_order().map(str::to_owned).collect(),
    )
}

/// `path` with the home folder written `~`.
fn shown(path: &str, home: &str) -> String {
    match StdPath::new(path).strip_prefix(home) {
        Ok(rest) if !home.is_empty() => format!("~/{}", rest.display()),
        Ok(_) | Err(_) => path.to_owned(),
    }
}

fn capitalised(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// "a, b and c".
fn listed(words: &[String]) -> String {
    match words.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        Some((last, _)) => last.clone(),
        None => String::new(),
    }
}

fn action(id: &str, words: &str) -> Result<Action, ViewError> {
    Ok(Action::new(
        ActionId::new(id)?,
        Text::new(words),
        Label::new(words)?,
    ))
}

fn banner(
    tone: Tone,
    icon: &str,
    title: String,
    detail: String,
    actions: Vec<Action>,
) -> Result<Banner, ViewError> {
    Ok(Banner {
        tone,
        icon: Some(IconName::new(icon)?),
        title: Text::new(title),
        detail: Some(Text::new(detail)),
        actions,
    })
}

/// The sentence for one wrong value, and what still works.
fn mistake(diagnostic: &Diagnostic, config: &Config) -> String {
    match (diagnostic.key.as_deref(), &diagnostic.reason) {
        (Some("accent"), Reason::UnknownValue { found, .. }) => format!(
            "\u{201c}{found}\u{201d} is not an accent. Accents are {}. The accent stays {} and the rest of the file \
             applies. Choose one here to mend it.",
            listed(&accents()),
            keys::accent(config),
        ),
        (Some(key), Reason::UnknownValue { found, allowed }) => format!(
            "\u{201c}{found}\u{201d} is not a valid {key}. Valid choices are {}. {} stays as it was and the rest of the file applies.",
            listed(allowed),
            capitalised(key),
        ),
        (key, _) => {
            let kept = key.unwrap_or("that setting");
            format!(
                "{}. {} stays as it was and the rest of the file applies.",
                capitalised(&diagnostic.message()),
                capitalised(kept),
            )
        }
    }
}

/// One banner at most, the one that stops the most first.
fn problem(state: &State, config: &Config) -> Result<Option<Banner>, ViewError> {
    let Some(report) = &state.report else {
        return Ok(None);
    };
    if let Some((diagnostic, reason)) = unreadable(&report.diagnostics) {
        return banner(
            Tone::Danger,
            "circle-alert",
            format!("{FILE} cannot be read"),
            format!(
                "Line {}: {}. Alder keeps the settings it had before the mistake. Nothing on \
                 this page can be changed until the file can be read.",
                diagnostic.line,
                reason.trim().trim_end_matches('.'),
            ),
            vec![action("open-editor", "Open in Editor")?],
        )
        .map(Some);
    }
    if let SourceInfo::Managed { target, .. }
    | SourceInfo::Link {
        target,
        writable: false,
        ..
    } = &report.source
    {
        return banner(
            Tone::Neutral,
            "lock",
            "This file is managed by a dotfiles tool".to_owned(),
            format!(
                "{FILE} is a link to {}, which this account cannot write. Change it there; this \
                 page shows what it says.",
                shown(&target.to_string(), &state.home),
            ),
            vec![action("show-files", "Show in Files")?],
        )
        .map(Some);
    }
    let wrong = report
        .diagnostics
        .iter()
        .find(|d| d.source == Source::User && d.severity() == Severity::Error);
    if let Some(diagnostic) = wrong {
        return banner(
            Tone::Warn,
            "triangle-alert",
            format!("{FILE} has a mistake on line {}", diagnostic.line),
            mistake(diagnostic, config),
            vec![action("open-editor", "Open in Editor")?],
        )
        .map(Some);
    }
    match &state.unsaved {
        Some(reason) => banner(
            Tone::Warn,
            "triangle-alert",
            format!("{FILE} could not be saved"),
            reason.clone(),
            Vec::new(),
        )
        .map(Some),
        None => Ok(None),
    }
}

fn styles(state: &State, config: &Config) -> Result<Vec<StyleCard>, ViewError> {
    let now = config.text(&keys::STYLE);
    Style::ALL
        .into_iter()
        .map(|style| {
            let (title, preview) = match style {
                Style::Light => ("Light", Preview::Light),
                Style::Dark => ("Dark", Preview::Dark),
                Style::Auto => ("Follow the sun", Preview::Split),
            };
            let note = match (style, state.dark_at) {
                (Style::Auto, Some(at)) => Some(Text::new(format!(
                    "Dark at {:02}:{:02}",
                    at.hour, at.minute
                ))),
                (Style::Light | Style::Dark | Style::Auto, _) => None,
            };
            Ok(StyleCard {
                style,
                title: Text::new(title),
                note,
                preview,
                chosen: now == style.word(),
                label: Label::new(format!("{title} style"))?,
            })
        })
        .collect()
}

fn swatches(config: &Config) -> Result<Vec<Swatch>, ViewError> {
    let now = keys::accent(config);
    accents()
        .into_iter()
        .map(|accent| {
            Ok(Swatch {
                chosen: accent == now,
                label: Label::new(format!("{} accent", capitalised(&accent)))?,
                accent,
            })
        })
        .collect()
}

const fn fen_row_value(wallpaper: &Wallpaper) -> &'static str {
    match wallpaper {
        Wallpaper::Dawn => "Fen, dawn",
        Wallpaper::Dusk => "Fen, dusk",
        Wallpaper::Night => "Fen, night",
        Wallpaper::Automatic | Wallpaper::File(_) => "Fen, dawn and dusk",
    }
}

const fn fen_tile_title(wallpaper: &Wallpaper) -> &'static str {
    match wallpaper {
        Wallpaper::Dawn => "Dawn",
        Wallpaper::Dusk => "Dusk",
        Wallpaper::Night => "Night",
        Wallpaper::Automatic | Wallpaper::File(_) => "Follows the day",
    }
}

const fn fen_preview(wallpaper: &Wallpaper) -> WallpaperPreview {
    match wallpaper {
        Wallpaper::Dawn => WallpaperPreview::Dawn,
        Wallpaper::Dusk => WallpaperPreview::Dusk,
        Wallpaper::Night => WallpaperPreview::Night,
        Wallpaper::Automatic | Wallpaper::File(_) => WallpaperPreview::Split,
    }
}

/// What shows now: the person's picture if the file names one, else Fen by its mood.
fn shown_wallpaper(config: &Config) -> Wallpaper {
    let file = config.text(&WALLPAPER_FILE);
    if !file.is_empty() {
        return Wallpaper::File(file);
    }
    match config.text(&WALLPAPER_MOOD).as_str() {
        "dawn" => Wallpaper::Dawn,
        "dusk" => Wallpaper::Dusk,
        "night" => Wallpaper::Night,
        _ => Wallpaper::Automatic,
    }
}

fn wallpaper(state: &State, config: &Config) -> Result<WallpaperRow, ViewError> {
    let now = shown_wallpaper(config);
    let value = match &now {
        Wallpaper::File(path) => StdPath::new(path)
            .file_name()
            .map_or_else(|| path.clone(), |n| n.to_string_lossy().into_owned()),
        Wallpaper::Automatic | Wallpaper::Dawn | Wallpaper::Dusk | Wallpaper::Night => {
            fen_row_value(&now).to_owned()
        }
    };
    let items = Wallpaper::FEN
        .into_iter()
        .map(|wallpaper| {
            let title = fen_tile_title(&wallpaper);
            Ok(WallpaperItem {
                preview: fen_preview(&wallpaper),
                title: Text::new(title),
                chosen: wallpaper == now,
                label: Label::new(format!("{title} wallpaper"))?,
                wallpaper,
            })
        })
        .collect::<Result<Vec<_>, ViewError>>()?;
    let choose_words = "Choose a picture\u{2026}";
    let chooser = if state.wallpaper_open {
        let own = match &now {
            Wallpaper::File(path) => Some(OwnWallpaper {
                path: path.clone(),
                name: Text::new(value.clone()),
                chosen: true,
                label: Label::new(format!("{value} wallpaper"))?,
            }),
            Wallpaper::Automatic | Wallpaper::Dawn | Wallpaper::Dusk | Wallpaper::Night => None,
        };
        let note = own
            .is_some()
            .then(|| Text::new("Choose a Fen picture to go back."));
        Some(WallpaperChooser {
            title: Text::new("Wallpaper"),
            fen_heading: Text::new("Fen"),
            own_heading: Text::new("Your picture"),
            own,
            choose: Text::new(choose_words),
            note,
            done: Text::new("Done"),
        })
    } else {
        None
    };
    Ok(WallpaperRow {
        title: Text::new("Wallpaper"),
        label: Label::new(format!("Wallpaper: {value}"))?,
        value: Text::new(value),
        items,
        own: Text::new(choose_words),
        chooser,
    })
}

pub(crate) fn view(state: &State) -> Result<Appearance, ViewError> {
    // Before the store is heard, the defaults are shown and nothing can be used.
    let config = state.report.as_ref().map_or_else(
        || resolve(&keys::SCHEMA, &[]).0,
        |report| report.config.clone(),
    );
    Ok(Appearance {
        banner: problem(state, &config)?,
        read_only: !writable(state),
        styles: styles(state, &config)?,
        accent: AccentRow {
            title: Text::new("Accent colour"),
            hint: Text::new(
                "For focus, selection and the main action. Copper is Alder\u{2019}s own. \
                 Open apps pick up the new accent when reopened.",
            ),
            swatches: swatches(&config)?,
        },
        frost: FrostRow {
            title: Text::new("Frosted taskbar and panels"),
            hint: Text::new("Off: the same colours, opaque."),
            on: keys::frost(&config),
            label: Label::new("Frosted taskbar and panels")?,
        },
        wallpaper: wallpaper(state, &config)?,
        pending: state.pending.keys().copied().collect(),
    })
}
