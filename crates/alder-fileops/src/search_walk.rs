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

/// KMP longest-prefix-suffix table for linear-time O(N + M) matching without backtracking.
fn kmp_table<T: PartialEq>(pat: &[T]) -> Vec<usize> {
    let mut lps = vec![0usize; pat.len()];
    let mut len = 0usize;
    let mut i = 1usize;
    while i < pat.len() {
        if pat.get(i) == pat.get(len) {
            len = len.saturating_add(1);
            if let Some(slot) = lps.get_mut(i) {
                *slot = len;
            }
            i = i.saturating_add(1);
        } else if len > 0 {
            len = lps.get(len.saturating_sub(1)).copied().unwrap_or(0);
        } else {
            i = i.saturating_add(1);
        }
    }
    lps
}

/// Precompiled case-folding search pattern: built once per walk or `judge` call, then reused across
/// every entry and file with zero per-line allocations and O(N + M) worst-case scan time.
struct Needle {
    ascii: Option<(Vec<u8>, Vec<usize>)>,
    chars: Vec<char>,
    lps: Vec<usize>,
    has_line_break: bool,
}

impl Needle {
    fn new(needle: &str) -> Self {
        let has_line_break = needle.bytes().any(|b| b == b'\n' || b == b'\r');
        let chars: Vec<char> = needle.chars().map(fold).collect();
        let lps = kmp_table(&chars);
        let ascii = if needle.is_ascii() && !needle.is_empty() {
            let bytes: Vec<u8> = needle.bytes().map(|b| b.to_ascii_lowercase()).collect();
            let table = kmp_table(&bytes);
            Some((bytes, table))
        } else {
            None
        };
        Self {
            ascii,
            chars,
            lps,
            has_line_break,
        }
    }

    fn is_empty(&self) -> bool {
        self.chars.is_empty()
    }

    fn find_in(&self, haystack: &str) -> Option<Range<usize>> {
        if self.is_empty() {
            return None;
        }
        if haystack.is_ascii()
            && let Some((pat, lps)) = &self.ascii
        {
            return find_ascii_kmp(haystack.as_bytes(), pat, lps);
        }
        find_unicode_kmp(haystack, &self.chars, &self.lps)
    }
}

fn find_ascii_kmp(haystack: &[u8], pat: &[u8], lps: &[usize]) -> Option<Range<usize>> {
    let m = pat.len();
    if m == 0 || m > haystack.len() {
        return None;
    }
    let mut j = 0usize;
    for (i, &byte) in haystack.iter().enumerate() {
        let b = byte.to_ascii_lowercase();
        while j > 0 && pat.get(j) != Some(&b) {
            j = lps.get(j.saturating_sub(1)).copied().unwrap_or(0);
        }
        if pat.get(j) == Some(&b) {
            j = j.saturating_add(1);
            if j == m {
                let end = i.saturating_add(1);
                let start = end.saturating_sub(m);
                return Some(start..end);
            }
        }
    }
    None
}

fn find_unicode_kmp(haystack: &str, pat: &[char], lps: &[usize]) -> Option<Range<usize>> {
    let m = pat.len();
    if m == 0 {
        return None;
    }
    let mut j = 0usize;
    for (pos, ch) in haystack.char_indices() {
        let fc = fold(ch);
        while j > 0 && pat.get(j) != Some(&fc) {
            j = lps.get(j.saturating_sub(1)).copied().unwrap_or(0);
        }
        if pat.get(j) == Some(&fc) {
            j = j.saturating_add(1);
            if j == m {
                let end = pos.saturating_add(ch.len_utf8());
                let start = haystack
                    .get(..end)?
                    .char_indices()
                    .rev()
                    .nth(m.saturating_sub(1))?
                    .0;
                return Some(start..end);
            }
        }
    }
    None
}

/// The first place `needle` occurs in `haystack`, ignoring case, as a range of bytes of
/// `haystack`. An empty `needle` matches nowhere.
pub fn find_fold(haystack: &str, needle: &str) -> Option<Range<usize>> {
    if needle.is_empty() {
        return None;
    }
    // Zero-allocation stack KMP fast path for common ASCII needles up to 64 bytes.
    if haystack.is_ascii() && needle.is_ascii() && needle.len() <= 64 {
        let nbytes = needle.as_bytes();
        let m = nbytes.len();
        let mut pat = [0u8; 64];
        let mut lps = [0usize; 64];
        for (dst, &b) in pat.iter_mut().zip(nbytes.iter()) {
            *dst = b.to_ascii_lowercase();
        }
        let pat_slice = pat.get(..m)?;
        let mut len = 0usize;
        let mut i = 1usize;
        while i < m {
            if pat_slice.get(i) == pat_slice.get(len) {
                len = len.saturating_add(1);
                if let Some(slot) = lps.get_mut(i) {
                    *slot = len;
                }
                i = i.saturating_add(1);
            } else if len > 0 {
                len = lps.get(len.saturating_sub(1)).copied().unwrap_or(0);
            } else {
                i = i.saturating_add(1);
            }
        }
        return find_ascii_kmp(haystack.as_bytes(), pat_slice, lps.get(..m)?);
    }
    Needle::new(needle).find_in(haystack)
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
            segments_match(&self.segments, rel)
        } else {
            match (self.segments.first(), rel.last()) {
                (Some(p), Some(name)) => glob(p, name),
                _ => false,
            }
        }
    }
}

fn segments_match(pats: &[String], parts: &[&str]) -> bool {
    match pats.split_first() {
        None => parts.is_empty(),
        Some((p, rest)) if p == "**" => (0..=parts.len()).any(|skip| {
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
fn glob(mut pattern: &str, mut text: &str) -> bool {
    let mut star: Option<(&str, &str)> = None;
    while let Some(tc) = text.chars().next() {
        let t_rest = text.get(tc.len_utf8()..).unwrap_or_default();
        match pattern.chars().next() {
            Some('*') => {
                let p_rest = pattern.get(1..).unwrap_or_default();
                star = Some((p_rest, text));
                pattern = p_rest;
            }
            Some(pc) if pc == '?' || pc == tc => {
                pattern = pattern.get(pc.len_utf8()..).unwrap_or_default();
                text = t_rest;
            }
            _ => match star {
                Some((sp, st)) => {
                    let Some(stc) = st.chars().next() else {
                        return false;
                    };
                    let next_t = st.get(stc.len_utf8()..).unwrap_or_default();
                    star = Some((sp, next_t));
                    pattern = sp;
                    text = next_t;
                }
                None => return false,
            },
        }
    }
    pattern.bytes().all(|b| b == b'*')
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

fn content_hit(text: &str, needle: &Needle) -> Option<Matched> {
    if !needle.has_line_break {
        let span = needle.find_in(text)?;
        let bytes = text.as_bytes();
        let line_start = bytes
            .get(..span.start)?
            .iter()
            .rposition(|&b| b == b'\n')
            .map_or(0, |pos| pos.saturating_add(1));
        let raw_end = bytes
            .get(span.end..)?
            .iter()
            .position(|&b| b == b'\n')
            .map_or(bytes.len(), |offset| span.end.saturating_add(offset));
        let line_end = if raw_end < bytes.len()
            && raw_end > line_start
            && bytes.get(raw_end.saturating_sub(1)) == Some(&b'\r')
        {
            raw_end.saturating_sub(1)
        } else {
            raw_end
        };
        let line = text.get(line_start..line_end)?;
        let number = bytes
            .get(..line_start)?
            .iter()
            .filter(|&&b| b == b'\n')
            .count()
            .saturating_add(1);
        let rel_span = span.start.saturating_sub(line_start)..span.end.saturating_sub(line_start);
        let (shown, span) = window(line, rel_span);
        return Some(Matched::Line {
            number,
            text: shown,
            span,
        });
    }
    text.lines().enumerate().find_map(|(i, line)| {
        let span = needle.find_in(line)?;
        let (shown, span) = window(line, span);
        Some(Matched::Line {
            number: i.saturating_add(1),
            text: shown,
            span,
        })
    })
}

fn load_ignore(source: &dyn Source, dir: &Path, entries: &[Entry]) -> Option<Arc<Ignore>> {
    let file = entries
        .iter()
        .find(|e| e.kind == EntryKind::File && e.name.as_str() == ".gitignore")?;
    if file.size.bytes() > IGNORE_BOUND {
        return None;
    }
    let bytes = source
        .read_bounded(&dir.join(&file.name), IGNORE_BOUND)
        .ok()?;
    Some(Arc::new(Ignore::parse(&String::from_utf8_lossy(&bytes))))
}

/// Collects `.gitignore` layers from ancestors strictly above `under`, stopping at the first
/// repository root (a folder containing `.git`, inclusive) or an unreadable ancestor / filesystem
/// root. Returned outermost-first so deeper `.gitignore` files override shallower ones.
fn parent_ignores(source: &dyn Source, under: &Path) -> Layers {
    let mut ancestors = Vec::new();
    let mut cursor = under.parent();
    while let Some(dir) = cursor {
        let Ok(entries) = source.list(&dir) else {
            break;
        };
        if let Some(ignore) = load_ignore(source, &dir, &entries) {
            ancestors.push((dir.clone(), ignore));
        }
        if entries.iter().any(|e| e.name.as_str() == ".git") {
            break;
        }
        cursor = dir.parent();
    }
    ancestors.reverse();
    ancestors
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
    let needle = Needle::new(query.text());
    let from_network = is_network(&query.under, roots);
    let mut queue: VecDeque<(Path, Layers)> = VecDeque::new();
    queue.push_back((query.under.clone(), Vec::new()));
    let mut files: VecDeque<(Path, Entry)> = VecDeque::new();
    let mut is_start = true;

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
                is_start = false;
                continue;
            }
        };
        if is_start {
            is_start = false;
            // Honor parent `.gitignore` files above `query.under` up to the repository root
            // (`.git` boundary). If `query.under` itself contains `.git`, stop here.
            if !entries.iter().any(|e| e.name.as_str() == ".git") {
                layers = parent_ignores(source, &dir);
            }
        }
        if let Some(ignore) = load_ignore(source, &dir, &entries) {
            layers.push((dir.clone(), ignore));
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
                .then(|| needle.find_in(name))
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
            if let Some(matched) = content_hit(&text, &needle) {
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
    let needle = Needle::new(query.text());
    if query.look_in.names()
        && let Some(span) = needle.find_in(entry.name.as_str())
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
        return content_hit(&text, &needle);
    }
    None
}

/// The realm of `path` for a [`Hit`].
pub fn place_of(path: &Path, roots: &Roots) -> Location {
    locate(&std_path(path), roots)
}
