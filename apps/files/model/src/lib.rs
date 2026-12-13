//! One Files browser. The edge runs [`Command`]s and sends back [`Event`]s; neither
//! [`step`] nor [`view`] needs a filesystem, clock, or toolkit.

pub mod controls;
pub mod doors;
pub mod fixtures;
pub mod groves;
mod messages;
pub mod project;
mod sidebar;
mod sort;
mod view;

use std::collections::BTreeSet;

use alder_domain::{Timestamp, UtcOffset};
use alder_fileops::{Change, Entry, EntryId, EntryKind, FsError, Name, Path, Stamp, Volume};
pub use messages::{Contents, Secondary, Selection, Status};
pub use sidebar::{Grove, Places};
pub use sort::{Sort, SortField};
pub use view::{BrowserView, EntryView, WindowView, view};

/// A name alone could be replaced between listings. An inode alone could have two names.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct EntryKey {
    /// Name as listed, not a path or a display alias.
    pub name: Name,
    /// Filesystem identity, independent of sort position.
    pub id: EntryId,
}

/// A `Tree::list` entry with any additional facts the caller has about it. An
/// unknown count is not an empty folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// Metadata including the stamp to pass on activation.
    pub entry: Entry,
    /// Direct child count or supplied byte total for a folder, if known.
    pub contents: Option<Contents>,
    /// Whether to draw the star emblem.
    pub starred: bool,
}

impl From<Entry> for Item {
    fn from(entry: Entry) -> Self {
        Self {
            entry,
            contents: None,
            starred: false,
        }
    }
}

impl Item {
    /// The identity used by both selection and activation.
    pub fn key(&self) -> EntryKey {
        EntryKey {
            id: self.entry.stamp.id,
            name: self.entry.name.clone(),
        }
    }
}

/// One successful response, including the time context for its Modified column.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    /// Direct children of the requested path, in any order.
    pub entries: Vec<Item>,
    /// When this snapshot was taken.
    pub now: Timestamp,
    /// Local offset of the viewer.
    pub offset: UtcOffset,
    /// Present only for a confirmed checkout at this listing.
    pub project: Option<project::Project>,
    /// Optional supplied home metadata, never inferred by inspecting folders.
    pub grove_notes: Option<doors::HomeNotes>,
}

impl Listing {
    /// The initial local view hides dot entries and needs no per-child queries.
    pub fn local(entries: Vec<Entry>, now: Timestamp, offset: UtcOffset) -> Self {
        Self {
            entries: entries
                .into_iter()
                .filter(|entry| !entry.name.as_str().starts_with('.'))
                .map(Item::from)
                .collect(),
            now,
            offset,
            project: None,
            grove_notes: None,
        }
    }
}

/// How to present the same ordered listing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ViewMode {
    /// Tiles with secondary labels.
    #[default]
    Grid,
    /// Rows with metadata columns.
    List,
}

/// Unique within this browser, even if two overlapping reads are for the same path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RequestId(u64);

/// Status of the latest listing request.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Load {
    /// No request outstanding.
    #[default]
    Idle,
    /// Waiting for the matching response; an earlier listing may still be visible.
    Loading(RequestId),
    /// The most recent read failed, not an empty folder.
    Failed(FsError),
    /// No unused request id remains; never reuse an outstanding id.
    IdExhausted,
}

/// All history, places and listing state for one browser.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    current: Option<Path>,
    back: Vec<Path>,
    forward: Vec<Path>,
    sequence: u64,
    load: Load,
    listing: Listing,
    selection: BTreeSet<EntryKey>,
    sort: Sort,
    mode: ViewMode,
    places: Places,
}

/// Inputs from the window and its adapters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The scaffold has opened. Does not replace a fixture with a fresh listing.
    Started,
    /// Navigate, or refresh if already here.
    GoTo(Path),
    /// Visit the previous history entry, if any.
    Back,
    /// Undo a Back, if possible.
    Forward,
    /// Visit the parent unless already at the root.
    Up,
    /// Answer to a List command; superseded answers are ignored.
    Listed(RequestId, Result<Listing, FsError>),
    /// A slower status scan must match the completed listing, even on refresh.
    ProjectRead(RequestId, Option<project::Project>),
    /// A Watch notification; only relevant paths cause a refresh.
    Changed(Change),
    /// Reorder the current listing and any subsequent answers.
    SortChanged(Sort),
    /// Switch between grid and list without clearing selection.
    ViewChanged(ViewMode),
    /// Replace the entire selection, including clearing it with an empty vector.
    Select(Vec<EntryKey>),
    /// Enter a listed folder or ask to open a listed file.
    Activate(EntryKey),
    /// Replace only the grove snapshot; None means the port is unavailable.
    GrovesChanged(Option<Vec<Grove>>),
    /// A directory reply carries fresh volume data, not a new Groves list.
    VolumesChanged(Vec<Volume>),
    /// Replace the snapshot of sidebar inputs, including available space.
    PlacesChanged(Places),
}

/// At most one effect for the edge per step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// No effect.
    None,
    /// List through `Tree`, returning `Event::Listed` with this request id.
    List(RequestId, Path),
    /// Open in the default application; the stamp is the one that was displayed.
    Open(Path, Stamp),
}

impl State {
    /// The requested location, including while loading or after failure.
    pub fn current(&self) -> Option<&Path> {
        self.current.as_ref()
    }

    /// Only the matching reply may install an associated watch and volume snapshot.
    pub fn awaiting(&self, id: RequestId) -> bool {
        self.load == Load::Loading(id)
    }

    /// The listing in display order, independent of presentation mode.
    pub fn entries(&self) -> &[Item] {
        &self.listing.entries
    }

    /// Selected entries of the current listing, independent of position.
    pub fn selection(&self) -> &BTreeSet<EntryKey> {
        &self.selection
    }

    /// Translate an entry identity to a position in the current display order.
    pub fn position(&self, key: &EntryKey) -> Option<usize> {
        self.entries()
            .iter()
            .position(|i| i.entry.stamp.id == key.id && i.entry.name == key.name)
    }

    /// A selection-only change need not rebuild the entire view.
    pub fn selection_summary(&self) -> Option<Selection> {
        let selected: Vec<_> = self
            .selection
            .iter()
            .filter_map(|key| self.entries().get(self.position(key)?))
            .collect();
        Selection::new(self, &selected)
    }

    fn reload(&mut self) -> Command {
        let Some(path) = self.current.as_ref() else {
            return Command::None;
        };
        let Some(sequence) = self.sequence.checked_add(1) else {
            self.load = Load::IdExhausted;
            return Command::None;
        };
        self.sequence = sequence;
        let id = RequestId(sequence);
        self.load = Load::Loading(id);
        Command::List(id, path.clone())
    }

    fn visit(&mut self, path: Path) -> Command {
        self.current = Some(path);
        self.selection.clear();
        self.listing = Listing::default();
        self.reload()
    }

    fn go_to(&mut self, path: Path) -> Command {
        if self.current() == Some(&path) {
            return self.reload();
        }
        self.back.extend(self.current.take());
        self.forward.clear();
        self.visit(path)
    }

    fn listed(&mut self, id: RequestId, result: Result<Listing, FsError>) {
        if !self.awaiting(id) {
            return;
        }
        match result {
            Ok(mut listing) => {
                self.sort.apply(&mut listing.entries);
                self.listing = listing;
                self.reconcile_selection();
                self.load = Load::Idle;
            }
            Err(error) => {
                self.selection.clear();
                self.listing = Listing::default();
                self.load = Load::Failed(error);
            }
        }
    }

    fn reconcile_selection(&mut self) {
        if !self.selection.is_empty() {
            self.selection = self
                .entries()
                .iter()
                .map(Item::key)
                .filter(|key| self.selection.contains(key))
                .collect();
        }
    }

    fn activate(&mut self, key: EntryKey) -> Command {
        let Some(path) = self.current() else {
            return Command::None;
        };
        let Some(item) = self.position(&key).and_then(|pos| self.entries().get(pos)) else {
            return Command::None;
        };
        let target = path.join(&key.name);
        match item.entry.kind {
            EntryKind::Folder => self.go_to(target),
            EntryKind::File | EntryKind::Link => Command::Open(target, item.entry.stamp),
        }
    }
}

/// Navigation clears the old listing immediately. A refresh instead keeps the
/// current listing until the newest answer arrives, without adding history.
pub fn step(mut state: State, event: Event) -> (State, Command) {
    let command = match event {
        Event::Started => Command::None,
        Event::GoTo(path) => state.go_to(path),
        Event::Back => state.back.pop().map_or(Command::None, |path| {
            state.forward.extend(state.current.take());
            state.visit(path)
        }),
        Event::Forward => state.forward.pop().map_or(Command::None, |path| {
            state.back.extend(state.current.take());
            state.visit(path)
        }),
        Event::Up => state
            .current()
            .and_then(Path::parent)
            .map_or(Command::None, |path| state.go_to(path)),
        Event::Listed(id, result) => {
            state.listed(id, result);
            Command::None
        }
        Event::ProjectRead(id, project) => {
            if state.sequence == id.0 && state.load == Load::Idle {
                state.listing.project = project;
            }
            Command::None
        }
        Event::Changed(change) => {
            if state.current().is_some_and(|path| change.concerns(path)) {
                state.reload()
            } else {
                Command::None
            }
        }
        Event::SortChanged(sort) => {
            state.sort = sort;
            sort.apply(&mut state.listing.entries);
            Command::None
        }
        Event::ViewChanged(mode) => {
            state.mode = mode;
            Command::None
        }
        Event::Select(keys) => {
            state.selection = keys.into_iter().collect();
            state.reconcile_selection();
            Command::None
        }
        Event::Activate(key) => state.activate(key),
        Event::GrovesChanged(rows) => {
            state.places.groves = rows;
            Command::None
        }
        Event::VolumesChanged(volumes) => {
            state.places.volumes = volumes;
            Command::None
        }
        Event::PlacesChanged(places) => {
            state.places = places;
            Command::None
        }
    };
    (state, command)
}

#[cfg(test)]
mod properties;
#[cfg(test)]
mod tests;
