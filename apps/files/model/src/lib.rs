//! One Files browser. The edge runs [`Command`]s and sends back [`Event`]s; neither
//! [`step`] nor [`view`] needs a filesystem, clock, or toolkit.

pub mod art;
pub mod bookmarks;
pub mod controls;
pub mod devices;
pub mod doors;
mod empty;
pub mod fixtures;
pub mod groves;
pub mod jobs;
mod messages;
pub mod narrow;
pub mod project;
pub mod show;
mod sidebar;
mod sort;
mod tabs;
pub mod trash;
mod view;

use std::collections::{BTreeMap, BTreeSet};

use alder_domain::{Timestamp, UtcOffset};
use alder_fileops::{
    Change, Device, DeviceEvent, DeviceId, Entry, EntryId, EntryKind, FsError, Name, Path, Stamp,
    Volume,
};
pub use devices::{Click, Notice};
pub use messages::{Contents, Secondary, Selection, Status};
pub use narrow::{LayoutMode, NarrowPage, Presentation};
pub use sidebar::{Grove, Places};
pub use sort::{Sort, SortField};
pub use tabs::{ScrollAnchor, TabId, TabView};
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
    /// How many entries the folder has that are not in `entries` because hidden files are not
    /// shown: an empty listing with some is not an empty folder.
    pub hidden: usize,
    /// The folder with its symbolic links resolved, when that differs from the requested path
    /// (`/home` is `/var/home` on an ostree system). The free-space figure is the one of the
    /// volume holding *this* path; the requested one would match `/`.
    pub real: Option<Path>,
}

impl Listing {
    /// The initial local view hides dot entries and needs no per-child queries.
    pub fn local(entries: Vec<Entry>, now: Timestamp, offset: UtcOffset) -> Self {
        let total = entries.len();
        let entries: Vec<Item> = entries
            .into_iter()
            .filter(|entry| !entry.name.as_str().starts_with('.'))
            .map(Item::from)
            .collect();
        Self {
            hidden: total.saturating_sub(entries.len()),
            entries,
            now,
            offset,
            project: None,
            grove_notes: None,
            real: None,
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

/// One window: independent tab histories and a single foreground listing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    tab: tabs::Tab,
    parked: BTreeMap<TabId, tabs::Tab>,
    last_tab: TabId,
    closed: bool,
    sequence: u64,
    load: Load,
    listing: Listing,
    selection: BTreeSet<EntryKey>,
    places: Places,
    /// Folders where making something was refused for want of permission (#789), until
    /// `Tree` can say so beforehand (#781).
    refused: BTreeSet<Path>,
    /// Where each device this window has seen mounted is, until it has left (#790).
    mounts: BTreeMap<DeviceId, Path>,
    /// The device clicked, to open once it is mounted.
    opening: Option<DeviceId>,
    notice: Option<Notice>,
    layout: narrow::LayoutMode,
    narrow: narrow::NarrowStack,
}

/// Inputs from the window and its adapters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The scaffold has opened. Does not replace a fixture with a fresh listing.
    Started,
    /// Open a new independent history at this location.
    NewTab(Path),
    /// The door: one tab per folder, with the named items selected and scrolled to. Never
    /// activates an item. The first folder is shown; the others wait as background tabs.
    Door(alder_apps::door::FilesDoor),
    /// Focus a specific live tab, never a slot.
    FocusTab(TabId),
    /// Closing the last tab closes the window.
    CloseTab(TabId),
    /// Remember the visible entry before parking or refreshing this listing.
    Scrolled(Option<ScrollAnchor>),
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
    Changed(RequestId, Change),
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
    /// The bookmarks file was read again, after a change by Files or by another program.
    BookmarksChanged(Vec<bookmarks::Bookmark>),
    /// Replace the snapshot of sidebar inputs, including available space.
    PlacesChanged(Places),
    /// Every device, as the port lists them.
    DevicesListed(Vec<Device>),
    /// One event of the port: a device plugged in, changed or pulled out.
    Device(DeviceEvent),
    /// A device's row was clicked.
    DeviceClicked(DeviceId),
    /// The mount asked for by [`Command::Mount`] failed.
    MountFailed(DeviceId, FsError),
    /// The eject of the device with this label succeeded.
    Ejected(Name),
    /// The port refused to add anything to this folder: it is read only for us.
    WriteRefused(Path),
    /// The window crossed the narrow-layout breakpoint (`width < threshold` vs `>= threshold`).
    LayoutChanged(narrow::LayoutMode),
    /// Navigate to a specific page while in narrow mode (`Places`, `Folder`, or `Details`).
    NarrowNavigate(narrow::NarrowPage),
    /// Pop the top narrow page (Back button, Escape, or edge swipe).
    NarrowBack,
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
    /// Mount through `Devices`, answering a failure with [`Event::MountFailed`].
    Mount(DeviceId),
    /// A background tab closed without changing the current listing.
    Redraw,
    /// No browser remains.
    CloseWindow,
}

impl State {
    /// The bookmarks the sidebar shows, in file order.
    #[must_use]
    pub fn bookmarks(&self) -> &[bookmarks::Bookmark] {
        &self.places.bookmarks
    }

    /// The requested location, including while loading or after failure.
    pub fn current(&self) -> Option<&Path> {
        self.tab.current.as_ref()
    }

    /// Whether the window is currently in wide or narrow layout mode.
    #[must_use]
    pub fn layout(&self) -> narrow::LayoutMode {
        self.layout
    }

    /// The single narrow page currently active (`Folder` when in wide mode).
    #[must_use]
    pub fn narrow_page(&self) -> narrow::NarrowPage {
        self.narrow.active()
    }

    /// The full narrow navigation stack, always starting with [`NarrowPage::Folder`].
    #[must_use]
    pub fn narrow_stack(&self) -> &[narrow::NarrowPage] {
        self.narrow.pages()
    }

    /// Whether a narrow Back / Escape / edge-swipe action has a page to pop.
    #[must_use]
    pub fn can_narrow_back(&self) -> bool {
        self.layout.is_narrow() && self.narrow.can_pop()
    }

    /// The remembered wide-mode view preference (`Grid` or `List`), preserved across narrow mode.
    #[must_use]
    pub fn wide_mode(&self) -> ViewMode {
        self.tab.mode
    }

    /// Effective presentation: wide mode uses `wide_mode()`, narrow mode always uses two-line rows.
    #[must_use]
    pub fn presentation(&self) -> narrow::Presentation {
        narrow::Presentation::for_layout(self.layout, self.tab.mode)
    }

    /// Whether New folder and New document are on offer here: until a refusal says otherwise.
    pub fn can_make_here(&self) -> bool {
        self.current().is_some_and(|here| {
            !self.refused.contains(here) && !devices::read_only(&self.places.devices, here)
        })
    }

    /// Why they are not, as the tooltip of the disabled commands.
    pub fn make_reason(&self) -> Option<&'static str> {
        (!self.can_make_here())
            .then_some("This folder is read only, so nothing can be added to it.")
    }

    /// Whether a typed name is fine for an item of this folder, or why not in one sentence.
    /// `own` is the name the item has now. Checked as it is typed; Enter does nothing while this
    /// says something.
    pub fn name_refusal(&self, typed: &str, own: Option<&Name>) -> Option<jobs::RenameRefusal> {
        let taken: BTreeSet<Name> = self
            .entries()
            .iter()
            .map(|i| i.entry.name.clone())
            .collect();
        jobs::refusal(typed, own, &taken)
    }

    /// The names in the folder shown, for what is made next.
    pub fn names(&self) -> BTreeSet<Name> {
        self.entries()
            .iter()
            .map(|i| i.entry.name.clone())
            .collect()
    }

    /// Window-wide generation, including across same-path tab switches.
    pub fn request(&self) -> RequestId {
        RequestId(self.sequence)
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
        let Some(path) = self.tab.current.as_ref() else {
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
        self.tab.current = Some(path);
        self.tab.restore.clear();
        self.tab.anchor = None;
        self.tab.project = false;
        self.tab.reveal.clear();
        self.selection.clear();
        self.listing = Listing::default();
        self.reload()
    }

    fn go_to(&mut self, path: Path) -> Command {
        if self.current() == Some(&path) {
            return self.reload();
        }
        self.tab.back.extend(self.tab.current.take());
        self.tab.forward.clear();
        self.visit(path)
    }

    fn listed(&mut self, id: RequestId, result: Result<Listing, FsError>) {
        if !self.awaiting(id) {
            return;
        }
        match result {
            Ok(mut listing) => {
                self.tab.sort.apply(&mut listing.entries);
                self.tab.project = listing.project.is_some();
                self.listing = listing;
                self.selection.append(&mut self.tab.restore);
                self.reconcile_selection();
                self.reveal();
                if self
                    .tab
                    .anchor
                    .as_ref()
                    .is_some_and(|a| self.position(&a.entry).is_none())
                {
                    self.tab.anchor = None;
                }
                self.load = Load::Idle;
            }
            Err(error) => {
                self.tab.restore.clear();
                self.tab.reveal.clear();
                self.tab.anchor = None;
                self.tab.project = false;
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
    if state.closed {
        return (state, Command::None);
    }
    // Going somewhere else gives up on opening the drive still being mounted.
    if matches!(
        event,
        Event::GoTo(_)
            | Event::Back
            | Event::Forward
            | Event::Up
            | Event::NewTab(_)
            | Event::Door(_)
            | Event::FocusTab(_)
    ) {
        state.opening = None;
    }
    // Navigating to a folder, tab, or device returns narrow mode to the Folder page.
    if matches!(
        event,
        Event::GoTo(_)
            | Event::Back
            | Event::Forward
            | Event::Up
            | Event::NewTab(_)
            | Event::Door(_)
            | Event::FocusTab(_)
            | Event::DeviceClicked(_)
    ) {
        state.narrow.reset_to_folder();
    }
    let command = match event {
        Event::NewTab(path) => state.new_tab(path),
        Event::Door(door) => state.open_door(&door),
        Event::FocusTab(id) => state.focus_tab(id),
        Event::CloseTab(id) => state.close_tab(id),
        Event::Scrolled(anchor) => {
            if !state.entries().is_empty() {
                state.tab.anchor = anchor.filter(|a| state.position(&a.entry).is_some());
            }
            Command::None
        }
        Event::Started => Command::None,
        Event::GoTo(path) => state.go_to(path),
        Event::Back => state.tab.back.pop().map_or(Command::None, |path| {
            state.tab.forward.extend(state.tab.current.take());
            state.visit(path)
        }),
        Event::Forward => state.tab.forward.pop().map_or(Command::None, |path| {
            state.tab.back.extend(state.tab.current.take());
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
            if state.request() == id && state.load == Load::Idle {
                state.tab.project = project.is_some();
                state.listing.project = project;
            }
            Command::None
        }
        Event::Changed(id, change) => {
            if state.request() == id
                && state.load == Load::Idle
                && state.current().is_some_and(|path| change.concerns(path))
            {
                state.reload()
            } else {
                Command::None
            }
        }
        Event::SortChanged(sort) => {
            state.tab.sort = sort;
            sort.apply(&mut state.listing.entries);
            Command::None
        }
        Event::ViewChanged(mode) => {
            state.tab.mode = mode;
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
        Event::BookmarksChanged(list) => {
            state.places.bookmarks = list;
            Command::None
        }
        Event::PlacesChanged(places) => {
            state.mounts = devices::mounts(&places.devices);
            state.places = places;
            Command::None
        }
        Event::DevicesListed(list) => state.devices_changed(list),
        Event::Device(event) => {
            let mut list = state.places.devices.clone();
            devices::apply(&mut list, event);
            state.devices_changed(list)
        }
        Event::DeviceClicked(id) => state.device_clicked(id),
        Event::MountFailed(id, error) => state.mount_failed(id, &error),
        Event::Ejected(label) => state.ejected(&label),
        Event::WriteRefused(path) => {
            state.refused.insert(path);
            Command::Redraw
        }
        Event::LayoutChanged(mode) => {
            if state.layout != mode {
                state.layout = mode;
                if mode.is_wide() {
                    state.narrow.reset_to_folder();
                }
            }
            Command::None
        }
        Event::NarrowNavigate(page) => {
            if state.layout.is_narrow() {
                state.narrow.navigate(page);
            }
            Command::None
        }
        Event::NarrowBack => {
            if state.layout.is_narrow() {
                state.narrow.pop();
            }
            Command::None
        }
    };
    (state, command)
}

#[cfg(test)]
mod create_tests;
#[cfg(test)]
mod devices_tests;
#[cfg(test)]
mod jobs_tests;
#[cfg(test)]
mod narrow_tests;
#[cfg(test)]
mod properties;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod trash_tests;
