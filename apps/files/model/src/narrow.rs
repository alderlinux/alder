//! Pure state machine and view projections for the narrow layout (`15t-files-narrow`, #830).
//!
//! Below the logical-pixel narrow breakpoint (`app.narrow-breakpoint`, strictly `< 640` px,
//! supplied by `alder-tokens` at the edge), Files presents one page at a time (`Folder`,
//! `Places`, or `Details`) with two-line list rows regardless of the remembered wide-mode
//! [`ViewMode`]. No GTK, no I/O, and no hardcoded breakpoint literal live here.

use alder_fileops::{EntryKind, Name, Path};
use alder_view::{IconName, Label, Lead, ProgressState, Text, ViewError};
use groves_core::location::Location;

use crate::jobs::JobsView;
use crate::{BrowserView, EntryView, Load, Selection, State, Status, TabId, ViewMode};

/// Whether the window is wide (split sidebar + listing) or narrow (one page at a time).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LayoutMode {
    /// Split view at or above the narrow breakpoint (`width >= threshold`).
    #[default]
    Wide,
    /// Single-page view strictly below the narrow breakpoint (`width < threshold`).
    Narrow,
}

impl LayoutMode {
    /// True when the window is in narrow mode.
    #[must_use]
    pub const fn is_narrow(self) -> bool {
        matches!(self, Self::Narrow)
    }

    /// True when the window is in wide mode.
    #[must_use]
    pub const fn is_wide(self) -> bool {
        matches!(self, Self::Wide)
    }

    /// Construct from a boolean such as `NarrowBreakpoint::is_narrow(width)`.
    #[must_use]
    pub const fn from_narrow(narrow: bool) -> Self {
        if narrow { Self::Narrow } else { Self::Wide }
    }

    /// Classify `logical_width` against a strictly exclusive `threshold_px`
    /// (`logical_width < threshold_px` is narrow).
    #[must_use]
    pub const fn for_width(logical_width: u32, threshold_px: u32) -> Self {
        Self::from_narrow(logical_width < threshold_px)
    }
}

/// The single page visible at a time in [`LayoutMode::Narrow`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NarrowPage {
    /// Full-width Places list (sidebar sections and Trash).
    Places,
    /// Current folder (or Trash) with two-line list rows.
    #[default]
    Folder,
    /// Full-width Details page for the current selection or current folder.
    Details,
}

/// Effective listing presentation. Narrow mode always renders two-line rows while the tab's
/// wide-mode [`ViewMode`] (`Grid` or `List`) is preserved for when the window widens again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presentation {
    /// Wide grid of tiles.
    Grid,
    /// Wide multi-column list table.
    List,
    /// Narrow single-column two-line rows (name over metadata).
    NarrowRows,
}

impl Presentation {
    /// Resolve the active presentation from layout mode and the remembered wide-mode choice.
    #[must_use]
    pub const fn for_layout(layout: LayoutMode, wide_mode: ViewMode) -> Self {
        match (layout, wide_mode) {
            (LayoutMode::Narrow, _) => Self::NarrowRows,
            (LayoutMode::Wide, ViewMode::Grid) => Self::Grid,
            (LayoutMode::Wide, ViewMode::List) => Self::List,
        }
    }

    /// Number of columns for keyboard navigation and scroll-anchor math.
    #[must_use]
    pub const fn columns(self, grid_columns: u16) -> u16 {
        match self {
            Self::Grid => {
                if grid_columns == 0 {
                    1
                } else {
                    grid_columns
                }
            }
            Self::List | Self::NarrowRows => 1,
        }
    }
}

/// Narrow-mode page stack. Invariant: `pages` always begins with [`NarrowPage::Folder`],
/// never contains duplicates, and has at most three entries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NarrowStack {
    pages: Vec<NarrowPage>,
}

impl Default for NarrowStack {
    fn default() -> Self {
        Self {
            pages: vec![NarrowPage::Folder],
        }
    }
}

impl NarrowStack {
    pub(crate) fn active(&self) -> NarrowPage {
        self.pages.last().copied().unwrap_or(NarrowPage::Folder)
    }

    pub(crate) fn pages(&self) -> &[NarrowPage] {
        &self.pages
    }

    pub(crate) fn can_pop(&self) -> bool {
        self.pages.len() > 1
    }

    pub(crate) fn navigate(&mut self, page: NarrowPage) {
        if page == NarrowPage::Folder {
            self.reset_to_folder();
            return;
        }
        if self.active() == page {
            return;
        }
        if let Some(pos) = self.pages.iter().position(|existing| *existing == page) {
            self.pages.truncate(pos.saturating_add(1));
        } else {
            if self.pages.is_empty() {
                self.pages.push(NarrowPage::Folder);
            }
            self.pages.push(page);
        }
    }

    pub(crate) fn pop(&mut self) -> bool {
        if self.pages.len() > 1 {
            self.pages.pop();
            true
        } else {
            false
        }
    }

    pub(crate) fn reset_to_folder(&mut self) {
        self.pages.clear();
        self.pages.push(NarrowPage::Folder);
    }
}

/// One ancestor entry in the narrow Folder header's collapsed parent-folder menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParentCrumb {
    /// Index matching the wide path bar's crumb index (`Controls::crumb(index)`).
    pub index: usize,
    /// Display name of the ancestor folder.
    pub title: Text,
    /// Accessible label (`"Go to Home"`).
    pub label: Label,
    /// Destination path.
    pub path: Path,
    /// Optional leading icon (for example `"house"` on Home).
    pub icon: Option<IconName>,
}

/// One tab entry in the narrow menu's tab switcher.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabSwitcherEntry {
    /// Stable tab identity for focus and close.
    pub id: TabId,
    /// Short folder name.
    pub title: Text,
    /// Full path for disambiguation.
    pub path: Path,
    /// Leading place icon or grove monogram.
    pub lead: Lead,
    /// Whether this tab is currently active.
    pub active: bool,
}

/// The single primary action offered at the trailing end of the narrow footer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NarrowPrimaryAction {
    /// Open the active or attention-needing job popover.
    Jobs {
        /// Compact button text (`"Jobs"` or `"Attention"`).
        label: Text,
        /// Whether a running job is waiting for a conflict answer.
        needs_attention: bool,
    },
    /// Open the single selected entry (matches `15t-files-narrow`).
    Open,
    /// Paste clipboard entries into the current folder.
    Paste,
}

/// Narrow footer: compact count or selection summary plus at most one primary action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NarrowFooter {
    /// Compact status or selection text (`"1 selected, 3.1 MB"` or `"3 folders, 3 files"`).
    pub summary: Text,
    /// At most one primary button on the right.
    pub primary: Option<NarrowPrimaryAction>,
}

/// One labelled metadata row on the narrow Details page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetailsFact {
    /// Fact name (`"Where"`, `"Size"`, `"Modified"`, ...).
    pub label: Text,
    /// Fact value.
    pub value: Text,
}

/// Full-width Details page contents for the current selection or current folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetailsView {
    /// Selected entry's name, selection count, or current folder name.
    pub title: Text,
    /// Secondary line beneath the title (kind + size, or folder summary).
    pub subtitle: Text,
    /// Leading icon name.
    pub icon: IconName,
    /// Ordered metadata facts.
    pub facts: Vec<DetailsFact>,
    /// Number of selected entries (`0` means folder details).
    pub selection_count: usize,
    /// Whether the single selected item is a folder (enables `"Open in new tab"`).
    pub selected_is_folder: bool,
}

/// Every surface capability reachable from a narrow page, for programmatic reachability checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NarrowAffordance {
    /// Leading sidebar button that pushes the Places page.
    PlacesButton,
    /// Leading back button (and Escape / edge swipe) returning to the previous page.
    BackButton,
    /// Folder title menu listing ancestor folders.
    ParentCrumbsMenu,
    /// Search button in the header.
    SearchButton,
    /// Details button pushing the Details page.
    DetailsButton,
    /// Main menu containing tabs, navigation, sort, view preference, and file actions.
    MainMenu,
    /// Full-width Places list (places, groves, bookmarks, devices, network, Trash).
    PlacesList,
    /// Two-line folder listing.
    TwoLineRows,
    /// Compact footer with count and one primary action.
    CompactFooter,
    /// Metadata facts and selection/folder actions.
    DetailsBody,
}

/// Complete pure view model for the narrow layout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NarrowView {
    /// Active narrow page.
    pub page: NarrowPage,
    /// Current navigation stack, always starting with [`NarrowPage::Folder`].
    pub stack: Vec<NarrowPage>,
    /// Whether Back / Escape / edge swipe pops a page.
    pub can_go_back: bool,
    /// Preserved wide-mode view choice (`Grid` or `List`), restored when widening.
    pub remembered_wide_mode: ViewMode,
    /// Active presentation (`NarrowRows` while narrow).
    pub presentation: Presentation,
    /// Collapsed header title on the Folder page.
    pub folder_title: Text,
    /// Ancestor crumbs offered in the Folder header's parent-folder menu.
    pub parent_crumbs: Vec<ParentCrumb>,
    /// Open tabs offered in the menu's tab switcher.
    pub tabs: Vec<TabSwitcherEntry>,
    /// Details page data for the current selection or folder.
    pub details: DetailsView,
    /// Compact footer summary and one primary action.
    pub footer: NarrowFooter,
    /// Whether New folder / New document are allowed here.
    pub can_make_here: bool,
    /// Tooltip explaining why creation is disabled, if it is.
    pub make_reason: Option<Text>,
    /// Affordances exposed on the currently visible narrow page.
    pub offers: Vec<NarrowAffordance>,
}

/// What each narrow page exposes.
#[must_use]
pub fn page_offers(page: NarrowPage) -> Vec<NarrowAffordance> {
    match page {
        NarrowPage::Folder => vec![
            NarrowAffordance::PlacesButton,
            NarrowAffordance::ParentCrumbsMenu,
            NarrowAffordance::SearchButton,
            NarrowAffordance::DetailsButton,
            NarrowAffordance::MainMenu,
            NarrowAffordance::TwoLineRows,
            NarrowAffordance::CompactFooter,
        ],
        NarrowPage::Places => vec![
            NarrowAffordance::BackButton,
            NarrowAffordance::SearchButton,
            NarrowAffordance::MainMenu,
            NarrowAffordance::PlacesList,
        ],
        NarrowPage::Details => vec![
            NarrowAffordance::BackButton,
            NarrowAffordance::MainMenu,
            NarrowAffordance::DetailsBody,
        ],
    }
}

/// Second line of a two-line narrow row (`15t-files-narrow`).
///
/// Folders show their item/repository/aggregate count when known (falling back to modified time);
/// files and links show modified time and size separated by ` · `. Any Git mark is appended.
#[must_use]
pub fn row_subtitle(entry: &EntryView) -> Text {
    let mut text = match entry.kind {
        EntryKind::Folder => entry
            .secondary
            .map_or_else(|| entry.modified.to_string(), |s| s.to_string()),
        EntryKind::File | EntryKind::Link => match entry.secondary {
            Some(size) => format!("{} · {size}", entry.modified),
            None => entry.modified.to_string(),
        },
    };
    if let Some(mark) = entry.git {
        text.push_str(" · ");
        text.push_str(&mark.description());
    }
    Text::new(text)
}

/// Ancestor folders shown in the narrow header's parent-folder menu, mirroring the wide path bar.
///
/// # Errors
/// Propagates invalid icon or accessible labels.
pub fn parent_crumbs(view: &BrowserView) -> Result<Vec<ParentCrumb>, ViewError> {
    let segments = view.location.segments();
    let ancestors = std::iter::successors(Some(view.path.clone()), Path::parent);
    let mut paths: Vec<Path> = if segments.is_empty() {
        ancestors.collect()
    } else {
        ancestors.take(segments.len()).collect()
    };
    paths.reverse();
    // Every crumb except the final (current) folder belongs in the parent menu.
    let parent_count = paths.len().saturating_sub(1);
    let mut out = Vec::with_capacity(parent_count);
    for (index, path) in paths.into_iter().take(parent_count).enumerate() {
        let name = segments
            .get(index)
            .map_or_else(|| path.name().map_or("/", Name::as_str), String::as_str);
        let icon = if index == 0 && matches!(view.location, Location::Home { .. }) {
            Some(IconName::new("house")?)
        } else {
            None
        };
        out.push(ParentCrumb {
            index,
            title: Text::new(name),
            label: Label::new(format!("Go to {name}"))?,
            path,
            icon,
        });
    }
    Ok(out)
}

/// Tab switcher entries for the narrow main menu.
#[must_use]
pub fn tab_switcher(view: &BrowserView) -> Vec<TabSwitcherEntry> {
    view.tabs
        .iter()
        .map(|tab| TabSwitcherEntry {
            id: tab.id,
            title: tab.title.clone(),
            path: tab.path.clone(),
            lead: tab.lead.clone(),
            active: tab.id == view.active_tab,
        })
        .collect()
}

/// Compact narrow footer: selection or item count plus at most one primary action.
#[must_use]
pub fn footer(view: &BrowserView, can_paste: bool, jobs: Option<&JobsView>) -> NarrowFooter {
    let summary = match &view.selection {
        Some(Selection::One(_, Some(detail))) => Text::new(format!("1 selected, {detail}")),
        Some(Selection::One(_, None)) => Text::new("1 selected"),
        Some(Selection::Many(n, Some(size))) => Text::new(format!("{n} selected, {size}")),
        Some(Selection::Many(n, None)) => Text::new(format!("{n} selected")),
        None => match view.load {
            Load::Idle => compact_counts(&view.status),
            Load::Loading(_) if !view.entries.is_empty() => compact_counts(&view.status),
            Load::Loading(_) | Load::Failed(_) | Load::IdExhausted => Text::new(""),
        },
    };
    let active_job = jobs.and_then(|j| {
        let ring = j.ring.as_ref()?;
        let attention = matches!(ring.state, ProgressState::Attention(_));
        let busy = attention || j.status.is_some() || !j.rows.is_empty();
        busy.then(|| NarrowPrimaryAction::Jobs {
            label: Text::new(if attention { "Resolve" } else { "Jobs" }),
            needs_attention: attention,
        })
    });
    let primary = if let Some(job_action) = active_job {
        Some(job_action)
    } else if matches!(view.selection, Some(Selection::One(..))) {
        Some(NarrowPrimaryAction::Open)
    } else if can_paste {
        Some(NarrowPrimaryAction::Paste)
    } else {
        None
    };
    NarrowFooter { summary, primary }
}

fn compact_counts(status: &Status) -> Text {
    let mut counts = status.clone();
    counts.space = None;
    Text::new(counts.to_string())
}

/// Build the Details page view for the current selection or, when nothing is selected, the current
/// folder itself.
///
/// # Errors
/// Propagates invalid icon names.
pub fn details(
    state: &State,
    view: &BrowserView,
    bookmarked: bool,
) -> Result<DetailsView, ViewError> {
    let selected: Vec<&EntryView> = view.entries.iter().filter(|e| e.selected).collect();
    let where_text = format_where(&view.path, state.places.home.as_ref());
    match selected.as_slice() {
        [one] => {
            let kind_label = match one.kind {
                EntryKind::Folder => "Folder",
                EntryKind::File => "File",
                EntryKind::Link => "Symbolic link",
            };
            let subtitle = match one.secondary {
                Some(sec) => Text::new(format!("{kind_label} · {sec}")),
                None => Text::new(kind_label),
            };
            let mut facts = vec![
                fact("Where", &where_text),
                fact("Type", kind_label),
                fact("Modified", &one.modified.to_string()),
            ];
            if let Some(sec) = one.secondary {
                let label = if one.kind == EntryKind::Folder {
                    "Contents"
                } else {
                    "Size"
                };
                facts.insert(2, fact(label, &sec.to_string()));
            }
            if let Some(mark) = one.git {
                facts.push(fact("Git", &mark.description()));
            }
            if one.starred {
                facts.push(fact("Starred", "Yes"));
            }
            let icon = IconName::new(if one.kind == EntryKind::Folder {
                "folder"
            } else {
                "file"
            })?;
            Ok(DetailsView {
                title: Text::new(one.key.name.as_str()),
                subtitle,
                icon,
                facts,
                selection_count: 1,
                selected_is_folder: one.kind == EntryKind::Folder,
            })
        }
        many if many.len() > 1 => {
            let mut facts = vec![
                fact("Where", &where_text),
                fact("Items", &many.len().to_string()),
            ];
            if let Some(Selection::Many(_, Some(total))) = &view.selection {
                facts.push(fact("Total size", &total.to_string()));
            }
            Ok(DetailsView {
                title: Text::new(format!("{} items selected", many.len())),
                subtitle: Text::new(where_text),
                icon: IconName::new("folder")?,
                facts,
                selection_count: many.len(),
                selected_is_folder: false,
            })
        }
        _ => {
            let counts = compact_counts(&view.status);
            let mut facts = vec![
                fact("Location", &where_text),
                fact("Contents", counts.as_str()),
            ];
            if let Some((free, total)) = view.status.space {
                facts.push(fact("Available space", &format!("{free} free of {total}")));
            }
            if let Some(alder_view::Chip::Grove { name, .. }) = &view.grove {
                facts.push(fact("Grove", name.as_str()));
            }
            if let Some(project) = &view.project {
                facts.push(fact("Git branch", project.checkout.branch.as_str()));
                if let Some(changes) = &project.checkout.changes {
                    facts.push(fact("Git status", &changes.summary()));
                }
            }
            facts.push(fact("Bookmarked", if bookmarked { "Yes" } else { "No" }));
            Ok(DetailsView {
                title: view.title.clone(),
                subtitle: counts,
                icon: IconName::new("folder")?,
                facts,
                selection_count: 0,
                selected_is_folder: false,
            })
        }
    }
}

fn fact(label: &str, value: &str) -> DetailsFact {
    DetailsFact {
        label: Text::new(label),
        value: Text::new(value),
    }
}

fn format_where(path: &Path, home: Option<&Path>) -> String {
    if let Some(home) = home {
        if path == home {
            return "~".to_owned();
        }
        if path.is_below(home) {
            let rest: Vec<&str> = path
                .names()
                .iter()
                .skip(home.names().len())
                .map(Name::as_str)
                .collect();
            return format!("~/{}", rest.join("/"));
        }
    }
    path.to_string()
}

/// Build the full narrow view model from the current state, browser view, clipboard availability,
/// bookmark status, and optional jobs view.
///
/// # Errors
/// Propagates invalid icon or accessible labels.
pub fn narrow_view(
    state: &State,
    view: &BrowserView,
    can_paste: bool,
    bookmarked: bool,
    jobs: Option<&JobsView>,
) -> Result<NarrowView, ViewError> {
    let page = state.narrow_page();
    Ok(NarrowView {
        page,
        stack: state.narrow_stack().to_vec(),
        can_go_back: state.can_narrow_back(),
        remembered_wide_mode: state.wide_mode(),
        presentation: state.presentation(),
        folder_title: view.title.clone(),
        parent_crumbs: parent_crumbs(view)?,
        tabs: tab_switcher(view),
        details: details(state, view, bookmarked)?,
        footer: footer(view, can_paste, jobs),
        can_make_here: state.can_make_here(),
        make_reason: view.make_reason.clone(),
        offers: page_offers(page),
    })
}
