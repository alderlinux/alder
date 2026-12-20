//! Editor's document metadata. Text buffers, IO and clocks belong to the edge. Commands
//! identify the buffer the driver must save or keep, never a snapshot of some other tab.

pub mod fixtures;
mod grove;
mod outline;
pub mod preview;
pub mod quick_open;
mod symbols;
mod syntax;
mod view;
use alder_fileops::{Path, Stamp};
use alder_view::Chip;
pub use grove::{CodeError, GroveFolder};
pub use outline::{Heading, HeadingLevel, Outline, current_heading, outline};
use std::collections::BTreeMap;
use std::num::{NonZeroU32, NonZeroU64};
pub use symbols::{Symbol, symbols};
pub use view::{Language, Strip, Tab, WindowView, language, view};

/// A buffer in one window; not reused after a close.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DocumentId(u64);
/// A particular save, keep or reload. Late acknowledgements cannot complete another request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RequestId(u64);
/// One-based line and column in the buffer, supplied by the text view.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Caret {
    pub line: NonZeroU32,
    pub column: NonZeroU32,
}
impl Default for Caret {
    fn default() -> Self {
        Self {
            line: NonZeroU32::MIN,
            column: NonZeroU32::MIN,
        }
    }
}
/// The file and its already classified place. Editor never infers grove membership from a name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    pub path: Path,
    pub location: Option<Chip>,
}
/// A window's one-based untitled number, not reused when a tab closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UntitledNumber(NonZeroU64);
impl UntitledNumber {
    fn next(previous: Option<Self>) -> Option<Self> {
        match previous {
            None => Some(Self(NonZeroU64::MIN)),
            Some(n) => n.0.checked_add(1).map(Self),
        }
    }
}
/// The document's last confirmed identity and disk version, or its stable untitled number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    Untitled(UntitledNumber),
    File(File, Stamp),
}
/// What the strip tells the user about the current buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveState {
    Saved,
    Edited,
    Saving,
    Conflicted,
}
/// A write can explain repeated reports of one version, never a deletion or two
/// distinct versions. Keep the most informative stamp, not a log of callbacks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DiskReports {
    Quiet,
    Version(Stamp),
    Diverged,
}
impl DiskReports {
    fn record(&mut self, disk: Option<Stamp>) {
        *self = match (*self, disk) {
            (Self::Diverged, _) | (_, None) => Self::Diverged,
            (Self::Quiet, Some(stamp)) => Self::Version(stamp),
            (Self::Version(old), Some(new)) if !old.matches(&new) => Self::Diverged,
            (Self::Version(old), Some(new)) => Self::Version(Stamp {
                hash: old.hash.or(new.hash),
                ..old
            }),
        };
    }
    fn conflicts_with(self, stamp: &Stamp) -> bool {
        match self {
            Self::Quiet => false,
            Self::Version(disk) => !disk.matches(stamp),
            Self::Diverged => true,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WriteKind {
    Save,
    Overwrite,
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Pending {
    kind: WriteKind,
    request: RequestId,
    destination: File,
    edited_since: bool,
    reports: DiskReports,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AfterKeep {
    Close,
    Reload,
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Document {
    origin: Origin,
    // Latest observation, not the confirmed base. For a file, None means known deleted.
    disk: Option<Stamp>,
    status: SaveState,
    caret: Caret,
    writing: Option<Pending>,
    keeping: Option<(RequestId, AfterKeep)>,
    reloading: Option<RequestId>,
}
impl Document {
    // A listing without a hash must not erase a matching, more precise observation.
    fn observe(&mut self, disk: Option<Stamp>) -> bool {
        match (self.disk, disk) {
            (Some(old), Some(new)) if old.matches(&new) => {
                self.disk = Some(Stamp {
                    hash: old.hash.or(new.hash),
                    ..old
                });
                false
            }
            (None, None) => false,
            (None, Some(_)) | (Some(_), _) => {
                self.disk = disk;
                true
            }
        }
    }
    fn disk_changed(&self) -> bool {
        match &self.origin {
            Origin::File(_, base) => !self.disk.is_some_and(|s| s.matches(base)),
            Origin::Untitled(_) => false,
        }
    }
}
/// Ordered tabs and the one current document, or none in an empty window.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    docs: BTreeMap<DocumentId, Document>,
    current: Option<DocumentId>,
    sequence: u64,
    last_untitled: Option<UntitledNumber>,
}

/// User actions and confirmations, targeted by stable id rather than current tab position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Started,
    NewUntitled,
    Open(File, Stamp),
    Close(DocumentId),
    Select(DocumentId),
    TextChanged(DocumentId),
    Caret(DocumentId, Caret),
    SaveRequested(DocumentId),
    SaveAs(DocumentId, File),
    Saved(DocumentId, RequestId, Stamp),
    /// If the watched file mismatched the write's expectation, report its current
    /// version via `ChangedOnDisk` too. A failed Save As elsewhere isn't that file.
    SaveFailed(DocumentId, RequestId),
    /// Explicit consent to replace the observed version of a conflicted file.
    Overwrite(DocumentId),
    /// Use the disk version, keeping unsaved edits first.
    Reload(DocumentId),
    Reloaded(DocumentId, RequestId, Stamp),
    ReloadFailed(DocumentId, RequestId),
    /// Reports the confirmed file's version (`None` only for confirmed deletion,
    /// never an unknown version), not a pending Save As destination. The driver
    /// must discard late callbacks from a replaced watch.
    ChangedOnDisk(DocumentId, Option<Stamp>),
    Kept(DocumentId, RequestId),
    KeepFailed(DocumentId, RequestId),
}
/// Work for the driver. A keep request leaves the buffer alive until matching acknowledgement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    None,
    ChooseDestination(DocumentId),
    /// Replace only a matching `expected` version. `None` is create-only, never
    /// permission to replace an existing file. Report a mismatch, do not retry blindly.
    Write {
        id: DocumentId,
        request: RequestId,
        file: File,
        expected: Option<Stamp>,
    },
    /// Preserve this revision before acknowledging it. Do not close the buffer yourself.
    Keep(DocumentId, RequestId),
    /// Read the confirmed file off-buffer. Check [`State::is_reloading`] before
    /// installing the result; report a failed read with [`Event::ReloadFailed`].
    Reload(DocumentId, RequestId),
    IdExhausted,
}

impl State {
    /// The open document whose confirmed file is `path`, if any.
    pub fn id_of(&self, path: &Path) -> Option<DocumentId> {
        self.docs
            .iter()
            .find(|(_, d)| matches!(&d.origin, Origin::File(f, _) if &f.path == path))
            .map(|(&id, _)| id)
    }
    /// The current buffer's stable identity.
    pub fn current(&self) -> Option<DocumentId> {
        self.current
    }
    /// The driver must check this and install the text and deliver `Reloaded`
    /// in one turn, without interleaved edits or a synthetic `TextChanged`.
    pub fn is_reloading(&self, id: DocumentId, request: RequestId) -> bool {
        self.docs
            .get(&id)
            .is_some_and(|d| d.reloading == Some(request))
    }
    fn next(&mut self) -> Option<u64> {
        self.sequence = self.sequence.checked_add(1)?;
        Some(self.sequence)
    }
    fn open(&mut self, origin: Origin) -> Command {
        let Some(raw) = self.next() else {
            return Command::IdExhausted;
        };
        let id = DocumentId(raw);
        self.docs.insert(
            id,
            Document {
                disk: match &origin {
                    Origin::File(_, base) => Some(*base),
                    Origin::Untitled(_) => None,
                },
                origin,
                status: SaveState::Saved,
                caret: Caret::default(),
                writing: None,
                keeping: None,
                reloading: None,
            },
        );
        self.current = Some(id);
        Command::None
    }
    fn remove(&mut self, id: DocumentId) {
        self.docs.remove(&id);
        if self.current == Some(id) {
            self.current = self
                .docs
                .range(id..)
                .next()
                .or_else(|| self.docs.last_key_value())
                .map(|(id, _)| *id);
        }
    }
    fn write(&mut self, id: DocumentId, file: File, kind: WriteKind) -> Command {
        let Some(d) = self.docs.get(&id) else {
            return Command::None;
        };
        if d.writing.is_some() || d.keeping.is_some() || d.reloading.is_some() {
            return Command::None;
        }
        let expected = match kind {
            WriteKind::Overwrite if d.status == SaveState::Conflicted => d.disk,
            WriteKind::Overwrite => return Command::None,
            WriteKind::Save if d.status == SaveState::Conflicted || d.disk_changed() => {
                return Command::None;
            }
            WriteKind::Save => match &d.origin {
                Origin::File(f, s) => (f.path == file.path).then_some(*s),
                Origin::Untitled(_) => None,
            },
        };
        let Some(request) = self.next().map(RequestId) else {
            return Command::IdExhausted;
        };
        if let Some(d) = self.docs.get_mut(&id) {
            d.status = SaveState::Saving;
            d.writing = Some(Pending {
                kind,
                request,
                destination: file.clone(),
                edited_since: false,
                reports: DiskReports::Quiet,
            });
        }
        Command::Write {
            id,
            request,
            file,
            expected,
        }
    }
    fn keep(&mut self, id: DocumentId, then: AfterKeep) -> Command {
        let Some(request) = self.next().map(RequestId) else {
            return Command::IdExhausted;
        };
        if let Some(d) = self.docs.get_mut(&id) {
            d.reloading = None;
            d.keeping = Some((request, then));
        }
        Command::Keep(id, request)
    }
    fn reload(&mut self, id: DocumentId) -> Command {
        let Some(request) = self.next().map(RequestId) else {
            return Command::IdExhausted;
        };
        if let Some(d) = self.docs.get_mut(&id) {
            d.reloading = Some(request);
        }
        Command::Reload(id, request)
    }
    fn changed_on_disk(&mut self, id: DocumentId, disk: Option<Stamp>) -> Command {
        let Some(d) = self.docs.get_mut(&id) else {
            return Command::None;
        };
        if !matches!(d.origin, Origin::File(..)) {
            return Command::None;
        }
        let newer = d.observe(disk);
        if let Some(p) = &mut d.writing {
            p.reports.record(disk);
            return Command::None;
        }
        if d.status == SaveState::Saved && !d.disk_changed() {
            d.reloading = None;
            return Command::None;
        }
        if !newer && d.reloading.is_some() {
            return Command::None;
        }
        if newer && matches!(d.keeping, Some((_, AfterKeep::Reload))) {
            // The user's choice was for the previous disk version.
            d.keeping = None;
        }
        if d.reloading.take().is_some() || d.status == SaveState::Saved {
            return self.reload(id);
        }
        if d.disk_changed() {
            d.status = SaveState::Conflicted;
        }
        Command::None
    }
    fn event(&mut self, event: Event) -> Command {
        match event {
            Event::Started => (),
            Event::NewUntitled => {
                let Some(number) = UntitledNumber::next(self.last_untitled) else {
                    return Command::IdExhausted;
                };
                self.last_untitled = Some(number);
                return self.open(Origin::Untitled(number));
            }
            Event::Open(file, stamp) => {
                if let Some((&id, _)) = self
                    .docs
                    .iter()
                    .find(|(_, d)| matches!(&d.origin, Origin::File(f,_) if f.path == file.path))
                {
                    self.current = Some(id);
                } else {
                    return self.open(Origin::File(file, stamp));
                }
            }
            Event::Close(id) => {
                let Some(d) = self.docs.get(&id) else {
                    return Command::None;
                };
                if d.status == SaveState::Saved {
                    self.remove(id);
                } else if d.keeping.is_none() {
                    return self.keep(id, AfterKeep::Close);
                }
            }
            Event::Kept(id, req) => {
                if let Some(d) = self.docs.get_mut(&id)
                    && let Some((_, then)) = d.keeping.take_if(|(r, _)| *r == req)
                {
                    match then {
                        AfterKeep::Close => self.remove(id),
                        AfterKeep::Reload => return self.reload(id),
                    }
                }
            }
            Event::KeepFailed(id, req) => {
                if let Some(d) = self.docs.get_mut(&id)
                    && d.keeping.is_some_and(|(r, _)| r == req)
                {
                    d.keeping = None;
                }
            }
            Event::Select(id) => {
                if self.docs.contains_key(&id) {
                    self.current = Some(id);
                }
            }
            Event::TextChanged(id) => {
                if let Some(d) = self.docs.get_mut(&id) {
                    d.keeping = None;
                    d.reloading = None;
                    if let Some(p) = d.writing.as_mut() {
                        p.edited_since = true;
                        d.status = SaveState::Edited;
                    } else if d.disk_changed() {
                        d.status = SaveState::Conflicted;
                    } else if d.status != SaveState::Conflicted {
                        d.status = SaveState::Edited;
                    }
                }
            }
            Event::Caret(id, pos) => {
                if let Some(d) = self.docs.get_mut(&id) {
                    d.caret = pos;
                }
            }
            Event::SaveRequested(id) => {
                if let Some(d) = self.docs.get(&id) {
                    return match &d.origin {
                        Origin::File(f, _) => self.write(id, f.clone(), WriteKind::Save),
                        Origin::Untitled(_) => Command::ChooseDestination(id),
                    };
                }
            }
            Event::SaveAs(id, file) => return self.write(id, file, WriteKind::Save),
            Event::Overwrite(id) => {
                if let Some(d) = self.docs.get(&id)
                    && let Origin::File(file, _) = &d.origin
                {
                    return self.write(id, file.clone(), WriteKind::Overwrite);
                }
            }
            Event::Saved(id, request, stamp) => {
                if let Some(d) = self.docs.get_mut(&id)
                    && let Some(p) = d.writing.take_if(|p| p.request == request)
                {
                    if let Origin::File(file, _) = &d.origin
                        && file.path == p.destination.path
                        && p.reports.conflicts_with(&stamp)
                    {
                        d.status = SaveState::Conflicted;
                    } else {
                        d.origin = Origin::File(p.destination, stamp);
                        d.disk = Some(stamp);
                        d.status = if p.edited_since {
                            SaveState::Edited
                        } else {
                            SaveState::Saved
                        };
                    }
                }
            }
            Event::SaveFailed(id, request) => {
                if let Some(d) = self.docs.get_mut(&id)
                    && let Some(p) = d.writing.take_if(|p| p.request == request)
                {
                    d.status = match &d.origin {
                        Origin::File(_, base)
                            if p.kind == WriteKind::Overwrite || p.reports.conflicts_with(base) =>
                        {
                            SaveState::Conflicted
                        }
                        Origin::File(..) | Origin::Untitled(_) => SaveState::Edited,
                    };
                }
            }
            Event::ChangedOnDisk(id, disk) => return self.changed_on_disk(id, disk),
            Event::Reload(id) => {
                if let Some(d) = self.docs.get(&id)
                    && d.keeping.is_none()
                    && d.reloading.is_none()
                {
                    if d.status == SaveState::Conflicted {
                        return self.keep(id, AfterKeep::Reload);
                    }
                    if d.status == SaveState::Saved && d.disk_changed() {
                        return self.reload(id);
                    }
                }
            }
            Event::Reloaded(id, request, stamp) => {
                if let Some(d) = self.docs.get_mut(&id)
                    && d.reloading == Some(request)
                    && let Origin::File(_, base) = &mut d.origin
                {
                    d.reloading = None;
                    *base = stamp;
                    d.disk = Some(stamp);
                    d.status = SaveState::Saved;
                }
            }
            Event::ReloadFailed(id, request) => {
                if let Some(d) = self.docs.get_mut(&id)
                    && d.reloading == Some(request)
                {
                    d.reloading = None;
                }
            }
        }
        Command::None
    }
}
/// Apply one event without touching the text buffer, disk or clock.
pub fn step(mut state: State, event: Event) -> (State, Command) {
    let cmd = state.event(event);
    (state, cmd)
}

#[cfg(test)]
mod tests;
