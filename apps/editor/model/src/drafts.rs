//! Drafts and the session, on disk (the Editor RFC, "Saving as you type, and drafts").
//!
//! ```text
//! <root>/session.toml
//! <root>/drafts/<id>/{draft.toml, text, base}
//! ```
//!
//! Every file is written temporary, sync, rename ([`alder_fileops::save`]), so a cut leaves the
//! old bytes or the new ones. `draft.toml` is written last and removed first: it is what makes
//! a folder a draft. [`Store::read`] writes nothing, and a version above [`VERSION`] is never
//! opened, deleted or rewritten.

use alder_fileops::{EntryKind, FsError, Name, Path, Tree, save};
use std::fmt;
use toml_edit::{ArrayOfTables, DocumentMut, Table, value};

/// The newest `draft.toml` and `session.toml` this build understands.
pub const VERSION: i64 = 1;

/// 128 random bits, chosen by the driver when a document is first drafted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DraftId(u128);

impl DraftId {
    pub fn new(bits: u128) -> Self {
        Self(bits)
    }
    /// Exactly the 32 lower-case hexadecimal digits [`Display`](fmt::Display) writes.
    pub fn parse(text: &str) -> Option<Self> {
        let digits =
            text.len() == 32 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        digits.then(|| u128::from_str_radix(text, 16).ok().map(Self))?
    }
}

impl fmt::Display for DraftId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:032x}", self.0)
    }
}

/// Why the text is a draft and not in its file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Untitled,
    SaveFailed,
    Conflict,
    Administrator,
    Manual,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineEnding {
    Lf,
    Crlf,
    /// A mix, kept exactly as it is in the text.
    Mixed,
}

const REASONS: [(&str, Reason); 5] = [
    ("untitled", Reason::Untitled),
    ("save-failed", Reason::SaveFailed),
    ("conflict", Reason::Conflict),
    ("administrator", Reason::Administrator),
    ("manual", Reason::Manual),
];
const ENDINGS: [(&str, LineEnding); 3] = [
    ("lf", LineEnding::Lf),
    ("crlf", LineEnding::Crlf),
    ("mixed", LineEnding::Mixed),
];

fn word<T: PartialEq + Copy>(table: &[(&'static str, T)], of: T) -> &'static str {
    table.iter().find(|(_, v)| *v == of).map_or("", |(w, _)| w)
}
fn meaning<T: Copy>(table: &[(&str, T)], of: &str) -> Option<T> {
    table.iter().find(|(w, _)| *w == of).map(|(_, v)| *v)
}

/// The file as it was when Editor read it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Loaded {
    pub size: u64,
    /// Milliseconds since the epoch.
    pub mtime: u64,
    pub sha256: [u8; 32],
}

/// One document that is not (yet) in a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    pub id: DraftId,
    pub path: Option<Path>,
    pub untitled: Option<u64>,
    pub reason: Reason,
    pub line_ending: LineEnding,
    pub bom: bool,
    pub final_newline: bool,
    pub loaded: Option<Loaded>,
    /// When the text last changed, milliseconds since the epoch.
    pub changed: u64,
    pub text: String,
    /// The text as last loaded, for a document with a file.
    pub base: Option<Vec<u8>>,
}

/// One tab of the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionTab {
    File(Path),
    Draft(DraftId),
}

/// Which tabs were open, in order, and which was in front.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Session {
    pub tabs: Vec<SessionTab>,
    pub front: Option<usize>,
}

/// Why something on disk was left alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Written by a newer Editor. It stays for that one.
    Newer(i64),
    Damaged(&'static str),
    Unreadable,
}

/// Everything [`Store::read`] understood, and everything it did not.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reading {
    /// Ordered by `changed`, then id.
    pub drafts: Vec<Draft>,
    /// By the folder's name.
    pub refused: Vec<(String, Refusal)>,
    pub session: Option<Session>,
    pub session_refused: Option<Refusal>,
}

impl Reading {
    /// Documents kept for a newer Editor.
    pub fn newer(&self) -> usize {
        self.refused
            .iter()
            .filter(|(_, r)| matches!(r, Refusal::Newer(_)))
            .count()
    }
}

/// The state folder. The caller resolves links in it and creates it, private, before use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Store {
    root: Path,
}

fn child(dir: &Path, name: &str) -> Result<Path, FsError> {
    Ok(dir.join(&Name::new(name).map_err(|_invalid| FsError::Io)?))
}

/// The table of a document at a version this build understands.
fn document(bytes: &[u8]) -> Result<DocumentMut, Refusal> {
    let text = std::str::from_utf8(bytes).map_err(|_not_utf8| Refusal::Damaged("not text"))?;
    let doc: DocumentMut = text
        .parse()
        .map_err(|_syntax| Refusal::Damaged("not TOML"))?;
    match doc.get("version").and_then(|v| v.as_integer()) {
        Some(VERSION) => Ok(doc),
        Some(newer) if newer > VERSION => Err(Refusal::Newer(newer)),
        _ => Err(Refusal::Damaged("no version")),
    }
}

fn number(table: &Table, key: &str) -> Option<u64> {
    u64::try_from(table.get(key)?.as_integer()?).ok()
}
fn string<'a>(table: &'a Table, key: &str) -> Option<&'a str> {
    table.get(key)?.as_str()
}
fn flag(table: &Table, key: &str) -> bool {
    table.get(key).and_then(|v| v.as_bool()).unwrap_or(false)
}
fn integer(n: u64) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

fn hex(bytes: &[u8; 32]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn unhex(text: &str) -> Option<[u8; 32]> {
    let mut out = [0; 32];
    if text.len() != 64 || !text.is_ascii() {
        return None;
    }
    for (slot, pair) in out.iter_mut().zip(text.as_bytes().as_chunks::<2>().0) {
        *slot = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(out)
}

fn render(draft: &Draft) -> String {
    let mut doc = DocumentMut::new();
    doc.insert("version", value(VERSION));
    if let Some(path) = &draft.path {
        doc.insert("path", value(path.to_string()));
    }
    if let Some(n) = draft.untitled {
        doc.insert("untitled", value(integer(n)));
    }
    doc.insert("reason", value(word(&REASONS, draft.reason)));
    doc.insert("encoding", value("utf-8"));
    doc.insert("line_ending", value(word(&ENDINGS, draft.line_ending)));
    doc.insert("bom", value(draft.bom));
    doc.insert("final_newline", value(draft.final_newline));
    doc.insert("changed", value(integer(draft.changed)));
    if let Some(loaded) = draft.loaded {
        let mut table = Table::new();
        table.insert("size", value(integer(loaded.size)));
        table.insert("mtime", value(integer(loaded.mtime)));
        table.insert("sha256", value(hex(&loaded.sha256)));
        doc.insert("loaded", toml_edit::Item::Table(table));
    }
    doc.to_string()
}

fn parse(id: DraftId, toml: &[u8], text: Vec<u8>, base: Option<Vec<u8>>) -> Result<Draft, Refusal> {
    let doc = document(toml)?;
    let table = doc.as_table();
    let path = match table.get("path") {
        None => None,
        Some(item) => Some(
            item.as_str()
                .and_then(|p| Path::parse(p).ok())
                .ok_or(Refusal::Damaged("path"))?,
        ),
    };
    let loaded = table
        .get("loaded")
        .and_then(|i| i.as_table())
        .and_then(|t| {
            Some(Loaded {
                size: number(t, "size")?,
                mtime: number(t, "mtime")?,
                sha256: unhex(string(t, "sha256")?)?,
            })
        });
    if string(table, "encoding") != Some("utf-8") {
        return Err(Refusal::Damaged("encoding"));
    }
    Ok(Draft {
        id,
        path,
        untitled: number(table, "untitled"),
        reason: string(table, "reason")
            .and_then(|w| meaning(&REASONS, w))
            .ok_or(Refusal::Damaged("reason"))?,
        line_ending: string(table, "line_ending")
            .and_then(|w| meaning(&ENDINGS, w))
            .ok_or(Refusal::Damaged("line_ending"))?,
        bom: flag(table, "bom"),
        final_newline: flag(table, "final_newline"),
        loaded,
        changed: number(table, "changed").unwrap_or(0),
        text: String::from_utf8(text).map_err(|_not_utf8| Refusal::Damaged("text is not UTF-8"))?,
        base,
    })
}

fn render_session(session: &Session) -> String {
    let mut doc = DocumentMut::new();
    doc.insert("version", value(VERSION));
    if let Some(front) = session.front {
        doc.insert("front", value(i64::try_from(front).unwrap_or(0)));
    }
    let mut tabs = ArrayOfTables::new();
    for tab in &session.tabs {
        let mut table = Table::new();
        let (key, entry) = match tab {
            SessionTab::File(path) => ("path", path.to_string()),
            SessionTab::Draft(id) => ("draft", id.to_string()),
        };
        table.insert(key, value(entry));
        tabs.push(table);
    }
    doc.insert("tab", toml_edit::Item::ArrayOfTables(tabs));
    doc.to_string()
}

fn parse_session(bytes: &[u8]) -> Result<Session, Refusal> {
    let doc = document(bytes)?;
    let mut session = Session::default();
    let wanted = number(doc.as_table(), "front").and_then(|f| usize::try_from(f).ok());
    let tabs = doc.get("tab").and_then(|t| t.as_array_of_tables());
    for (at, table) in tabs.into_iter().flatten().enumerate() {
        let tab = string(table, "draft")
            .and_then(DraftId::parse)
            .map(SessionTab::Draft)
            .or_else(|| {
                let path = Path::parse(string(table, "path")?).ok()?;
                Some(SessionTab::File(path))
            });
        // A tab this build cannot read is left out; the others keep their order.
        if let Some(tab) = tab {
            if wanted == Some(at) {
                session.front = Some(session.tabs.len());
            }
            session.tabs.push(tab);
        }
    }
    Ok(session)
}

/// The bytes of `path`, or `None` when nothing is there.
fn existing<T: Tree>(tree: &T, path: &Path) -> Result<Option<Vec<u8>>, FsError> {
    match tree.read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(FsError::NotFound(_)) => Ok(None),
        Err(error) => Err(error),
    }
}

/// Replaces `path` atomically and durably; a file that already holds `bytes` is left alone.
fn put<T: Tree>(tree: &mut T, path: &Path, bytes: &[u8]) -> Result<(), FsError> {
    let result = match save::load(tree, path) {
        Ok(old) if old.bytes == bytes => return Ok(()),
        Ok(old) => save::save(tree, path, bytes, &old.stamp, None),
        Err(FsError::NotFound(_)) => save::save_new(tree, path, bytes),
        Err(error) => return Err(error),
    };
    match result {
        Ok(_) => tree.sync(path),
        Err(save::SaveError::Failed { error, .. }) => Err(error),
        Err(save::SaveError::Changed { .. } | save::SaveError::Deleted) => {
            Err(FsError::Interrupted)
        }
    }
}

/// Removes the temporary files a killed write left in one of our own folders.
fn sweep<T: Tree>(tree: &mut T, dir: &Path) -> Result<(), FsError> {
    for entry in tree.list(dir)? {
        let name = entry.name.as_str();
        if entry.kind == EntryKind::File && name.starts_with('.') && name.contains(".alder-save-") {
            tree.remove(&dir.join(&entry.name))?;
        }
    }
    Ok(())
}

/// Creates `path` if it is not there, and makes its name durable.
fn folder<T: Tree>(tree: &mut T, path: &Path) -> Result<(), FsError> {
    match tree.create_folder(path) {
        Ok(_) => tree.sync(path),
        Err(FsError::Exists(_)) => Ok(()),
        Err(error) => Err(error),
    }
}

impl Store {
    pub fn new(root: Path) -> Self {
        Self { root }
    }

    fn drafts(&self) -> Result<Path, FsError> {
        child(&self.root, "drafts")
    }

    fn of(&self, id: DraftId) -> Result<Path, FsError> {
        child(&self.drafts()?, &id.to_string())
    }

    /// Writes `draft`: `base`, then `text`, then `draft.toml`.
    pub fn write<T: Tree>(&self, tree: &mut T, draft: &Draft) -> Result<(), FsError> {
        folder(tree, &self.drafts()?)?;
        let dir = self.of(draft.id)?;
        folder(tree, &dir)?;
        let toml = child(&dir, "draft.toml")?;
        if let Some(old) = existing(tree, &toml)?
            && matches!(document(&old), Err(Refusal::Newer(_)))
        {
            return Err(FsError::Exists(toml));
        }
        sweep(tree, &dir)?;
        if let Some(base) = &draft.base {
            put(tree, &child(&dir, "base")?, base)?;
        }
        put(tree, &child(&dir, "text")?, draft.text.as_bytes())?;
        put(tree, &toml, render(draft).as_bytes())
    }

    /// Removes one draft this build wrote. The caller decides that it may (ED4). Absent is
    /// success; a newer Editor's draft is refused.
    pub fn remove<T: Tree>(&self, tree: &mut T, id: DraftId) -> Result<(), FsError> {
        let dir = self.of(id)?;
        match tree.stat(&dir) {
            Ok(_) => (),
            Err(FsError::NotFound(_)) => return Ok(()),
            Err(error) => return Err(error),
        }
        let toml = child(&dir, "draft.toml")?;
        if let Some(old) = existing(tree, &toml)? {
            if matches!(document(&old), Err(Refusal::Newer(_))) {
                return Err(FsError::Exists(toml));
            }
            tree.remove(&toml)?;
            tree.sync(&dir)?;
        }
        sweep(tree, &dir)?;
        for name in ["text", "base"] {
            match tree.remove(&child(&dir, name)?) {
                Ok(()) | Err(FsError::NotFound(_)) => (),
                Err(error) => return Err(error),
            }
        }
        tree.remove(&dir)
    }

    /// Writes `session.toml`, unless the one there is a newer Editor's.
    pub fn write_session<T: Tree>(&self, tree: &mut T, session: &Session) -> Result<(), FsError> {
        let path = child(&self.root, "session.toml")?;
        if let Some(old) = existing(tree, &path)?
            && matches!(document(&old), Err(Refusal::Newer(_)))
        {
            return Ok(());
        }
        sweep(tree, &self.root)?;
        put(tree, &path, render_session(session).as_bytes())
    }

    fn read_draft<T: Tree>(&self, tree: &T, id: DraftId, dir: &Path) -> Result<Draft, Refusal> {
        let get = |name: &str| {
            child(dir, name)
                .and_then(|p| existing(tree, &p))
                .map_err(|_unreadable| Refusal::Unreadable)
        };
        let toml = get("draft.toml")?.ok_or(Refusal::Damaged("no draft.toml"))?;
        // The version is looked at before anything else in the folder.
        document(&toml)?;
        let text = get("text")?.ok_or(Refusal::Damaged("no text"))?;
        parse(id, &toml, text, get("base")?)
    }

    /// Total over whatever is on disk (ED3), and writes nothing.
    pub fn read<T: Tree>(&self, tree: &T) -> Reading {
        let mut reading = Reading::default();
        let session = child(&self.root, "session.toml").and_then(|p| existing(tree, &p));
        match session {
            Ok(None) => (),
            Ok(Some(bytes)) => match parse_session(&bytes) {
                Ok(session) => reading.session = Some(session),
                Err(refusal) => reading.session_refused = Some(refusal),
            },
            Err(_) => reading.session_refused = Some(Refusal::Unreadable),
        }
        let entries = match self.drafts().and_then(|d| tree.list(&d).map(|l| (d, l))) {
            Ok(entries) => entries,
            Err(FsError::NotFound(_)) => return reading,
            Err(_) => {
                reading.refused.push(("drafts".into(), Refusal::Unreadable));
                return reading;
            }
        };
        let (dir, entries) = entries;
        for entry in entries {
            let name = entry.name.as_str().to_owned();
            let read = match DraftId::parse(&name) {
                Some(id) => self.read_draft(tree, id, &dir.join(&entry.name)),
                None => Err(Refusal::Damaged("not a draft's name")),
            };
            match read {
                Ok(draft) => reading.drafts.push(draft),
                Err(refusal) => reading.refused.push((name, refusal)),
            }
        }
        reading.drafts.sort_by_key(|d| (d.changed, d.id));
        reading
    }
}

#[cfg(test)]
mod tests;
