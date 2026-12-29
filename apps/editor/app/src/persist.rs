//! Saving as you type, drafts and the session: the driver's side of `alder_editor_model`'s
//! commands. Nothing here touches GTK, so all of it runs on `MemFs` and on real files.
//!
//! The model decides what is written and when a draft may go; this executes it. The buffer's
//! text crosses as a value, through the `text` closure.

use crate::files::{self, Decoded, Eol};
use alder_editor_model::{
    self as model, Command, DocumentId, Event, Origin, Restore, SaveState, State, UntitledNumber,
    WindowView,
    autosave::Timers,
    drafts::{Draft, DraftId, LineEnding, Loaded, Reason, Session, SessionTab, Store},
    failed::{self, Why},
    settings::Settings,
};
use alder_fileops::{EntryId, FsError, Mtime, Path, Size, Stamp, Tree};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    io::Read,
};

/// How often a document whose save failed is tried again, edit or no edit.
pub const RETRY_MS: u64 = 3_000;

/// A save that failed and is still owed to the file.
#[derive(Clone, Debug)]
pub struct Failure {
    pub why: Why,
    retry_at: u64,
}

/// What the driver remembers about a document that the model does not.
#[derive(Clone, Debug, Default)]
pub struct Meta {
    pub eol: Eol,
    /// Not valid UTF-8: shown, never edited, never saved.
    pub read_only: bool,
    /// The file the document's last confirmed save or open is at.
    pub path: Option<Path>,
    /// The file's bytes as last loaded or saved, and what they were.
    base: Option<(Vec<u8>, Loaded)>,
    /// The draft folder this document has on disk.
    draft: Option<DraftId>,
    /// Why the last write of the file failed. The model says whether that still counts.
    pub failure: Option<Failure>,
    /// The last attempt to keep a draft failed.
    draft_failed: bool,
}

/// Monotonic milliseconds for the timers, and milliseconds since the epoch for `changed`.
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    pub now: u64,
    pub wall: u64,
}

/// What [`Persist::perform`] leaves for the window.
#[derive(Debug, Default)]
pub struct Outcome {
    pub messages: Vec<String>,
    /// `ChooseDestination` and `Reload`, which need the window.
    pub rest: Vec<Command>,
    /// Documents whose file is now this: watch it.
    pub saved: Vec<(DocumentId, Path)>,
    /// Documents whose file could not be written: its watch is gone with the place.
    pub lost: Vec<DocumentId>,
}

/// What came back at start.
#[derive(Debug, Default)]
pub struct Restored {
    pub state: State,
    pub texts: BTreeMap<DocumentId, String>,
    pub messages: Vec<String>,
    /// Documents left for a newer Editor.
    pub newer: usize,
}

#[derive(Default)]
pub struct Persist {
    /// `None` keeps nothing (a fixture window, or no state folder).
    store: Option<Store>,
    pub docs: BTreeMap<DocumentId, Meta>,
    timers: Timers,
    /// Changed documents whose text is neither in its file nor in a draft.
    unkept: BTreeSet<DocumentId>,
    session: Option<Session>,
    drafts_failing: bool,
    /// A fixture window: nothing happens on its own.
    still: bool,
}

/// The state folder, private, with links resolved: `/home` is a link on an installed system.
pub fn state_root(state_home: &std::path::Path) -> Result<Path, String> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let dir = state_home.join("alder/editor");
    let failed = |e: std::io::Error| format!("{}: {e}", dir.display());
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)
        .map_err(failed)?;
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).map_err(failed)?;
    files::real_path(&dir)
}

fn random_id() -> Result<DraftId, FsError> {
    let mut bytes = [0; 16];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|_no_urandom| FsError::Io)?;
    Ok(DraftId::new(u128::from_le_bytes(bytes)))
}

fn sha256(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

fn loaded(bytes: &[u8], stamp: &Stamp) -> Loaded {
    Loaded {
        size: stamp.size.bytes(),
        mtime: stamp.mtime.millis(),
        sha256: sha256(bytes),
    }
}

fn ending(eol: Eol) -> LineEnding {
    match eol {
        Eol::Lf => LineEnding::Lf,
        Eol::Crlf => LineEnding::Crlf,
        Eol::Verbatim => LineEnding::Mixed,
    }
}

fn eol(ending: LineEnding) -> Eol {
    match ending {
        LineEnding::Lf => Eol::Lf,
        LineEnding::Crlf => Eol::Crlf,
        LineEnding::Mixed => Eol::Verbatim,
    }
}

/// The folder `path` is in is not there.
fn place_is_away<T: Tree>(tree: &T, path: &Path) -> bool {
    path.parent()
        .is_some_and(|folder| matches!(tree.stat(&folder), Err(FsError::NotFound(_))))
}

fn status(state: &State, id: DocumentId) -> Option<SaveState> {
    match model::view(state) {
        Ok(WindowView::Documents { tabs, .. }) => {
            tabs.iter().find(|t| t.id == id).map(|t| t.status)
        }
        _ => None,
    }
}

impl Outcome {
    fn merge(&mut self, more: Outcome) {
        self.messages.extend(more.messages);
        self.rest.extend(more.rest);
        self.saved.extend(more.saved);
        self.lost.extend(more.lost);
    }
}

impl Persist {
    pub fn new(store: Option<Store>) -> Self {
        Self {
            store,
            ..Self::default()
        }
    }

    /// For a fixture window: its files are not real, so no timer writes them.
    pub fn still() -> Self {
        Self {
            still: true,
            ..Self::default()
        }
    }

    /// Runs one event and every write, draft and removal it asks for, in one turn.
    pub fn perform<T: Tree>(
        &mut self,
        tree: &mut T,
        state: State,
        event: Event,
        text: &dyn Fn(DocumentId) -> Option<String>,
        clock: Clock,
    ) -> (State, Outcome) {
        let mut state = state;
        let mut out = Outcome::default();
        let mut queue = VecDeque::from([event]);
        while let Some(event) = queue.pop_front() {
            let target = match &event {
                Event::SaveRequested(id) | Event::SaveAs(id, _) | Event::Overwrite(id) => Some(*id),
                _ => None,
            };
            if let Some(id) = target {
                if self.docs.get(&id).is_some_and(|m| m.read_only) {
                    out.messages
                        .push("This file is read-only: it is not valid UTF-8.".to_owned());
                    continue;
                }
                // Saving what is already on disk would only touch the file.
                if matches!(event, Event::SaveRequested(_))
                    && status(&state, id) == Some(SaveState::Saved)
                {
                    continue;
                }
            }
            if let Event::TextChanged(id) = &event
                && status(&state, *id).is_some()
            {
                self.timers.changed(*id, clock.now);
                self.unkept.insert(*id);
            }
            let asked_to_save = matches!(event, Event::SaveRequested(_));
            let (next, command) = model::step(state, event);
            state = next;
            match command {
                Command::None => {
                    if asked_to_save
                        && let Some(id) = target
                        && status(&state, id) == Some(SaveState::Conflicted)
                    {
                        out.messages
                            .push("Not saved: the file changed on disk.".to_owned());
                    }
                }
                Command::Write {
                    id,
                    request,
                    file,
                    expected,
                } => {
                    let Some(text) = text(id) else {
                        queue.push_back(Event::SaveFailed(id, request));
                        continue;
                    };
                    let meta = self.docs.get(&id).cloned().unwrap_or_default();
                    let bytes = files::encode(&text, meta.eol);
                    let mut wrote = files::write(tree, &file.path, &bytes, expected.as_ref());
                    // A file that is missing with its folder was not deleted: the place is
                    // away, and there is nothing to conflict with.
                    if wrote == files::Wrote::Deleted
                        && let Some(folder) = file.path.parent()
                        && place_is_away(tree, &file.path)
                    {
                        wrote = files::Wrote::Failed(FsError::NotFound(folder));
                    }
                    if let files::Wrote::Saved(stamp) = &wrote {
                        let meta = self.docs.entry(id).or_default();
                        meta.base = Some((bytes.clone(), loaded(&bytes, stamp)));
                        meta.path = Some(file.path.clone());
                        meta.failure = None;
                        out.saved.push((id, file.path.clone()));
                    }
                    let at_origin = meta.path.as_ref() == Some(&file.path);
                    if let files::Wrote::Failed(error) = &wrote
                        && at_origin
                    {
                        self.docs.entry(id).or_default().failure = Some(Failure {
                            why: Why::of(error, &file.path),
                            retry_at: clock.now.saturating_add(RETRY_MS),
                        });
                        out.lost.push(id);
                    }
                    // `settle` feeds the outcome back; what it asks for next runs here too.
                    let (next, commands, note) =
                        files::settle(state, id, request, at_origin, wrote);
                    state = next;
                    out.messages.extend(note);
                    for command in commands {
                        match command {
                            Command::DropDraft(id) => self.drop_draft(tree, &state, id),
                            Command::Keep(id, request) => {
                                queue.push_back(self.keep(
                                    tree,
                                    &state,
                                    id,
                                    request,
                                    text.clone(),
                                    clock,
                                ));
                            }
                            other => out.rest.push(other),
                        }
                    }
                }
                Command::Keep(id, request) => match text(id) {
                    Some(text) => {
                        let done = self.keep(tree, &state, id, request, text, clock);
                        if matches!(done, Event::KeepFailed(..))
                            && !std::mem::replace(&mut self.drafts_failing, true)
                        {
                            out.messages.push(
                                "Editor cannot keep a draft of your changes. Save them to a file."
                                    .to_owned(),
                            );
                        }
                        queue.push_back(done);
                    }
                    None => queue.push_back(Event::KeepFailed(id, request)),
                },
                Command::DropDraft(id) => self.drop_draft(tree, &state, id),
                other @ (Command::ChooseDestination(_) | Command::Reload(..)) => {
                    out.rest.push(other)
                }
                Command::IdExhausted => out
                    .messages
                    .push("No more document identifiers are available.".to_owned()),
            }
        }
        (state, out)
    }

    fn keep<T: Tree>(
        &mut self,
        tree: &mut T,
        state: &State,
        id: DocumentId,
        request: model::RequestId,
        text: String,
        clock: Clock,
    ) -> Event {
        let result = self.write_draft(tree, state, id, text, clock);
        match result {
            Ok(()) => {
                self.unkept.remove(&id);
                self.drafts_failing = false;
                self.docs.entry(id).or_default().draft_failed = false;
                // A tab that stays is listed as its draft.
                self.save_session(tree, state);
                Event::Kept(id, request)
            }
            Err(error) => {
                tracing::warn!(%error, "cannot keep a draft");
                self.docs.entry(id).or_default().draft_failed = true;
                // Tried again after the idle time.
                self.timers.changed(id, clock.now);
                Event::KeepFailed(id, request)
            }
        }
    }

    fn write_draft<T: Tree>(
        &mut self,
        tree: &mut T,
        state: &State,
        id: DocumentId,
        text: String,
        clock: Clock,
    ) -> Result<(), FsError> {
        let store = self.store.clone().ok_or(FsError::Io)?;
        let reason = state.draft_reason(id).ok_or(FsError::Io)?;
        let meta = self.docs.entry(id).or_default();
        let draft_id = match meta.draft {
            Some(id) => id,
            None => random_id()?,
        };
        // Remembered before the write: a part-written folder is this document's.
        meta.draft = Some(draft_id);
        store.write(
            tree,
            &Draft {
                id: draft_id,
                path: meta.path.clone(),
                untitled: state.untitled_number(id),
                reason,
                line_ending: ending(meta.eol),
                bom: text.starts_with('\u{feff}'),
                final_newline: text.ends_with('\n'),
                loaded: meta.base.as_ref().map(|(_, l)| *l),
                changed: clock.wall,
                base: meta.base.as_ref().map(|(b, _)| b.clone()),
                text,
            },
        )
    }

    /// The model says the text is in its file, or was discarded (ED4).
    fn drop_draft<T: Tree>(&mut self, tree: &mut T, state: &State, id: DocumentId) {
        self.unkept.remove(&id);
        let Some(draft) = self.docs.get_mut(&id).and_then(|m| m.draft.take()) else {
            return;
        };
        // The session names the file before the draft goes: a kill between leaves both.
        self.save_session(tree, state);
        if let Some(store) = &self.store
            && let Err(error) = store.remove(tree, draft)
        {
            tracing::warn!(%error, "cannot remove a draft");
        }
    }

    /// Saves or drafts every document that is due.
    pub fn tick<T: Tree>(
        &mut self,
        tree: &mut T,
        mut state: State,
        text: &dyn Fn(DocumentId) -> Option<String>,
        clock: Clock,
    ) -> (State, Outcome) {
        let mut all = Outcome::default();
        if self.still {
            return (state, all);
        }
        for id in self.timers.due(clock.now) {
            let (next, out) = self.perform(tree, state, Event::Due(id), text, clock);
            state = next;
            all.merge(out);
        }
        let owed: Vec<_> = self
            .docs
            .iter()
            .filter(|(id, m)| {
                m.failure.as_ref().is_some_and(|f| clock.now >= f.retry_at)
                    && state.save_failed(**id)
            })
            .map(|(&id, _)| id)
            .collect();
        for id in owed {
            let (next, out) = self.retry(tree, state, id, text, clock);
            state = next;
            all.merge(out);
        }
        (state, all)
    }

    /// Looks whether the place of a failed save is back, and writes if the file is still what
    /// Editor last saw there. Anything else found there is a conflict, and nothing is written.
    fn retry<T: Tree>(
        &mut self,
        tree: &mut T,
        state: State,
        id: DocumentId,
        text: &dyn Fn(DocumentId) -> Option<String>,
        clock: Clock,
    ) -> (State, Outcome) {
        let nothing = Outcome::default;
        let Some(meta) = self.docs.get_mut(&id) else {
            return (state, nothing());
        };
        if let Some(failure) = &mut meta.failure {
            failure.retry_at = clock.now.saturating_add(RETRY_MS);
        }
        // With "Save as you type" off, only the person writes.
        if !state.settings().save_as_you_type {
            return (state, nothing());
        }
        let Some(path) = meta.path.clone() else {
            return (state, nothing());
        };
        let event = match alder_fileops::save::load(tree, &path) {
            Ok(now) => {
                let ours = meta
                    .base
                    .as_ref()
                    .is_some_and(|(_, l)| l.sha256 == sha256(&now.bytes))
                    || text(id).is_some_and(|t| files::encode(&t, meta.eol) == now.bytes);
                if ours {
                    let (state, _) =
                        self.perform(tree, state, Event::Returned(id, now.stamp), text, clock);
                    return self.perform(tree, state, Event::Due(id), text, clock);
                }
                Event::ChangedOnDisk(id, Some(now.stamp))
            }
            Err(FsError::NotFound(_)) if !place_is_away(tree, &path) => {
                Event::ChangedOnDisk(id, None)
            }
            Err(_) => return (state, nothing()),
        };
        self.perform(tree, state, event, text, clock)
    }

    /// The banner of the document's failed save, if it has one.
    pub fn failed_banner(
        &self,
        state: &State,
        id: DocumentId,
        name: &str,
        text: &str,
    ) -> Option<alder_view::Banner> {
        if !state.save_failed(id) {
            return None;
        }
        let meta = self.docs.get(&id);
        let saved = meta
            .and_then(|m| m.base.as_ref())
            .map(|(bytes, _)| String::from_utf8_lossy(bytes).replace("\r\n", "\n"))
            .unwrap_or_default();
        failed::banner(
            name,
            meta.and_then(|m| m.failure.as_ref())
                .map_or(&Why::Other, |f| &f.why),
            failed::unsaved_lines(&saved, text),
            !meta.is_some_and(|m| m.draft_failed),
            state.settings().save_as_you_type,
        )
    }

    /// A fixture window shows a failed save without making one.
    #[cfg(feature = "fixture")]
    pub fn pretend_failed(&mut self, id: DocumentId, why: Why, saved: &str) {
        let meta = self.docs.entry(id).or_default();
        meta.failure = Some(Failure {
            why,
            retry_at: u64::MAX,
        });
        meta.base = Some((
            saved.as_bytes().to_vec(),
            Loaded {
                size: 0,
                mtime: 0,
                sha256: sha256(saved.as_bytes()),
            },
        ));
    }

    /// Writes everything now: the window is closing or lost focus. `true` when every change is
    /// in a file or a draft.
    pub fn flush<T: Tree>(
        &mut self,
        tree: &mut T,
        mut state: State,
        text: &dyn Fn(DocumentId) -> Option<String>,
        clock: Clock,
    ) -> (State, bool) {
        if self.still {
            return (state, true);
        }
        self.timers.take_all();
        for id in self.unkept.clone() {
            state = self.perform(tree, state, Event::Due(id), text, clock).0;
        }
        self.unkept.retain(|id| status(&state, *id).is_some());
        self.save_session(tree, &state);
        let safe = self.unkept.is_empty();
        (state, safe)
    }

    /// The person is quitting and does not keep documents that have no file.
    pub fn quit<T: Tree>(&mut self, tree: &mut T, mut state: State) -> State {
        if state.settings().keep_untitled {
            return state;
        }
        let untitled: Vec<_> = self
            .docs
            .keys()
            .copied()
            .filter(|id| state.untitled_number(*id).is_some())
            .collect();
        for id in untitled {
            state = self
                .perform(
                    tree,
                    state,
                    Event::Discard(id),
                    &|_| None,
                    Clock { now: 0, wall: 0 },
                )
                .0;
        }
        self.save_session(tree, &state);
        state
    }

    /// Writes `session.toml` when the tabs or the front one changed.
    pub fn save_session<T: Tree>(&mut self, tree: &mut T, state: &State) {
        let Some(store) = &self.store else { return };
        let mut session = Session::default();
        if let Ok(WindowView::Documents { tabs, .. }) = model::view(state) {
            for tab in tabs {
                let meta = self.docs.get(&tab.id);
                let entry = meta.and_then(|m| {
                    m.draft
                        .map(SessionTab::Draft)
                        .or_else(|| m.path.clone().map(SessionTab::File))
                });
                if let Some(entry) = entry {
                    if tab.current {
                        session.front = Some(session.tabs.len());
                    }
                    session.tabs.push(entry);
                }
            }
        }
        if self.session.as_ref() == Some(&session) {
            return;
        }
        match store.write_session(tree, &session) {
            Ok(()) => self.session = Some(session),
            Err(error) => tracing::warn!(%error, "cannot save the session"),
        }
    }

    /// Opens the file at `path`, with the draft that is kept of it if there is one. Returns the
    /// document and the text its buffer starts with.
    #[cfg(test)]
    pub fn open<T: Tree>(
        &mut self,
        tree: &mut T,
        state: State,
        file: model::File,
    ) -> (State, Result<(DocumentId, String), FsError>) {
        self.open_in(tree, state, file, false)
    }

    /// Opens the file either in the focused pane (`beside = false`) or in the opposite split pane
    /// (`beside = true`), sharing the exact same draft-recovery and disk-loading path.
    pub fn open_in<T: Tree>(
        &mut self,
        tree: &mut T,
        state: State,
        file: model::File,
        beside: bool,
    ) -> (State, Result<(DocumentId, String), FsError>) {
        let prev_current = state.current();
        let kept = self.store.as_ref().and_then(|store| {
            let used: BTreeSet<_> = self.docs.values().filter_map(|m| m.draft).collect();
            store
                .read(tree)
                .drafts
                .into_iter()
                .rev()
                .find(|d| d.path.as_ref() == Some(&file.path) && !used.contains(&d.id))
        });
        match kept {
            Some(draft) => {
                let (mut state, id, text) = self.restore_draft(tree, state, draft);
                if let Some(id) = id {
                    // Long due: written at the next tick if it can be.
                    self.timers.changed(id, 0);
                    if beside && let Some(prev) = prev_current {
                        state = model::step(state, Event::Select(prev)).0;
                        state = model::step(state, Event::SelectBeside(id)).0;
                    }
                }
                (state, id.map(|id| (id, text)).ok_or(FsError::Io))
            }
            None => self.open_disk(tree, state, file, beside),
        }
    }

    fn open_disk<T: Tree>(
        &mut self,
        tree: &T,
        state: State,
        file: model::File,
        beside: bool,
    ) -> (State, Result<(DocumentId, String), FsError>) {
        let loaded_file = match alder_fileops::save::load(tree, &file.path) {
            Ok(loaded) => loaded,
            Err(error) => return (state, Err(error)),
        };
        let (text, eol, read_only) = match files::decode(&loaded_file.bytes) {
            Decoded::Text { text, eol } => (text, eol, false),
            Decoded::NotUtf8 { lossy } => (lossy, Eol::Verbatim, true),
        };
        let path = file.path.clone();
        let event = if beside {
            Event::OpenBeside(file, loaded_file.stamp)
        } else {
            Event::Open(file, loaded_file.stamp)
        };
        let (state, command) = model::step(state, event);
        let Some(id) = state.current().filter(|_| command == Command::None) else {
            return (state, Err(FsError::Io));
        };
        let was = loaded(&loaded_file.bytes, &loaded_file.stamp);
        self.docs.insert(
            id,
            Meta {
                eol,
                read_only,
                path: Some(path),
                base: (!read_only).then_some((loaded_file.bytes, was)),
                draft: None,
                failure: None,
                draft_failed: false,
            },
        );
        (state, Ok((id, text)))
    }

    /// The file was read again from disk: that is the new base.
    pub fn reloaded(&mut self, id: DocumentId, bytes: Vec<u8>, stamp: &Stamp, eol: Eol) {
        let meta = self.docs.entry(id).or_default();
        let was = loaded(&bytes, stamp);
        meta.eol = eol;
        meta.base = Some((bytes, was));
        meta.failure = None;
        // A draft kept before "use the disk's version" stays on disk as it is.
        meta.draft = None;
        self.unkept.remove(&id);
    }

    fn restore_draft<T: Tree>(
        &mut self,
        tree: &mut T,
        state: State,
        draft: Draft,
    ) -> (State, Option<DocumentId>, String) {
        let mut base = draft.base.zip(draft.loaded);
        let mut restore = Restore {
            origin: Origin::Untitled(
                draft
                    .untitled
                    .and_then(UntitledNumber::new)
                    .unwrap_or_else(|| state.next_untitled()),
            ),
            disk: None,
            conflicted: false,
            failed: draft.reason == Reason::SaveFailed,
        };
        let mut path = draft.path;
        // A second draft of one file comes back as its own document: nothing fights over it.
        if path.as_ref().is_some_and(|p| state.id_of(p).is_some()) {
            path = None;
            base = None;
            restore.origin = Origin::Untitled(state.next_untitled());
        }
        if let Some(path) = &path {
            let file = model::File {
                path: path.clone(),
                location: None,
            };
            let was = base.as_ref().map(|(_, l)| *l);
            let gone = Stamp {
                id: EntryId::new(0),
                size: Size::new(was.map_or(0, |l| l.size)),
                mtime: Mtime::new(was.map_or(0, |l| l.mtime)),
                hash: None,
            };
            match alder_fileops::save::load(tree, path) {
                Ok(now) => {
                    let unchanged = was.is_some_and(|l| l.sha256 == sha256(&now.bytes));
                    if !unchanged && now.bytes == files::encode(&draft.text, eol(draft.line_ending))
                    {
                        // The save landed before the draft could go: the text is in its file.
                        let (state, opened) = self.open_disk(tree, state, file, false);
                        return match opened {
                            Ok((id, text)) => {
                                if let Some(store) = &self.store
                                    && let Err(error) = store.remove(tree, draft.id)
                                {
                                    tracing::warn!(%error, "cannot remove a draft");
                                }
                                (state, Some(id), text)
                            }
                            Err(_) => (state, None, draft.text),
                        };
                    }
                    if unchanged {
                        base = was.map(|l| (now.bytes, l));
                    }
                    restore.origin = Origin::File(file, now.stamp);
                    restore.disk = Some(now.stamp);
                    restore.conflicted = !unchanged;
                }
                Err(error) => {
                    // A failed save whose place is still away is not a conflict: it waits.
                    let away = !matches!(error, FsError::NotFound(_)) || place_is_away(tree, path);
                    restore.origin = Origin::File(file, gone);
                    restore.disk = (restore.failed && away).then_some(gone);
                    restore.conflicted = !(restore.failed && away);
                }
            }
        }
        let (state, command) = model::step(state, Event::Restore(restore));
        let Some(id) = state.current().filter(|_| command == Command::None) else {
            return (state, None, draft.text);
        };
        self.docs.insert(
            id,
            Meta {
                eol: eol(draft.line_ending),
                read_only: false,
                path,
                base,
                draft: Some(draft.id),
                failure: None,
                draft_failed: false,
            },
        );
        (state, Some(id), draft.text)
    }

    /// Brings the last session back: its tabs in order, then every draft it does not list.
    pub fn restore<T: Tree>(&mut self, tree: &mut T, settings: Settings, clock: Clock) -> Restored {
        let mut out = Restored {
            state: model::step(State::default(), Event::Configured(settings)).0,
            ..Restored::default()
        };
        let Some(store) = self.store.clone() else {
            return out;
        };
        let reading = store.read(tree);
        out.newer = reading.newer();
        let damaged = reading.refused.len().saturating_sub(out.newer);
        if damaged > 0 {
            tracing::warn!(refused = ?reading.refused, "drafts left alone");
            out.messages.push(format!(
                "{damaged} damaged draft{} could not be opened. Nothing was deleted.",
                if damaged == 1 { "" } else { "s" }
            ));
        }
        let mut drafts = reading.drafts;
        let session = reading.session.unwrap_or_default();
        let mut front = None;
        for (at, tab) in session.tabs.iter().enumerate() {
            let id = match tab {
                SessionTab::Draft(wanted) => {
                    let found = drafts.iter().position(|d| d.id == *wanted);
                    found
                        .map(|i| drafts.remove(i))
                        .and_then(|draft| self.bring(tree, &mut out, draft))
                }
                SessionTab::File(path) => {
                    let found = drafts.iter().rposition(|d| d.path.as_ref() == Some(path));
                    match found.map(|i| drafts.remove(i)) {
                        Some(draft) => self.bring(tree, &mut out, draft),
                        None if out.state.id_of(path).is_some() => None,
                        None => {
                            let file = model::File {
                                path: path.clone(),
                                location: None,
                            };
                            let (state, opened) =
                                self.open_disk(tree, std::mem::take(&mut out.state), file, false);
                            out.state = state;
                            match opened {
                                Ok((id, text)) => {
                                    out.texts.insert(id, text);
                                    Some(id)
                                }
                                Err(error) => {
                                    tracing::info!(%error, "a file of the last session is not there");
                                    None
                                }
                            }
                        }
                    }
                }
            };
            if session.front == Some(at) {
                front = id;
            }
        }
        for draft in drafts {
            self.bring(tree, &mut out, draft);
        }
        if let Some(id) = front {
            out.state = model::step(std::mem::take(&mut out.state), Event::Select(id)).0;
        }
        // What can now be written to its file is, after the idle time.
        for (&id, meta) in &self.docs {
            if meta.draft.is_some() && status(&out.state, id) == Some(SaveState::Edited) {
                self.timers.changed(id, clock.now);
                if meta.path.is_some() {
                    self.unkept.insert(id);
                }
            }
        }
        out
    }

    fn bring<T: Tree>(
        &mut self,
        tree: &mut T,
        out: &mut Restored,
        draft: Draft,
    ) -> Option<DocumentId> {
        let (state, id, text) = self.restore_draft(tree, std::mem::take(&mut out.state), draft);
        out.state = state;
        if let Some(id) = id {
            out.texts.insert(id, text);
        }
        id
    }

    /// Forget documents that are no longer open. Their drafts stay.
    pub fn retain(&mut self, open: impl Fn(DocumentId) -> bool) {
        self.docs.retain(|id, _| open(*id));
        self.unkept.retain(|id| open(*id));
    }
}

#[cfg(test)]
mod tests;
