//! Editor's document metadata. Text buffers, IO and clocks belong to the edge. Commands
//! identify the buffer the driver must save or keep, never a snapshot of some other tab.

pub mod fixtures;
mod view;
use alder_fileops::{Path, Stamp};
use alder_view::Chip;
use std::collections::BTreeMap;
use std::num::NonZeroU32;
pub use view::{Language, Strip, Tab, WindowView, language, view};

/// A buffer in one window; not reused after a close.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DocumentId(u64);
/// A particular save or keep request. Late acknowledgements cannot complete another one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RequestId(u64);
/// One-based line and column in the buffer, supplied by the text view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
/// The document's last confirmed identity and disk version, or its stable untitled number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    Untitled(u64),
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
#[derive(Clone, Debug, PartialEq, Eq)]
struct Pending {
    request: RequestId,
    destination: File,
    edited_since: bool,
    reports: DiskReports,
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Document {
    origin: Origin,
    status: SaveState,
    caret: Caret,
    writing: Option<Pending>,
    keeping: Option<RequestId>,
}
/// Ordered tabs and the one current document, or none in an empty window.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    docs: BTreeMap<DocumentId, Document>,
    current: Option<DocumentId>,
    sequence: u64,
    untitled: u64,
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
    SaveFailed(DocumentId, RequestId),
    /// Reports the confirmed file's version (None if deleted), not a pending Save As
    /// destination. The driver must discard late callbacks from a replaced watch.
    ChangedOnDisk(DocumentId, Option<Stamp>),
    Kept(DocumentId, RequestId),
    KeepFailed(DocumentId, RequestId),
}
/// Work for the driver. A keep request leaves the buffer alive until matching acknowledgement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    None,
    ChooseDestination(DocumentId),
    Write {
        id: DocumentId,
        request: RequestId,
        file: File,
        expected: Option<Stamp>,
    },
    Keep(DocumentId, RequestId),
    IdExhausted,
}

impl State {
    /// The current buffer's stable identity.
    pub fn current(&self) -> Option<DocumentId> {
        self.current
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
                origin,
                status: SaveState::Saved,
                caret: Caret::default(),
                writing: None,
                keeping: None,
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
    fn write(&mut self, id: DocumentId, file: File) -> Command {
        let Some(d) = self.docs.get(&id) else {
            return Command::None;
        };
        if d.writing.is_some() || d.keeping.is_some() || d.status == SaveState::Conflicted {
            return Command::None;
        }
        let expected = match &d.origin {
            Origin::File(f, s) => (f.path == file.path).then_some(*s),
            Origin::Untitled(_) => None,
        };
        let Some(request) = self.next().map(RequestId) else {
            return Command::IdExhausted;
        };
        if let Some(d) = self.docs.get_mut(&id) {
            d.status = SaveState::Saving;
            d.writing = Some(Pending {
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
    fn event(&mut self, event: Event) -> Command {
        match event {
            Event::Started => (),
            Event::NewUntitled => {
                let Some(number) = self.untitled.checked_add(1) else {
                    return Command::IdExhausted;
                };
                self.untitled = number;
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
                    let Some(request) = self.next().map(RequestId) else {
                        return Command::IdExhausted;
                    };
                    if let Some(d) = self.docs.get_mut(&id) {
                        d.keeping = Some(request);
                    }
                    return Command::Keep(id, request);
                }
            }
            Event::Kept(id, req) => {
                if self.docs.get(&id).is_some_and(|d| d.keeping == Some(req)) {
                    self.remove(id);
                }
            }
            Event::KeepFailed(id, req) => {
                if let Some(d) = self.docs.get_mut(&id)
                    && d.keeping == Some(req)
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
                    if let Some(p) = d.writing.as_mut() {
                        p.edited_since = true;
                    }
                    if d.status != SaveState::Conflicted {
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
                        Origin::File(f, _) => self.write(id, f.clone()),
                        Origin::Untitled(_) => Command::ChooseDestination(id),
                    };
                }
            }
            Event::SaveAs(id, file) => return self.write(id, file),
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
                        Origin::File(_, base) if p.reports.conflicts_with(base) => {
                            SaveState::Conflicted
                        }
                        Origin::File(..) | Origin::Untitled(_) => SaveState::Edited,
                    };
                }
            }
            Event::ChangedOnDisk(id, disk) => {
                if let Some(d) = self.docs.get_mut(&id)
                    && let Origin::File(_, base) = &d.origin
                {
                    if let Some(p) = &mut d.writing {
                        p.reports.record(disk);
                    } else if !disk.is_some_and(|s| s.matches(base)) {
                        d.status = SaveState::Conflicted;
                    }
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
