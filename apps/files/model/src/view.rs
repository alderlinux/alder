use alder_domain::quantity::{DayTimeText, day_and_time};
use alder_fileops::volume_of;
use alder_view::{Chip, EmptyState, IconName, Label, Sidebar, Text, ViewError};
use groves_core::location::{Location, locate};

use crate::{
    EntryKey, EntryKind, Grove, Load, Path, Secondary, Selection, Sort, State, Status, Timestamp,
    ViewMode,
};

/// A scaffold with nothing open, or a browser (including an empty folder).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WindowView {
    /// No path has been requested.
    Empty(EmptyState),
    /// A path has been requested.
    Browser(Box<BrowserView>),
}

/// Everything needed to present the current browser.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowserView {
    /// Open locations, in creation order.
    pub tabs: Vec<crate::TabView>,
    /// Focused location, even for duplicate paths.
    pub active_tab: crate::TabId,
    /// Current location for the path field.
    pub path: Path,
    /// Short location name, including Home.
    pub title: Text,
    /// Whether Back has a destination.
    pub can_go_back: bool,
    /// Whether Forward has a destination.
    pub can_go_forward: bool,
    /// Whether there is a parent folder.
    pub can_go_up: bool,
    /// Validated Places rows and selection.
    pub sidebar: Sidebar,
    /// Shared classification for every path, independent of port availability.
    pub location: Location,
    /// The chip of a confirmed grove, at its home and in its descendants.
    pub grove: Option<Chip>,
    /// Only available at the confirmed home of a listed grove.
    pub grove_home: Option<crate::doors::Doors>,
    /// Supplied grove facts, if any.
    pub grove_notes: Option<crate::doors::HomeNotes>,
    /// Which wide-mode presentation preference is remembered (`Grid` or `List`).
    pub mode: ViewMode,
    /// Whether the window is wide or narrow.
    pub layout: crate::LayoutMode,
    /// Active narrow page (`Folder` when wide).
    pub narrow_page: crate::NarrowPage,
    /// Effective presentation (`NarrowRows` while narrow, else `Grid` or `List`).
    pub presentation: crate::Presentation,
    /// Active column, direction and grouping.
    pub sort: Sort,
    /// Outstanding request or failure, if any.
    pub load: Load,
    /// Grid tiles or list rows in display order.
    pub entries: Vec<EntryView>,
    /// The checkout at this folder and its shared handoffs.
    pub project: Option<crate::project::Project>,
    /// The time of the listing, used for commit age.
    pub now: Timestamp,
    /// Folder summary and volume space.
    pub status: Status,
    /// Right-hand summary, absent without a selection.
    pub selection: Option<Selection>,
    /// What replaces an empty listing: the empty folder, or "only hidden files".
    pub empty: Option<EmptyState>,
    /// Why New folder and New document are disabled here, if they are.
    pub make_reason: Option<Text>,
}

impl BrowserView {
    /// No answer yet, or a failed read, is not an empty directory.
    pub fn status_line(&self) -> Option<String> {
        if let Some(changes) = self
            .project
            .as_ref()
            .and_then(|p| p.checkout.changes.as_ref())
        {
            let mut counts = self.status.clone();
            counts.space = None;
            return Some(format!("{counts} · {}", changes.summary()));
        }
        if let Some(notes) = &self.grove_notes {
            let mut counts = self.status.clone();
            counts.space = None;
            return Some(format!(
                "{counts} · {} in this grove",
                crate::messages::bytes(notes.used)
            ));
        }
        match self.load {
            Load::Idle => Some(self.status.to_string()),
            Load::Loading(_) if !self.entries.is_empty() => Some(self.status.to_string()),
            Load::Loading(_) | Load::Failed(_) | Load::IdExhausted => None,
        }
    }
}

/// Grid and list share ordering and identity, including across a mode change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntryView {
    /// Identity and original spelling for navigation and selection.
    pub key: EntryKey,
    /// Accessible name, even for whitespace-only file names.
    pub label: Label,
    /// Folder, file or symbolic link.
    pub kind: EntryKind,
    /// Tile detail, absent when a folder count is unknown.
    pub secondary: Option<Secondary>,
    /// Modified column in the viewer’s time zone.
    pub modified: DayTimeText,
    /// A direct change or an aggregate for a folder.
    pub git: Option<crate::project::Mark>,
    /// Whether to draw selection.
    pub selected: bool,
    /// Whether to draw the star emblem.
    pub starred: bool,
}

/// Describe the browser without performing a listing.
///
/// # Errors
/// Propagates invalid labels, icons, or inconsistent sidebar ids.
pub fn view(state: &State) -> Result<WindowView, ViewError> {
    let Some(path) = state.current() else {
        return Ok(WindowView::Empty(EmptyState {
            icon: IconName::new("folder")?,
            title: Text::new("No folder open"),
            body: None,
            actions: Vec::new(),
        }));
    };
    let mut entries = Vec::new();
    let mut selected = Vec::new();
    for item in state.entries() {
        let key = item.key();
        let is_selected = state.selection.contains(&key);
        if is_selected {
            selected.push(item);
        }
        let git = state
            .listing
            .project
            .as_ref()
            .and_then(|p| p.checkout.changes.as_ref())
            .and_then(|changes| changes.marks.get(&key.name))
            .copied();
        let label = if let Some(mark) = git {
            Label::new(format!("{}, {}", key.name, mark.description()))?
        } else if key.name.as_str().trim().is_empty() {
            Label::new(format!("“{}”", key.name))?
        } else {
            Label::new(key.name.as_str())?
        };
        entries.push(EntryView {
            key,
            label,
            kind: item.entry.kind,
            secondary: state.secondary(item),
            modified: day_and_time(
                state.listing.now,
                Timestamp::from_millis(item.entry.mtime.millis()),
                state.listing.offset,
            ),
            git,
            selected: is_selected,
            starred: item.starred,
        });
    }
    let places = &state.places;
    let location = places.home.as_ref().map_or(Location::System, |home| {
        locate(
            std::path::Path::new(&path.to_string()),
            &crate::groves::roots(home),
        )
    });
    let active = state.active_grove();
    let grove_home = state.doors(None);
    // Free space is the one of the filesystem that really holds the folder.
    let held = state.listing.real.as_ref().unwrap_or(path);
    let volume = volume_of(&places.volumes, held);
    Ok(WindowView::Browser(Box::new(BrowserView {
        path: path.clone(),
        title: state.title(path),
        tabs: state.tab_views()?,
        active_tab: state.active_tab(),
        can_go_back: !state.tab.back.is_empty(),
        can_go_forward: !state.tab.forward.is_empty(),
        can_go_up: !path.is_root(),
        sidebar: places.sidebar(path, active.map(|g| &g.info.name), &state.mounts)?,
        location,
        grove: active.map(Grove::chip),
        grove_notes: grove_home.as_ref().and(state.listing.grove_notes.clone()),
        grove_home,
        mode: state.tab.mode,
        layout: state.layout(),
        narrow_page: state.narrow_page(),
        presentation: state.presentation(),
        sort: state.tab.sort,
        load: state.load.clone(),
        entries,
        project: state.listing.project.clone(),
        now: state.listing.now,
        status: Status::new(state.entries(), volume),
        selection: Selection::new(state, &selected),
        empty: state.empty_folder()?,
        make_reason: state.make_reason().map(Text::new),
    })))
}
