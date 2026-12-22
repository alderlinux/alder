//! The launcher's decisions: what a query finds, in which order, and how the full-screen grid
//! sorts apps into categories (`m1-2-launcher.png`, `04b-launcher-fullscreen.png`).
//!
//! Core tier, no I/O. The edge ([`alder-launcher`]) builds [`Entry`] values from the desktop
//! files, the home directory and the window list, and draws what [`search`] returns. Results are
//! grouped Apps, Settings, Files, Windows, in that order, at most [`GROUP_LIMIT`] in a group.
//! The result depends only on the entries and the query, never on their order of arrival.

use alder_view::IconName;

use crate::WindowId;

/// Most results in one group when the filter is All.
pub const GROUP_LIMIT: usize = 4;
/// Most results when one filter chip narrows the list to one group.
pub const FILTERED_LIMIT: usize = 8;

/// What kind of thing a result is. The declaration order is the order of the groups.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// A grove, by name (`08e`: the first group when the query is its name).
    Grove,
    App,
    Setting,
    File,
    Window,
    /// A desk action: lock, sleep, restart, sign out.
    Action,
    /// The answer to a `=` sum. Never found by a search; made by [`prefixed`].
    Calc,
    /// A `>` command line, run through the Terminal. Made by [`prefixed`].
    Command,
    /// A handoff offered for a grove ("Open in Terminal"). Last, so that a query for an app never
    /// opens one on Enter.
    Offer,
}

impl Kind {
    pub fn heading(self) -> &'static str {
        match self {
            Kind::Grove => "Grove",
            Kind::App => "Apps",
            Kind::Setting => "Settings",
            Kind::File => "Files",
            Kind::Window => "Windows",
            Kind::Action => "Actions",
            Kind::Calc => "Calculator",
            Kind::Command => "Command",
            Kind::Offer => "Open",
        }
    }
}

/// The filter chips, in the order `Tab` visits them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Filter {
    #[default]
    All,
    Apps,
    Files,
    Settings,
    Windows,
    Groves,
    Actions,
}

impl Filter {
    pub const ALL: [Filter; 7] = [
        Filter::All,
        Filter::Apps,
        Filter::Files,
        Filter::Settings,
        Filter::Windows,
        Filter::Groves,
        Filter::Actions,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Filter::All => "All",
            Filter::Apps => "Apps",
            Filter::Files => "Files",
            Filter::Settings => "Settings",
            Filter::Windows => "Windows",
            Filter::Groves => "Groves",
            Filter::Actions => "Actions",
        }
    }

    /// The chip's glyph in the kit's set, as `04-launcher` draws it; "All" has none.
    pub fn icon(self) -> Option<IconName> {
        let name = match self {
            Filter::All => return None,
            Filter::Apps => "layout-grid",
            Filter::Files => "file",
            Filter::Settings => "settings",
            Filter::Windows => "app-window",
            Filter::Groves => "box",
            Filter::Actions => "zap",
        };
        IconName::new(name).ok()
    }

    /// A successful list, even an empty one, makes Groves available. A failed
    /// refresh of the active Groves filter returns to All without changing the query.
    pub fn effective(self, groves_available: bool) -> Filter {
        if self == Self::Groves && !groves_available {
            Self::All
        } else {
            self
        }
    }

    /// A service failure can broaden an empty Groves search to All. That
    /// isn't a new user query: don't arm Enter on an unrelated first result.
    pub fn refresh(self, available: bool, selection: Selection) -> (Filter, Selection) {
        let filter = self.effective(available);
        if filter != self {
            (filter, Selection::Cleared)
        } else {
            (filter, selection)
        }
    }

    /// Filter chips in the same order as keyboard traversal.
    pub fn visible(groves_available: bool) -> Vec<Filter> {
        Self::ALL
            .into_iter()
            .filter(|f| f.effective(groves_available) == *f)
            .collect()
    }

    /// Tab and Shift+Tab wrap over exactly the chips on screen.
    pub fn tab(self, groves_available: bool, back: bool) -> Filter {
        step(
            &Self::visible(groves_available),
            self.effective(groves_available),
            back,
        )
    }

    fn admits(self, kind: Kind) -> bool {
        match self {
            Filter::All => true,
            Filter::Apps => kind == Kind::App,
            Filter::Files => kind == Kind::File,
            Filter::Settings => kind == Kind::Setting,
            Filter::Windows => kind == Kind::Window,
            Filter::Groves => matches!(kind, Kind::Grove | Kind::Offer),
            Filter::Actions => kind == Kind::Action,
        }
    }
}

/// The element after (or before) `current` in `all`, wrapping; `current` itself if it is not there.
fn step<T: Copy + PartialEq>(all: &[T], current: T, back: bool) -> T {
    let found =
        |it: &mut dyn Iterator<Item = &T>| it.skip_while(|x| **x != current).nth(1).copied();
    let next = if back {
        found(&mut all.iter().rev().cycle().take(all.len().saturating_mul(2)))
    } else {
        found(&mut all.iter().cycle().take(all.len().saturating_mul(2)))
    };
    next.unwrap_or(current)
}

/// One thing the launcher can open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub kind: Kind,
    /// What the edge needs to open it: a desktop-file id, a settings page id, a path, a window.
    pub key: String,
    pub name: String,
    /// The grey text after the name: where a file is, which app a window belongs to.
    pub detail: String,
    /// Extra words that find it without being shown (generic name, keywords).
    pub keywords: Vec<String>,
    /// The right-hand text: "Open", "Edited 12 min ago", "Folder".
    pub trailing: String,
    /// Set for windows: what to activate.
    pub window: Option<WindowId>,
    /// The grove this is in or about, drawn as the grove chip (`08e`).
    pub chip: Option<GroveChip>,
}

/// A grove as the chip shows it: the tile's letter and colour, then the name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroveChip {
    pub name: String,
    pub monogram: char,
    pub dye: alder_view::Dye,
}

impl alder_command::Ranked for Entry {
    fn title(&self) -> &str {
        &self.name
    }
    fn detail(&self) -> Option<&str> {
        Some(&self.detail)
    }
    fn keywords(&self) -> &[String] {
        &self.keywords
    }
    fn tiebreak(&self) -> &str {
        &self.key
    }
}

/// The glyph of a System Settings page by its desktop id, for the row tile of `04-launcher`.
/// A page without one of its own draws the cog.
fn page_glyph(key: &str) -> &'static str {
    match key.trim_end_matches(".desktop") {
        "kcm_kscreen" => "monitor",
        "kcm_bluetooth" => "bluetooth",
        "kcm_pulseaudio" => "volume-2",
        "kcm_networkmanagement" => "wifi",
        "kcm_powerdevilprofilesconfig" => "battery",
        "kcm_nightlight" | "kcm_nightcolor" => "moon",
        "kcm_colors" | "kcm_lookandfeel" => "palette",
        "kcm_fonts" => "type",
        "kcm_keyboard" => "keyboard",
        "kcm_regionandlang" => "languages",
        "kcm_printer_manager" => "printer",
        "kcm_users" => "user",
        "kcm_access" => "accessibility",
        _ => "settings",
    }
}

impl Entry {
    /// The glyph in this result's row tile. `None` for a result drawn with something else: an
    /// app's or a window's own icon, or an offer's glyph, which the offer names.
    pub fn glyph(&self) -> Option<IconName> {
        let name = match self.kind {
            Kind::Grove => "box",
            Kind::Setting => page_glyph(&self.key),
            Kind::File if self.trailing == "Folder" => "folder",
            Kind::File => "file-text",
            Kind::Calc => "calculator",
            Kind::Command => "square-terminal",
            Kind::Action => match self.key.as_str() {
                "lock" => "lock",
                "sleep" => "moon",
                "restart" => "rotate-cw",
                _ => "log-out",
            },
            Kind::App | Kind::Window | Kind::Offer => return None,
        };
        IconName::new(name).ok()
    }

    pub fn new(kind: Kind, key: &str, name: &str) -> Self {
        Entry {
            kind,
            key: key.to_owned(),
            name: name.to_owned(),
            detail: String::new(),
            keywords: Vec::new(),
            trailing: String::new(),
            window: None,
            chip: None,
        }
    }
}

/// A group of results under one heading.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub kind: Kind,
    pub entries: Vec<Entry>,
}

/// A window title as the launcher shows it: the document's name. Apps decorate titles with
/// where the file is and which app it is open in ("principles.md (~/) - Text Editor"); the
/// result row already says the app, and the path is noise.
pub fn document_name(title: &str, app: &str) -> String {
    let mut t = title.trim();
    for sep in [" - ", " \u{2014} ", " \u{2013} "] {
        if let Some(rest) = t.strip_suffix(app).and_then(|r| r.strip_suffix(sep)) {
            t = rest.trim_end();
            break;
        }
    }
    if t.ends_with(')')
        && let Some((head, _)) = t.rsplit_once(" (")
        && !head.is_empty()
    {
        t = head.trim_end();
    }
    if t.is_empty() {
        title.trim().to_owned()
    } else {
        t.to_owned()
    }
}

/// The grouped results for a query under a filter.
///
/// Within a group: better score first, then name, then key, so the order is total and the same
/// for any permutation of `entries`. Empty groups are left out.
pub fn search(entries: &[Entry], query: &str, filter: Filter) -> Vec<Group> {
    let q = query.trim().to_lowercase();
    let limit = if filter == Filter::All {
        GROUP_LIMIT
    } else {
        FILTERED_LIMIT
    };
    let kinds = [
        Kind::Grove,
        Kind::App,
        Kind::Setting,
        Kind::File,
        Kind::Window,
        Kind::Action,
        Kind::Offer,
    ];
    kinds
        .into_iter()
        .filter(|k| filter.admits(*k))
        .filter_map(|kind| {
            let of_kind: Vec<&Entry> = entries.iter().filter(|e| e.kind == kind).collect();
            let mut hits = alder_command::rank(&q, &of_kind);
            hits.truncate(limit);
            (!hits.is_empty()).then(|| Group {
                kind,
                entries: hits.into_iter().map(|e| Entry::clone(e)).collect(),
            })
        })
        .collect()
}

/// Most pinned apps the launcher's start page shows (two rows of seven, as in `04-launcher`).
pub const HOME_PINNED: usize = 14;
/// Most lines under "Pick up where you left off".
pub const HOME_RECENT: usize = 3;

/// What the launcher shows before anything is typed (`04-launcher`): the pinned apps, the same
/// list as the taskbar's pins, then the few things most likely to be wanted back.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Home {
    pub pinned: Vec<Entry>,
    pub recent: Vec<Entry>,
}

impl Home {
    /// Every entry in display order, for the arrow keys and Enter.
    pub fn flat(&self) -> Vec<&Entry> {
        self.pinned.iter().chain(self.recent.iter()).collect()
    }
}

/// The start page. `pins` are desktop-file ids (with or without `.desktop`) in the order the user
/// pinned them; a pin that names no installed app is skipped, and an app is never listed twice.
/// "Pick up where you left off" is the open windows of `entries` first, then `recents` (the
/// desktop's recent-files list, newest first, already without folders and missing files).
pub fn home(entries: &[Entry], recents: &[Entry], pins: &[crate::AppId]) -> Home {
    let mut pinned: Vec<Entry> = Vec::new();
    for pin in pins {
        let found = entries
            .iter()
            .find(|e| e.kind == Kind::App && crate::AppId::new(&e.key) == *pin);
        if let Some(e) = found
            && !pinned.iter().any(|p| p.key == e.key)
            && pinned.len() < HOME_PINNED
        {
            pinned.push(e.clone());
        }
    }
    let windows = entries.iter().filter(|e| e.kind == Kind::Window);
    let recent = windows.chain(recents).take(HOME_RECENT).cloned().collect();
    Home { pinned, recent }
}

/// The one row a prefixed query gives: `=` and a sum is the calculator, `>` and a line is a
/// command for the Terminal. `None` for any other query. The calculator row's key is the result
/// as it is copied (empty while the text is not a sum, when the name says why); the command row's
/// key is the line (empty until there is one).
pub fn prefixed(query: &str) -> Option<Entry> {
    let q = query.trim_start();
    if let Some(sum) = q.strip_prefix('=') {
        let sum = sum.trim();
        let mut e = match crate::calc::eval(sum) {
            Ok(v) => {
                let shown = crate::calc::show(v);
                let mut e = Entry::new(Kind::Calc, &shown, &shown);
                e.trailing = "Copy".to_owned();
                e
            }
            Err(why) => Entry::new(Kind::Calc, "", &why.to_string()),
        };
        e.detail = sum.to_owned();
        return Some(e);
    }
    let line = q.strip_prefix('>')?.trim();
    let mut e = Entry::new(
        Kind::Command,
        line,
        if line.is_empty() {
            "Type a command"
        } else {
            line
        },
    );
    if !line.is_empty() {
        e.detail = "Run in Terminal".to_owned();
        e.trailing = "Run".to_owned();
    }
    Some(e)
}

/// The desk actions the launcher offers (`04-launcher`: "Actions"). The key is what the edge
/// carries out; the keywords find an action by the other names people use for it.
pub fn actions() -> Vec<Entry> {
    let rows: [(&str, &str, &str, &[&str]); 4] = [
        ("lock", "Lock", "lock screen", &["lock", "screen", "secure"]),
        (
            "sleep",
            "Sleep",
            "suspend",
            &["sleep", "suspend", "standby"],
        ),
        ("restart", "Restart", "reboot", &["restart", "reboot"]),
        (
            "log-out",
            "Sign out",
            "log out",
            &["sign", "out", "log", "logout"],
        ),
    ];
    rows.into_iter()
        .map(|(key, name, detail, words)| {
            let mut e = Entry::new(Kind::Action, key, name);
            e.detail = detail.to_owned();
            e.keywords = words.iter().map(|w| (*w).to_owned()).collect();
            e.trailing = "Run".to_owned();
            e
        })
        .collect()
}

/// The result `Enter` opens: the first of the first group.
pub fn first(groups: &[Group]) -> Option<&Entry> {
    groups.first().and_then(|g| g.entries.first())
}

/// The flat list of results in display order, for moving the selection with the arrow keys.
pub fn flatten(groups: &[Group]) -> Vec<&Entry> {
    groups.iter().flat_map(|g| g.entries.iter()).collect()
}

/// A new query or filter selects its first result, even if it arrives late.
/// A refresh must never silently redirect Enter to a different target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    First,
    At(usize),
    Cleared,
}

impl Selection {
    pub fn index(self) -> Option<usize> {
        match self {
            Self::At(i) => Some(i),
            Self::First | Self::Cleared => None,
        }
    }

    fn refresh<T>(self, old: &[T], new: &[T], same: impl Fn(&T, &T) -> bool) -> Self {
        match self {
            Self::First if !new.is_empty() => Self::At(0),
            Self::First | Self::Cleared => self,
            Self::At(i) => old
                .get(i)
                .and_then(|target| new.iter().position(|item| same(target, item)))
                .map_or(Self::Cleared, Self::At),
        }
    }

    pub fn results(self, old: &[Entry], new: &[Entry]) -> Self {
        self.refresh(old, new, |a, b| a.kind == b.kind && a.key == b.key)
    }

    pub fn tiles(self, old: &[GridApp], new: &[GridApp]) -> Self {
        self.refresh(old, new, |a, b| a.key == b.key)
    }

    pub fn arrow(self, len: usize, delta: isize) -> Self {
        if len == 0 {
            return self;
        }
        match self.index() {
            Some(at) => Self::At(move_selection(at, len, delta)),
            None if delta < 0 => Self::At(len.saturating_sub(1)),
            None => Self::At(0),
        }
    }

    pub fn grid_arrow(self, len: usize, columns: usize, step: GridStep) -> Self {
        if len == 0 {
            return self;
        }
        match self.index() {
            Some(at) => Self::At(grid_move(at, len, columns, step)),
            None => Self::At(0),
        }
    }
}

/// An app's name as the lines under its pinned tile: one when it has at most `chars` characters,
/// else two, broken at the space that leaves the longer line shortest. A name is the app's own
/// and is never reworded (#1412); one with no space stays whole, for the view to cut off.
///
/// The break is made here, not by the view's wrapping: GTK sizes a wrapping label as one line
/// when it is given no width, and the launcher's panel came out too short for its footer.
pub fn name_lines(name: &str, chars: usize) -> String {
    if name.chars().count() <= chars {
        return name.to_owned();
    }
    name.match_indices(' ')
        .filter_map(|(at, _)| Some((name.get(..at)?, name.get(at..)?.strip_prefix(' ')?)))
        .min_by_key(|(first, second)| first.chars().count().max(second.chars().count()))
        .map_or_else(
            || name.to_owned(),
            |(first, second)| format!("{first}\n{second}"),
        )
}

/// Where the arrow keys move the selection in the grid of apps, which is `columns` wide and has
/// `len` tiles. Left and right step one tile, up and down one row; the selection stops at the
/// ends instead of wrapping, and down from a short last row lands on the last tile.
pub fn grid_move(selected: usize, len: usize, columns: usize, step: GridStep) -> usize {
    let Some(last) = len.checked_sub(1) else {
        return 0;
    };
    let selected = selected.min(last);
    let columns = columns.max(1);
    match step {
        GridStep::Left => selected.saturating_sub(1),
        GridStep::Right => selected.saturating_add(1).min(last),
        GridStep::Up => {
            if selected < columns {
                selected
            } else {
                selected.saturating_sub(columns)
            }
        }
        GridStep::Down => {
            let below = selected.saturating_add(columns);
            if below <= last {
                below
            } else if selected.checked_div(columns) == last.checked_div(columns) {
                selected
            } else {
                last
            }
        }
    }
}

/// An arrow key in the grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridStep {
    Left,
    Right,
    Up,
    Down,
}

/// Where the selection goes after `delta` steps (wrapping) in a list of `len` results.
pub fn move_selection(selected: usize, len: usize, delta: isize) -> usize {
    let Some(last) = len.checked_sub(1) else {
        return 0;
    };
    let selected = selected.min(last);
    let by = delta.unsigned_abs().checked_rem(len).unwrap_or(0);
    let to = if delta >= 0 {
        selected.saturating_add(by)
    } else {
        selected.saturating_add(len).saturating_sub(by)
    };
    to.checked_rem(len).unwrap_or(0)
}

/// What the launcher shows right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    Hidden,
    /// The centred search panel.
    Search,
    /// The full-screen app grid.
    Grid,
}

impl Surface {
    pub fn name(self) -> &'static str {
        match self {
            Surface::Hidden => "hidden",
            Surface::Search => "search",
            Surface::Grid => "grid",
        }
    }

    /// Where a shortcut or a button asks to go: asking for what is shown closes it, asking for
    /// the other surface switches to it.
    pub fn toggled(self, wanted: Surface) -> Surface {
        if self == wanted {
            Surface::Hidden
        } else {
            wanted
        }
    }
}

/// The full-screen grid's category chips, in display order (`04b-launcher-fullscreen.png`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Category {
    All,
    Pinned,
    Development,
    Graphics,
    Internet,
    Office,
    System,
    Groves,
}

impl Category {
    pub const ALL: [Category; 8] = [
        Category::All,
        Category::Pinned,
        Category::Development,
        Category::Graphics,
        Category::Internet,
        Category::Office,
        Category::System,
        Category::Groves,
    ];

    pub fn next(self) -> Category {
        step(&Self::ALL, self, false)
    }

    pub fn previous(self) -> Category {
        step(&Self::ALL, self, true)
    }

    pub fn label(self) -> &'static str {
        match self {
            Category::All => "All",
            Category::Pinned => "Pinned",
            Category::Development => "Development",
            Category::Graphics => "Graphics",
            Category::Internet => "Internet",
            Category::Office => "Office",
            Category::System => "System",
            Category::Groves => "From groves",
        }
    }

    /// The category a desktop file's `Categories=` list puts an app in. The first rule that
    /// matches wins; an app that matches none is only in All. `All`, `Pinned` and `Groves` are
    /// never returned: they come from the user's pins and from where the app lives.
    pub fn of(desktop_categories: &[&str]) -> Option<Category> {
        let has = |names: &[&str]| desktop_categories.iter().any(|c| names.contains(c));
        if has(&["Development", "IDE", "TerminalEmulator"]) {
            Some(Category::Development)
        } else if has(&[
            "Graphics",
            "Photography",
            "2DGraphics",
            "RasterGraphics",
            "VectorGraphics",
        ]) {
            Some(Category::Graphics)
        } else if has(&["Network", "WebBrowser", "Email", "InstantMessaging", "Chat"]) {
            Some(Category::Internet)
        } else if has(&[
            "Office",
            "Calendar",
            "TextEditor",
            "Spreadsheet",
            "WordProcessor",
        ]) {
            Some(Category::Office)
        } else if has(&["System", "Settings", "Monitor", "Utility", "FileManager"]) {
            Some(Category::System)
        } else {
            None
        }
    }
}

/// An app in the grid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GridApp {
    pub key: String,
    pub name: String,
    pub category: Option<Category>,
    pub pinned: bool,
    /// Desktop origin alone is enough for the From groves category.
    pub from_grove: bool,
    /// Only a matching grove from the service can supply a badge.
    pub chip: Option<GroveChip>,
}

/// Whether `needle`'s letters occur in `hay` in order. The grid's name filter; search
/// results are ranked by `alder-command`.
fn is_subsequence(needle: &str, hay: &str) -> bool {
    let mut chars = hay.chars();
    needle.chars().all(|n| chars.any(|h| h == n))
}

/// Apps the grid does not list until a name is typed: nobody starts them from a grid, they open the
/// file that is double-clicked (#1398). Audio Player plays one sound file, and Music is the library;
/// Fonts previews and installs a font file. Both stay installed, keep their file types, and are found
/// by the launcher's search and the grid's own entry. A pinned one is listed.
const OFF_GRID: [&str; 2] = [
    "org.gnome.Decibels.desktop",
    "org.gnome.font-viewer.desktop",
];

/// The apps the grid shows for a category chip and a search box, by name, case-insensitively.
pub fn grid(apps: &[GridApp], category: Category, query: &str) -> Vec<GridApp> {
    let q = query.trim().to_lowercase();
    let mut out: Vec<GridApp> = apps
        .iter()
        .filter(|a| match category {
            Category::All => true,
            Category::Pinned => a.pinned,
            Category::Groves => a.from_grove,
            Category::Development
            | Category::Graphics
            | Category::Internet
            | Category::Office
            | Category::System => a.category == Some(category),
        })
        .filter(|a| !q.is_empty() || a.pinned || !OFF_GRID.contains(&a.key.as_str()))
        .filter(|a| {
            q.is_empty() || {
                let n = a.name.to_lowercase();
                n.contains(&q) || is_subsequence(&q, &n)
            }
        })
        .cloned()
        .collect();
    out.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.key.cmp(&b.key))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AppId;
    use proptest::prelude::*;

    fn app(id: &str) -> Entry {
        Entry::new(Kind::App, &format!("{id}.desktop"), id)
    }

    fn in_the_set(name: &IconName) -> bool {
        let file = format!("{}-symbolic.svg", name.as_str());
        let theme = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../image/rootfs/usr/share/icons/Alder/symbolic"
        );
        std::fs::read_dir(theme)
            .unwrap_or_else(|e| panic!("{theme}: {e}"))
            .any(|d| d.is_ok_and(|d| d.path().join(&file).is_file()))
    }

    #[test]
    fn every_chip_but_all_has_a_glyph_of_the_generated_set() {
        for f in Filter::ALL {
            match f.icon() {
                None => assert_eq!(f, Filter::All),
                Some(name) => assert!(f != Filter::All && in_the_set(&name), "{f:?}: {name:?}"),
            }
        }
    }

    #[test]
    fn every_row_glyph_is_in_the_generated_set() {
        let pages = [
            "kscreen",
            "bluetooth",
            "pulseaudio",
            "networkmanagement",
            "powerdevilprofilesconfig",
            "nightlight",
            "colors",
            "fonts",
            "keyboard",
            "regionandlang",
            "printer_manager",
            "users",
            "access",
            "other",
        ];
        let mut rows: Vec<Entry> = pages
            .iter()
            .map(|p| Entry::new(Kind::Setting, &format!("kcm_{p}.desktop"), p))
            .collect();
        rows.extend(actions());
        for kind in [Kind::Grove, Kind::File, Kind::Calc, Kind::Command] {
            rows.push(Entry::new(kind, "k", "n"));
        }
        let mut folder = Entry::new(Kind::File, "/d", "d");
        folder.trailing = "Folder".into();
        rows.push(folder);
        for e in rows {
            let name = e.glyph().unwrap_or_else(|| panic!("{e:?} has no glyph"));
            assert!(in_the_set(&name), "{e:?}: {name:?}");
        }
    }

    #[test]
    fn a_prefix_makes_one_row_and_other_queries_make_none() {
        let sum = prefixed("= 2*(3+4)").unwrap_or_else(|| panic!("a row"));
        assert_eq!(
            (sum.kind, sum.key.as_str(), sum.detail.as_str()),
            (Kind::Calc, "14", "2*(3+4)")
        );
        let bad = prefixed("=1/0").unwrap_or_else(|| panic!("a row"));
        assert!(bad.key.is_empty() && bad.name == "Cannot divide by zero");
        let cmd = prefixed("  > ls -la ").unwrap_or_else(|| panic!("a row"));
        assert_eq!(
            (cmd.kind, cmd.key.as_str(), cmd.detail.as_str()),
            (Kind::Command, "ls -la", "Run in Terminal")
        );
        assert!(prefixed(">").is_some_and(|e| e.key.is_empty()));
        for none in ["", "rust", "a=b", "1+1"] {
            assert_eq!(prefixed(none), None, "{none}");
        }
    }

    #[test]
    fn the_four_actions_are_found_by_their_other_names() {
        let entries = actions();
        for (query, key) in [
            ("reboot", "restart"),
            ("suspend", "sleep"),
            ("logout", "log-out"),
            ("lock", "lock"),
        ] {
            let hits = search(&entries, query, Filter::All);
            assert_eq!(first(&hits).map(|e| e.key.as_str()), Some(key), "{query}");
        }
        assert!(search(&entries, "", Filter::Apps).is_empty());
        assert_eq!(search(&entries, "", Filter::Actions).len(), 1);
    }

    #[test]
    fn pins_keep_their_order_and_skip_what_is_not_installed() {
        let entries = [app("files"), app("editor"), app("chrome")];
        let h = home(
            &entries,
            &[],
            &[
                AppId::new("chrome"),
                AppId::new("gone"),
                AppId::new("files"),
            ],
        );
        let keys: Vec<&str> = h.pinned.iter().map(|e| e.key.as_str()).collect();
        assert_eq!(keys, ["chrome.desktop", "files.desktop"]);
    }

    #[test]
    fn recent_is_windows_then_the_recent_files_and_not_the_home_scan() {
        let scanned = Entry::new(Kind::File, "/a", "a");
        let file = Entry::new(Kind::File, "/b.md", "b.md");
        let win = Entry::new(Kind::Window, "w", "rust: ~");
        let h = home(&[scanned, win.clone()], std::slice::from_ref(&file), &[]);
        assert_eq!(h.recent, [win, file]);
        // Recents off: only windows.
        assert_eq!(home(&[], &[], &[]).recent, []);
    }

    proptest! {
        // However the arrows are pressed, the selection is always a tile that exists.
        #[test]
        fn the_grid_selection_never_leaves_the_grid(
            len in 0usize..200,
            columns in 0usize..12,
            start in 0usize..300,
            steps in proptest::collection::vec(0u8..4, 0..40),
        ) {
            let mut at = start;
            for s in steps {
                let step = [GridStep::Left, GridStep::Right, GridStep::Up, GridStep::Down][usize::from(s)];
                at = grid_move(at, len, columns, step);
                prop_assert!(len == 0 && at == 0 || at < len);
            }
        }
    }

    #[test]
    fn the_grid_arrows_step_by_tile_and_by_row() {
        // 7 tiles, 3 wide: rows 0-2, 3-5, 6.
        assert_eq!(grid_move(0, 7, 3, GridStep::Right), 1);
        assert_eq!(grid_move(0, 7, 3, GridStep::Left), 0);
        assert_eq!(grid_move(1, 7, 3, GridStep::Down), 4);
        assert_eq!(
            grid_move(4, 7, 3, GridStep::Down),
            6,
            "down from a short row lands on the last"
        );
        assert_eq!(grid_move(6, 7, 3, GridStep::Down), 6);
        assert_eq!(grid_move(4, 7, 3, GridStep::Up), 1);
        assert_eq!(grid_move(1, 7, 3, GridStep::Up), 1);
        assert_eq!(grid_move(5, 0, 3, GridStep::Right), 0);
    }

    #[test]
    fn a_long_name_takes_a_second_line_at_the_evenest_space() {
        assert_eq!(name_lines("System Settings", 12), "System\nSettings");
        assert_eq!(
            name_lines("Disk Usage Analyzer", 12),
            "Disk Usage\nAnalyzer"
        );
        assert_eq!(name_lines("Image Viewer", 12), "Image Viewer");
        assert_eq!(
            name_lines("Einstellungsverwaltung", 12),
            "Einstellungsverwaltung"
        );
    }

    proptest! {
        // Nothing is reworded: putting the break back to a space gives the name; there is at
        // most one break, and none in a name that fits.
        #[test]
        fn name_lines_only_breaks(name in "[a-zé ]{0,40}", chars in 0usize..30) {
            let lines = name_lines(&name, chars);
            prop_assert_eq!(lines.replace('\n', " "), name.clone());
            prop_assert!(lines.matches('\n').count() <= 1);
            let breaks = name.chars().count() > chars && name.contains(' ');
            prop_assert_eq!(lines.contains('\n'), breaks);
        }
    }

    proptest! {
        // However many pins and apps there are, nothing is listed twice and the page stays small.
        #[test]
        fn the_start_page_is_bounded_and_without_repeats(
            ids in proptest::collection::vec("[a-z]{1,4}", 0..30),
            pins in proptest::collection::vec("[a-z]{1,4}", 0..40),
        ) {
            let entries: Vec<Entry> = ids.iter().map(|i| app(i)).collect();
            let pins: Vec<AppId> = pins.iter().map(|p| AppId::new(p)).collect();
            let h = home(&entries, &[], &pins);
            prop_assert!(h.pinned.len() <= HOME_PINNED && h.recent.len() <= HOME_RECENT);
            let mut keys: Vec<&String> = h.pinned.iter().map(|e| &e.key).collect();
            let n = keys.len();
            keys.sort();
            keys.dedup();
            prop_assert_eq!(keys.len(), n);
        }
    }

    #[test]
    fn document_names() {
        use super::document_name as d;
        assert_eq!(
            d("principles.md (~/) - Text Editor", "Text Editor"),
            "principles.md"
        );
        assert_eq!(d("context.md - Text Editor", "Text Editor"), "context.md");
        assert_eq!(d("Inbox (3) - Chrome", "Chrome"), "Inbox");
        assert_eq!(d("Text Editor", "Text Editor"), "Text Editor");
        assert_eq!(d("(1)", "X"), "(1)");
        assert_eq!(d("", "X"), "");
    }

    fn e(kind: Kind, name: &str) -> Entry {
        Entry::new(kind, name, name)
    }

    fn arb_entry() -> impl Strategy<Value = Entry> {
        (
            prop::sample::select(vec![
                Kind::Grove,
                Kind::App,
                Kind::Setting,
                Kind::File,
                Kind::Window,
                Kind::Offer,
            ]),
            "[a-zA-Z ]{1,10}",
            "[a-z0-9]{1,6}",
        )
            .prop_map(|(kind, name, key)| Entry::new(kind, &key, &name))
    }

    #[test]
    fn mockup_text_query() {
        let entries = vec![
            e(Kind::App, "Text Editor"),
            e(Kind::Setting, "Text & Fonts"),
            e(Kind::File, "textures"),
            e(Kind::File, "context.md"),
            e(Kind::Window, "principles.md"),
            e(Kind::App, "Files"),
        ];
        let g = search(&entries, "text", Filter::All);
        let kinds: Vec<_> = g.iter().map(|g| g.kind).collect();
        assert_eq!(kinds, [Kind::App, Kind::Setting, Kind::File]);
        assert_eq!(first(&g).unwrap().name, "Text Editor");
        // textures (prefix) ranks above context.md (substring).
        assert_eq!(g[2].entries[0].name, "textures");
    }

    #[test]
    fn a_groves_name_finds_the_grove_first_and_its_offers_last() {
        let chip = GroveChip {
            name: "rust".into(),
            monogram: 'F',
            dye: alder_view::Dye::Fen,
        };
        let mut grove = e(Kind::Grove, "rust");
        grove.chip = Some(chip.clone());
        let mut offer = e(Kind::Offer, "Open in Terminal");
        offer.keywords = vec!["rust".into()];
        offer.chip = Some(chip);
        let entries = vec![offer, e(Kind::App, "Rustdesk"), grove];
        let kinds: Vec<_> = search(&entries, "rust", Filter::All)
            .iter()
            .map(|g| g.kind)
            .collect();
        assert_eq!(kinds, [Kind::Grove, Kind::App, Kind::Offer]);
        // A query for the job never makes an offer the Enter target while an app matches.
        let by_job = vec![e(Kind::App, "Terminal"), e(Kind::Offer, "Open in Terminal")];
        let g = search(&by_job, "terminal", Filter::All);
        assert_eq!(first(&g).map(|e| e.kind), Some(Kind::App));
        // The Groves chip shows both kinds and nothing else.
        let only = search(&entries, "", Filter::Groves);
        let kinds: Vec<_> = only.iter().map(|g| g.kind).collect();
        assert_eq!(kinds, [Kind::Grove, Kind::Offer]);
    }

    #[test]
    fn at_most_four_per_group_and_eight_when_filtered() {
        let entries: Vec<_> = (0..20).map(|i| e(Kind::App, &format!("App {i}"))).collect();
        assert_eq!(
            search(&entries, "app", Filter::All)[0].entries.len(),
            GROUP_LIMIT
        );
        assert_eq!(
            search(&entries, "app", Filter::Apps)[0].entries.len(),
            FILTERED_LIMIT
        );
        assert!(search(&entries, "app", Filter::Files).is_empty());
    }

    #[test]
    fn keywords_and_detail_find_an_entry() {
        let mut a = e(Kind::App, "Files");
        a.keywords = vec!["nautilus".into()];
        assert!(search(&[a], "nautilus", Filter::All).len() == 1);
    }

    #[test]
    fn tab_visits_every_chip_once_and_wraps() {
        let mut f = Filter::All;
        let mut seen = vec![f];
        for _ in 1..Filter::ALL.len() {
            f = f.tab(true, false);
            seen.push(f);
        }
        assert_eq!(seen, Filter::ALL);
        assert_eq!(f.tab(true, false), Filter::All);
        assert_eq!(Filter::All.tab(true, true), Filter::Actions);
    }

    #[test]
    fn only_visible_filters_are_reachable_in_either_direction() {
        for available in [false, true] {
            let chips = Filter::visible(available);
            assert_eq!(chips.contains(&Filter::Groves), available);
            let mut at = Filter::All;
            for &chip in &chips {
                assert_eq!(at, chip);
                at = chip.tab(available, false);
                assert_eq!(at.tab(available, true), chip);
            }
            assert_eq!(at, Filter::All);
        }
        assert_eq!(Filter::Windows.tab(false, false), Filter::Actions);
        assert_eq!(Filter::Groves.effective(false), Filter::All);
        assert_eq!(Filter::Groves.effective(true), Filter::Groves);
        assert_eq!(Filter::Files.effective(false), Filter::Files);
    }

    #[test]
    fn losing_an_empty_groves_filter_does_not_arm_an_unrelated_app() {
        let waiting = Selection::First.results(&[], &[]);
        let apps = [app("Builder")];
        let (filter, selection) = Filter::Groves.refresh(false, waiting);
        assert_eq!(filter, Filter::All);
        let refreshed = selection.results(&[], &apps);
        assert_eq!(refreshed.index(), None);
        assert_eq!(refreshed.arrow(apps.len(), 1).index(), Some(0));
        // An ordinary pending query still selects its first late result.
        let (_, same) = Filter::All.refresh(false, waiting);
        assert_eq!(same.results(&[], &apps).index(), Some(0));
    }

    #[test]
    fn late_grove_does_not_steal_the_selection_from_a_matching_app() {
        let mut builder = app("Builder");
        builder.detail = "rust".into();
        let query = "rust";
        let results = |entries: &[Entry], filter| {
            search(entries, query, filter)
                .into_iter()
                .flat_map(|g| g.entries)
                .collect::<Vec<_>>()
        };
        let before = results(std::slice::from_ref(&builder), Filter::All);
        let after = results(&[builder, e(Kind::Grove, "rust")], Filter::All);
        let selected = Selection::First
            .results(&[], &before)
            .results(&before, &after);
        assert_eq!(selected.index(), Some(1));
        assert_eq!(after[1].key, "Builder.desktop");
        assert_eq!(selected.results(&after, &before).index(), Some(0));
    }

    #[test]
    fn missing_target_does_not_reassign_enter_even_on_another_refresh() {
        let grove = e(Kind::Grove, "rust");
        let before = [grove];
        let after = [e(Kind::App, "rust")];
        let initial = Selection::First.results(&[], &[]).results(&[], &before);
        assert_eq!(initial.index(), Some(0));
        let lost = initial.results(&before, &after).results(&after, &after);
        assert_eq!(lost.index(), None);
        assert_eq!(lost.arrow(after.len(), 1).index(), Some(0));
        assert_eq!(lost.arrow(3, -1).index(), Some(2));
    }

    proptest! {
        #[test]
        fn refresh_keeps_only_the_same_result_target(
            mut before in prop::collection::vec(arb_entry(), 1..20),
            n in 0usize..20,
            keep in any::<bool>(),
        ) {
            let i = n % before.len();
            let chosen = before[i].clone();
            let same = |e: &Entry| e.kind == chosen.kind && e.key == chosen.key;
            let mut after = before.clone();
            after.reverse();
            if !keep {
                after.retain(|e| !same(e));
            }
            after.insert(0, e(Kind::Action, "extra"));
            before[i].detail = "old state".into();
            let index = Selection::At(i).results(&before, &after).index();
            prop_assert_eq!(index.is_some(), keep);
            if let Some(at) = index {
                prop_assert!(after.get(at).is_some_and(same));
            }
        }
    }

    #[test]
    fn category_chips_cycle() {
        let mut c = Category::All;
        for _ in 0..Category::ALL.len() {
            c = c.next();
        }
        assert_eq!(c, Category::All);
        assert_eq!(Category::All.previous(), Category::Groves);
    }

    #[test]
    fn selection_wraps() {
        assert_eq!(move_selection(0, 3, -1), 2);
        assert_eq!(move_selection(2, 3, 1), 0);
        assert_eq!(move_selection(1, 0, 1), 0);
    }

    #[test]
    fn categories_from_desktop_files() {
        assert_eq!(
            Category::of(&["Development", "IDE"]),
            Some(Category::Development)
        );
        assert_eq!(
            Category::of(&["Network", "WebBrowser"]),
            Some(Category::Internet)
        );
        assert_eq!(Category::of(&["GNOME", "GTK"]), None);
    }

    #[test]
    fn the_same_request_closes_another_switches() {
        use Surface::*;
        assert_eq!(Hidden.toggled(Search), Search);
        assert_eq!(Search.toggled(Search), Hidden);
        assert_eq!(Search.toggled(Grid), Grid);
        assert_eq!(Grid.toggled(Grid), Hidden);
    }

    #[test]
    fn grid_selection_survives_a_badge_and_reorder_but_not_removal() {
        let mut tile = GridApp {
            key: "builder.desktop".into(),
            name: "Builder".into(),
            category: None,
            pinned: false,
            from_grove: true,
            chip: None,
        };
        let before = [tile.clone()];
        let mut host = tile.clone();
        host.key = "host.desktop".into();
        host.from_grove = false;
        tile.chip = Some(GroveChip {
            name: "rust".into(),
            monogram: 'R',
            dye: alder_view::Dye::Fen,
        });
        let after = [host.clone(), tile];
        let selected = Selection::First.tiles(&[], &before).tiles(&before, &after);
        assert_eq!(selected.index(), Some(1));
        let lost = selected.tiles(&after, &[host]);
        assert_eq!(lost.index(), None);
        assert_eq!(lost.grid_arrow(1, 4, GridStep::Right).index(), Some(0));
        assert_eq!(grid(&before, Category::Groves, ""), before);
    }

    #[test]
    fn grid_filters_and_sorts() {
        let app = |n: &str, c, pinned| GridApp {
            key: n.into(),
            name: n.into(),
            category: c,
            pinned,
            from_grove: false,
            chip: None,
        };
        let apps = vec![
            app("Terminal", Some(Category::Development), true),
            app("Calculator", Some(Category::Office), false),
            app("Builder", Some(Category::Development), false),
        ];
        let names = |v: Vec<GridApp>| v.into_iter().map(|a| a.name).collect::<Vec<_>>();
        assert_eq!(
            names(grid(&apps, Category::All, "")),
            ["Builder", "Calculator", "Terminal"]
        );
        assert_eq!(
            names(grid(&apps, Category::Development, "")),
            ["Builder", "Terminal"]
        );
        assert_eq!(names(grid(&apps, Category::Pinned, "")), ["Terminal"]);
        assert_eq!(names(grid(&apps, Category::All, "calc")), ["Calculator"]);
    }

    #[test]
    fn a_file_opener_is_listed_only_when_named_or_pinned() {
        let fonts = |pinned| GridApp {
            key: "org.gnome.font-viewer.desktop".into(),
            name: "Fonts".into(),
            category: None,
            pinned,
            from_grove: false,
            chip: None,
        };
        assert!(grid(&[fonts(false)], Category::All, "").is_empty());
        assert_eq!(grid(&[fonts(false)], Category::All, "font").len(), 1);
        assert_eq!(grid(&[fonts(true)], Category::All, "").len(), 1);
    }

    proptest! {
        #[test]
        fn order_of_entries_does_not_change_results(
            mut entries in prop::collection::vec(arb_entry(), 0..30),
            q in "[a-z]{0,3}",
        ) {
            let a = search(&entries, &q, Filter::All);
            entries.reverse();
            prop_assert_eq!(a, search(&entries, &q, Filter::All));
        }

        #[test]
        fn groups_are_ordered_bounded_and_match(
            entries in prop::collection::vec(arb_entry(), 0..30),
            q in "[a-z]{0,3}",
        ) {
            let g = search(&entries, &q, Filter::All);
            prop_assert!(g.windows(2).all(|w| w[0].kind < w[1].kind));
            for grp in &g {
                prop_assert!(!grp.entries.is_empty() && grp.entries.len() <= GROUP_LIMIT);
                for en in &grp.entries {
                    prop_assert_eq!(en.kind, grp.kind);
                    prop_assert!(alder_command::score(&q, en).is_some());
                }
            }
        }

        #[test]
        fn selection_stays_in_range(sel in 0usize..50, len in 0usize..50, d in -100isize..100) {
            let n = move_selection(sel, len, d);
            prop_assert!(n < len.max(1));
        }
    }
}
