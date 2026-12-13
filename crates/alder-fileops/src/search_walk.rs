//! The walk behind [`Search`](crate::search::Search): the one definition of what matches, which
//! folders are looked in and what the answer says it missed. The fake runs it over
//! [`MemFs`](crate::MemFs); the adapter runs the same function over the real disk, so the two
//! cannot disagree about the rules.

use std::collections::VecDeque;
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;

use groves_core::location::{Location, Roots, locate};

use crate::details::Cancel;
use crate::search::{Hit, Matched, NotCovered, Query, Stop, TEXT_BOUND, Why};
use crate::{Entry, EntryKind, FsError, Path, Tree};

/// What a walk reads. Every [`Tree`] is one; the adapter has its own over the disk.
pub trait Source {
    /// The entries directly inside `dir`, ordered by name.
    fn list(&self, dir: &Path) -> Result<Vec<Entry>, FsError>;
    /// The bytes of the file at `path`. The caller has checked the size against `max`; a source
    /// may refuse a larger one.
    fn read_bounded(&self, path: &Path, max: u64) -> Result<Vec<u8>, FsError>;
}

impl<T: Tree + ?Sized> Source for T {
    fn list(&self, dir: &Path) -> Result<Vec<Entry>, FsError> {
        Tree::list(self, dir)
    }
    fn read_bounded(&self, path: &Path, _max: u64) -> Result<Vec<u8>, FsError> {
        Tree::read(self, path)
    }
}

fn fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// The first place `needle` occurs in `haystack`, ignoring case, as a range of bytes of
/// `haystack`. An empty `needle` matches nowhere.
pub fn find_fold(haystack: &str, needle: &str) -> Option<Range<usize>> {
    let needle: Vec<char> = needle.chars().map(fold).collect();
    let n = needle.len();
    if n == 0 {
        return None;
    }
    let hay: Vec<(usize, char)> = haystack.char_indices().collect();
    (0..hay.len()).find_map(|start| {
        let window = hay.get(start..start.checked_add(n)?)?;
        let same = window.iter().zip(&needle).all(|((_, h), w)| fold(*h) == *w);
        if !same {
            return None;
        }
        let from = hay.get(start)?.0;
        let to = hay
            .get(start.checked_add(n)?)
            .map_or(haystack.len(), |(at, _)| *at);
        Some(from..to)
    })
}

/// The patterns of one `.gitignore`. A subset of git's rules: blank lines and `#` comments; `!`
/// to re-include; a trailing `/` for folders only; a pattern with a `/` in it (other than a
/// trailing one) is anchored to the file's folder, one without matches a name at any depth;
/// `*`, `?` and `**` (a whole segment); `\` before a leading `#` or `!`. Character classes are
/// not read (the `[` is literal), and the last matching pattern wins.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ignore {
    rules: Vec<Rule>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Rule {
    segments: Vec<String>,
    anchored: bool,
    folders_only: bool,
    negated: bool,
}

impl Ignore {
    pub fn parse(text: &str) -> Ignore {
        let mut rules = Vec::new();
        for raw in text.lines() {
            let line = raw.trim_end();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (negated, line) = match line.strip_prefix('!') {
                Some(rest) => (true, rest),
                None => (false, line),
            };
            let line = line
                .strip_prefix('\\')
                .filter(|rest| rest.starts_with('#') || rest.starts_with('!'))
                .unwrap_or(line);
            let (line, folders_only) = match line.strip_suffix('/') {
                Some(rest) => (rest, true),
                None => (line, false),
            };
            let anchored = line.contains('/');
            let line = line.strip_prefix('/').unwrap_or(line);
            let segments: Vec<String> = line.split('/').map(str::to_owned).collect();
            if segments.iter().all(String::is_empty) {
                continue;
            }
            rules.push(Rule {
                segments,
                anchored,
                folders_only,
                negated,
            });
        }
        Ignore { rules }
    }

    /// `Some(true)` if the last pattern that matches `rel` (the names from this file's folder
    /// down to the entry) ignores it, `Some(false)` if it re-includes it, `None` if none matches.
    pub fn verdict(&self, rel: &[&str], is_folder: bool) -> Option<bool> {
        self.rules
            .iter()
            .rev()
            .find(|r| r.matches(rel, is_folder))
            .map(|r| !r.negated)
    }
}

impl Rule {
    fn matches(&self, rel: &[&str], is_folder: bool) -> bool {
        if self.folders_only && !is_folder {
            return false;
        }
        if self.anchored {
            let pats: Vec<&str> = self.segments.iter().map(String::as_str).collect();
            segments_match(&pats, rel)
        } else {
            match (self.segments.first(), rel.last()) {
                (Some(p), Some(name)) => glob(p, name),
                _ => false,
            }
        }
    }
}

fn segments_match(pats: &[&str], parts: &[&str]) -> bool {
    match pats.split_first() {
        None => parts.is_empty(),
        Some((&"**", rest)) => (0..=parts.len()).any(|skip| {
            parts
                .get(skip..)
                .is_some_and(|tail| segments_match(rest, tail))
        }),
        Some((p, rest)) => match parts.split_first() {
            Some((part, tail)) => glob(p, part) && segments_match(rest, tail),
            None => false,
        },
    }
}

/// `*` (any run), `?` (one character) and literals, over one path segment.
fn glob(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star: Option<(usize, usize)> = None;
    while ti < t.len() {
        match p.get(pi) {
            Some('*') => {
                star = Some((pi, ti));
                pi = pi.saturating_add(1);
            }
            Some(c) if *c == '?' || Some(c) == t.get(ti) => {
                pi = pi.saturating_add(1);
                ti = ti.saturating_add(1);
            }
            _ => match star {
                Some((sp, st)) => {
                    pi = sp.saturating_add(1);
                    ti = st.saturating_add(1);
                    star = Some((sp, ti));
                }
                None => return false,
            },
        }
    }
    p.get(pi..)
        .is_some_and(|rest| rest.iter().all(|c| *c == '*'))
}

/// What a walk found out about the places, apart from its hits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Walked {
    pub stop: Stop,
    pub covered: Vec<Path>,
    pub not_covered: Vec<NotCovered>,
}

const IGNORE_BOUND: u64 = 64 * 1024;
const LINE_WINDOW: usize = 160;

type Layers = Vec<(Path, Arc<Ignore>)>;

fn std_path(path: &Path) -> PathBuf {
    PathBuf::from(path.to_string())
}

fn is_hidden(name: &str) -> bool {
    name.starts_with('.')
}

fn ignored(layers: &Layers, path: &Path, is_folder: bool) -> bool {
    let mut verdict = None;
    for (base, rules) in layers {
        let rel: Vec<&str> = path
            .names()
            .iter()
            .skip(base.names().len())
            .map(|n| n.as_str())
            .collect();
        if let Some(v) = rules.verdict(&rel, is_folder) {
            verdict = Some(v);
        }
    }
    verdict == Some(true)
}

/// A line that is short enough to show, with the span moved to match.
fn window(line: &str, span: Range<usize>) -> (String, Range<usize>) {
    if line.len() <= LINE_WINDOW * 2 {
        return (line.to_owned(), span);
    }
    let mut from = span.start.saturating_sub(LINE_WINDOW);
    while !line.is_char_boundary(from) {
        from = from.saturating_add(1);
    }
    let mut to = span.end.saturating_add(LINE_WINDOW).min(line.len());
    while !line.is_char_boundary(to) {
        to = to.saturating_sub(1);
    }
    let shown = line.get(from..to).unwrap_or_default().to_owned();
    (
        shown,
        span.start.saturating_sub(from)..span.end.saturating_sub(from),
    )
}

fn content_hit(text: &str, needle: &str) -> Option<Matched> {
    text.lines().enumerate().find_map(|(i, line)| {
        let span = find_fold(line, needle)?;
        let (shown, span) = window(line, span);
        Some(Matched::Line {
            number: i.saturating_add(1),
            text: shown,
            span,
        })
    })
}

fn is_network(path: &Path, roots: &Roots) -> bool {
    matches!(locate(&std_path(path), roots), Location::Network { .. })
}

fn why_unlistable(e: &FsError) -> Why {
    if matches!(e, FsError::Disconnected(_)) {
        Why::Disconnected
    } else {
        Why::Unreadable
    }
}

fn note(list: &mut Vec<NotCovered>, under: Path, why: Why) {
    if !list.iter().any(|n| n.under == under && n.why == why) {
        list.push(NotCovered { under, why });
    }
}

/// Searches `query.under` through `source`, calling `emit` for each hit as it is found: names
/// first (a breadth-first walk, folders in name order), then the contents of text files.
///
/// `skip` are folders somebody else answered (the index); the walk does not enter them and does
/// not list them as covered. `found` hits were delivered already and count towards the query's
/// limit. The walk stops at the limit or when `cancel` is set, and then says which places it did
/// not reach ([`Why::CutShort`]).
pub fn walk(
    source: &dyn Source,
    roots: &Roots,
    query: &Query,
    cancel: &Cancel,
    skip: &[Path],
    found: usize,
    emit: &mut dyn FnMut(Hit),
) -> Walked {
    let limit = query.limit();
    let mut count = found;
    let mut covered = Vec::new();
    let mut not_covered = Vec::new();
    let mut stop = Stop::Finished;
    if skip.contains(&query.under) {
        return Walked {
            stop: if cancel.is_cancelled() {
                Stop::Cancelled
            } else {
                Stop::Finished
            },
            covered,
            not_covered,
        };
    }
    let from_network = is_network(&query.under, roots);
    let mut queue: VecDeque<(Path, Layers)> = VecDeque::new();
    queue.push_back((query.under.clone(), Vec::new()));
    let mut files: VecDeque<(Path, Entry)> = VecDeque::new();

    'folders: while let Some((dir, mut layers)) = queue.pop_front() {
        if cancel.is_cancelled() {
            stop = Stop::Cancelled;
            queue.push_front((dir, layers));
            break;
        }
        if count >= limit {
            stop = Stop::LimitReached;
            queue.push_front((dir, layers));
            break;
        }
        let entries = match source.list(&dir) {
            Ok(entries) => entries,
            Err(e) => {
                note(&mut not_covered, dir, why_unlistable(&e));
                continue;
            }
        };
        let ignore_file = entries
            .iter()
            .find(|e| e.kind == EntryKind::File && e.name.as_str() == ".gitignore");
        if let Some(file) = ignore_file
            && file.size.bytes() <= IGNORE_BOUND
            && let Ok(bytes) = source.read_bounded(&dir.join(&file.name), IGNORE_BOUND)
        {
            layers.push((
                dir.clone(),
                Arc::new(Ignore::parse(&String::from_utf8_lossy(&bytes))),
            ));
        }
        for entry in &entries {
            let name = entry.name.as_str();
            if name == ".git" || (is_hidden(name) && !query.show_hidden) {
                continue;
            }
            let path = dir.join(&entry.name);
            let is_folder = entry.kind == EntryKind::Folder;
            if ignored(&layers, &path, is_folder) {
                continue;
            }
            let named = query
                .look_in
                .names()
                .then(|| find_fold(name, query.text()))
                .flatten();
            if let Some(span) = named {
                emit(Hit {
                    place: locate(&std_path(&path), roots),
                    path: path.clone(),
                    entry: entry.clone(),
                    matched: Matched::Name { span },
                });
                count = count.saturating_add(1);
                if count >= limit {
                    stop = Stop::LimitReached;
                    queue.push_front((dir.clone(), layers));
                    break 'folders;
                }
            } else if entry.kind == EntryKind::File
                && query.look_in.contents()
                && entry.size.bytes() <= TEXT_BOUND
            {
                files.push_back((path.clone(), entry.clone()));
            }
            if is_folder {
                if skip.contains(&path) {
                    continue;
                }
                if !from_network && is_network(&path, roots) {
                    note(&mut not_covered, path, Why::NotIndexed);
                    continue;
                }
                queue.push_back((path, layers.clone()));
            }
        }
        covered.push(dir);
    }

    // What was left in the queue was not reached.
    for (dir, _) in &queue {
        note(&mut not_covered, dir.clone(), Why::CutShort);
    }

    if stop == Stop::Finished {
        while let Some((path, entry)) = files.pop_front() {
            if cancel.is_cancelled() {
                stop = Stop::Cancelled;
                files.push_front((path, entry));
                break;
            }
            if count >= limit {
                stop = Stop::LimitReached;
                files.push_front((path, entry));
                break;
            }
            let bytes = match source.read_bounded(&path, TEXT_BOUND) {
                Ok(bytes) => bytes,
                Err(e) => {
                    note(&mut not_covered, path, why_unlistable(&e));
                    continue;
                }
            };
            if bytes.contains(&0) {
                continue;
            }
            let Ok(text) = String::from_utf8(bytes) else {
                continue;
            };
            if let Some(matched) = content_hit(&text, query.text()) {
                emit(Hit {
                    place: locate(&std_path(&path), roots),
                    path,
                    entry,
                    matched,
                });
                count = count.saturating_add(1);
            }
        }
    }
    // Contents not searched: the folders of the files that were not read.
    for (path, _) in &files {
        if let Some(parent) = path.parent() {
            note(&mut not_covered, parent, Why::CutShort);
        }
    }
    Walked {
        stop,
        covered,
        not_covered,
    }
}

/// Whether `path` (an entry of `under`'s tree) is one the query looks at: nothing hidden on the
/// way down unless shown, and never inside `.git`. Used for candidates an index returns; a walk
/// applies the same rule folder by folder (and `.gitignore`, which an index does not know).
pub fn visible(query: &Query, path: &Path) -> bool {
    path.names()
        .iter()
        .skip(query.under.names().len())
        .all(|n| n.as_str() != ".git" && (query.show_hidden || !is_hidden(n.as_str())))
}

/// What the query's text matches in `entry`, by the rule the walk uses: the name first, then
/// (for a text file of at most [`TEXT_BOUND`] bytes) the first line. `None` if neither.
pub fn judge(source: &dyn Source, query: &Query, path: &Path, entry: &Entry) -> Option<Matched> {
    if query.look_in.names()
        && let Some(span) = find_fold(entry.name.as_str(), query.text())
    {
        return Some(Matched::Name { span });
    }
    if query.look_in.contents() && entry.kind == EntryKind::File && entry.size.bytes() <= TEXT_BOUND
    {
        let bytes = source.read_bounded(path, TEXT_BOUND).ok()?;
        if bytes.contains(&0) {
            return None;
        }
        let text = String::from_utf8(bytes).ok()?;
        return content_hit(&text, query.text());
    }
    None
}

/// The realm of `path` for a [`Hit`].
pub fn place_of(path: &Path, roots: &Roots) -> Location {
    locate(&std_path(path), roots)
}
