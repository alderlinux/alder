//! `cargo xtask icons`: every icon name Alder asks for is in Alder's own set (#1311).
//!
//! It reads the Rust of `crates/` and `apps/` (test code left out), the QML of `apps/`, `crates/`
//! and `image/rootfs`, and every desktop entry's `Icon=`. A symbolic name must be a file of the
//! generated `Alder` theme; a desktop entry's icon must be an app icon the repository ships.
//! Resolution through `Inherits` does not count: that is Adwaita's glyph.
//!
//! A name is found where the code says it is one: a literal ending in `-symbolic`, an argument of
//! `IconName::new` or GTK's `*icon_name` calls, a value bound to `icon` or `glyph`, the body of a
//! function named for an icon, and the argument a local helper passes on to one of these. A name
//! that is computed, or that reaches GTK some other way, is not seen.
//!
//! `tools/xtask/icons-allow.toml` holds the misses of the day the check landed, each with the issue
//! that removes it.

use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fs,
    path::{Path, PathBuf},
};

const THEME: &str = "image/rootfs/usr/share/icons/Alder";
const ALLOW: &str = "tools/xtask/icons-allow.toml";

#[derive(Clone, Debug, PartialEq, Eq)]
enum Tok {
    Str(String),
    Ident(String),
    Punct(&'static str),
}

struct Source {
    toks: Vec<Tok>,
    lines: Vec<usize>,
}

const PUNCT: [&str; 28] = [
    "::", "=>", "==", "!=", "->", "(", ")", "[", "]", "{", "}", "<", ">", ",", ";", ":", "=", "|",
    "&", ".", "#", "!", "?", "+", "-", "*", "/", "@",
];

/// Splits Rust or QML into strings, identifiers and punctuation; comments and `char`s are dropped.
fn lex(text: &str, qml: bool) -> Source {
    let mut out = Source {
        toks: Vec::new(),
        lines: Vec::new(),
    };
    let mut line = 1_usize;
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let taken = if rest.starts_with("//") {
            rest.find('\n').unwrap_or(rest.len())
        } else if rest.starts_with("/*") {
            comment_len(rest)
        } else if c == '"' || (qml && c == '\'') {
            let (value, len) = quoted(rest, c);
            out.toks.push(Tok::Str(value));
            out.lines.push(line);
            len
        } else if c == '\'' {
            char_len(rest)
        } else if let Some((value, len)) = raw(rest) {
            out.toks.push(Tok::Str(value));
            out.lines.push(line);
            len
        } else if c.is_alphanumeric() || c == '_' {
            let len = rest
                .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                .unwrap_or(rest.len());
            out.toks
                .push(Tok::Ident(rest.get(..len).unwrap_or_default().to_owned()));
            out.lines.push(line);
            len
        } else if let Some(p) = PUNCT.iter().find(|p| rest.starts_with(**p)) {
            out.toks.push(Tok::Punct(p));
            out.lines.push(line);
            p.len()
        } else {
            c.len_utf8()
        };
        let (done, next) = rest.split_at_checked(taken.max(1)).unwrap_or((rest, ""));
        line = line.saturating_add(done.matches('\n').count());
        rest = next;
    }
    out
}

fn comment_len(s: &str) -> usize {
    let mut depth = 0_usize;
    let mut at = 0_usize;
    while let Some(rest) = s.get(at..).filter(|r| !r.is_empty()) {
        if rest.starts_with("/*") {
            depth = depth.saturating_add(1);
            at = at.saturating_add(2);
        } else if rest.starts_with("*/") {
            depth = depth.saturating_sub(1);
            at = at.saturating_add(2);
            if depth == 0 {
                return at;
            }
        } else {
            at = at.saturating_add(rest.chars().next().map_or(1, char::len_utf8));
        }
    }
    s.len()
}

fn quoted(s: &str, quote: char) -> (String, usize) {
    let mut value = String::new();
    let mut escaped = false;
    for (i, c) in s.char_indices().skip(1) {
        if escaped {
            escaped = false;
            value.push(c);
        } else if c == '\\' {
            escaped = true;
        } else if c == quote {
            return (value, i.saturating_add(1));
        } else {
            value.push(c);
        }
    }
    (value, s.len())
}

/// `r"..."`, `r#"..."#` and their `b`/`c` forms.
fn raw(s: &str) -> Option<(String, usize)> {
    let body = s.strip_prefix(['b', 'c']).unwrap_or(s).strip_prefix('r')?;
    let hashes = body
        .len()
        .saturating_sub(body.trim_start_matches('#').len());
    let body = body.get(hashes..)?.strip_prefix('"')?;
    let close = format!("\"{}", "#".repeat(hashes));
    let end = body.find(&close)?;
    let start = s.len().saturating_sub(body.len());
    Some((
        body.get(..end)?.to_owned(),
        start.saturating_add(end).saturating_add(close.len()),
    ))
}

/// The length of a `char` literal, or 1 for the quote of a lifetime.
fn char_len(s: &str) -> usize {
    let mut chars = s.char_indices().skip(1);
    match chars.next() {
        Some((_, '\\')) => s
            .get(3..)
            .and_then(|r| r.find('\''))
            .map_or(1, |p| p.saturating_add(4)),
        Some(_) => match chars.next() {
            Some((i, '\'')) => i.saturating_add(1),
            _ => 1,
        },
        None => 1,
    }
}

fn opens(t: &Tok) -> bool {
    matches!(t, Tok::Punct("(" | "[" | "{"))
}

fn closes(t: &Tok) -> bool {
    matches!(t, Tok::Punct(")" | "]" | "}"))
}

impl Source {
    fn tok(&self, i: usize) -> Option<&Tok> {
        self.toks.get(i)
    }

    fn punct(&self, i: usize, p: &str) -> bool {
        matches!(self.tok(i), Some(Tok::Punct(q)) if *q == p)
    }

    fn ident(&self, i: usize) -> Option<&str> {
        match self.tok(i) {
            Some(Tok::Ident(s)) => Some(s),
            _ => None,
        }
    }

    fn before(&self, i: usize, back: usize) -> Option<&Tok> {
        self.tok(i.checked_sub(back)?)
    }

    /// From `from`, the first token at depth 0 that is one of `stop`, or the closer that ends the
    /// enclosing group.
    fn end(&self, from: usize, stop: &[&str]) -> usize {
        let mut depth = 0_usize;
        for (i, t) in self.toks.iter().enumerate().skip(from) {
            if depth == 0 && matches!(t, Tok::Punct(p) if stop.contains(p)) {
                return i;
            }
            if opens(t) {
                depth = depth.saturating_add(1);
            } else if closes(t) {
                let Some(d) = depth.checked_sub(1) else {
                    return i;
                };
                depth = d;
            }
        }
        self.toks.len()
    }

    /// The closer of the group opened at `open`.
    fn group(&self, open: usize) -> usize {
        self.end(open.saturating_add(1), &[])
    }

    /// The comma-separated parts of `from..to`; `angles` also nests `<...>`, for parameter types.
    fn split(&self, from: usize, to: usize, angles: bool) -> Vec<(usize, usize)> {
        let mut parts = Vec::new();
        let (mut start, mut depth) = (from, 0_usize);
        for i in from..to {
            let Some(t) = self.tok(i) else { break };
            if opens(t) || (angles && self.punct(i, "<")) {
                depth = depth.saturating_add(1);
            } else if closes(t) || (angles && self.punct(i, ">")) {
                depth = depth.saturating_sub(1);
            } else if depth == 0 && self.punct(i, ",") {
                parts.push((start, i));
                start = i.saturating_add(1);
            }
        }
        if start < to {
            parts.push((start, to));
        }
        parts
    }

    /// Removes every item under `#[cfg(test)]`.
    fn drop_tests(mut self) -> Self {
        let mut i = 0;
        while i < self.toks.len() {
            let attr = self.punct(i, "#")
                && self.punct(i.saturating_add(1), "[")
                && self.ident(i.saturating_add(2)) == Some("cfg")
                && self.ident(i.saturating_add(4)) == Some("test");
            if attr {
                let after = self.group(i.saturating_add(1)).saturating_add(1);
                let mut end = self.end(after, &[";", "{"]);
                if self.punct(end, "{") {
                    end = self.group(end);
                }
                let end = end.saturating_add(1).min(self.toks.len());
                self.toks.drain(i..end);
                self.lines.drain(i..end);
            } else {
                i = i.saturating_add(1);
            }
        }
        self
    }

    /// Whether the literal at `i` sits in a tuple or variant pattern: `("x", _) =>`.
    fn in_pattern(&self, i: usize) -> bool {
        let mut at = self.end(i.saturating_add(1), &[]);
        while self.punct(at, ")") {
            let next = at.saturating_add(1);
            if self.punct(next, "=>") || self.punct(next, "|") {
                return true;
            }
            at = self.end(next, &[]);
        }
        false
    }

    /// The literals in `from..to` that are values: not patterns, comparisons or the arguments of
    /// a method or macro.
    fn values(&self, from: usize, to: usize, out: &mut Vec<usize>) {
        let mut i = from;
        while i < to {
            // The literals given to another function or a macro are that function's, not ours.
            let other = self.punct(i, "(")
                && match self.before(i, 1) {
                    Some(Tok::Punct("!")) => true,
                    Some(Tok::Ident(n)) => {
                        !(matches!(n.as_str(), "Some" | "Ok" | "new" | "named" | "if" | "in")
                            || ICON_CALLS.contains(&n.as_str())
                            || icon_word(n))
                    }
                    _ => false,
                };
            if other {
                i = self.group(i);
            } else if matches!(self.tok(i), Some(Tok::Str(_))) {
                let pattern = ["=>", "|", "==", "!="]
                    .iter()
                    .any(|p| self.punct(i.saturating_add(1), p))
                    || self.in_pattern(i)
                    || matches!(self.before(i, 1), Some(Tok::Punct("|" | "==" | "!=")));
                if !pattern {
                    out.push(i);
                }
            }
            i = i.saturating_add(1);
        }
    }

    /// The literals at `index` of every tuple written in `from..to`.
    fn tuples(&self, from: usize, to: usize, index: usize, out: &mut Vec<usize>) {
        for i in from..to {
            let call = matches!(self.before(i, 1), Some(Tok::Ident(n)) if n != "in")
                || self.before(i, 1) == Some(&Tok::Punct("!"));
            if self.punct(i, "(") && !call {
                let parts = self.split(i.saturating_add(1), self.group(i), false);
                if parts.len() > 1
                    && let Some(&(a, b)) = parts.get(index)
                {
                    self.values(a, b, out);
                }
            }
        }
    }
}

/// Calls that take an icon name.
const ICON_CALLS: [&str; 8] = [
    "from_icon_name",
    "icon_name",
    "set_icon_name",
    "set_primary_icon_name",
    "set_secondary_icon_name",
    "set_start_icon_name",
    "set_end_icon_name",
    "icon",
];

fn icon_word(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.contains("icon") || n.contains("glyph")
}

/// A function or closure of this file that passes a parameter on as an icon name.
struct Helper {
    name: String,
    public: bool,
    params: Vec<usize>,
}

struct Function {
    name: String,
    public: bool,
    params: (usize, usize),
    /// From the parameters' closer to the body's opener: the return type.
    ret: (usize, usize),
    body: (usize, usize),
}

fn functions(s: &Source) -> Vec<Function> {
    let mut out = Vec::new();
    for i in 0..s.toks.len() {
        let next = i.saturating_add(1);
        let public = matches!(s.before(i, 1), Some(Tok::Ident(p)) if p == "pub")
            || matches!(s.before(i, 4), Some(Tok::Ident(p)) if p == "pub");
        if s.ident(i) == Some("fn")
            && let Some(name) = s.ident(next)
        {
            let open = s.end(next, &["("]);
            let close = s.group(open);
            let mut brace = s.end(close.saturating_add(1), &["{", ";"]);
            if !s.punct(brace, "{") {
                brace = close;
            }
            out.push(Function {
                name: name.to_owned(),
                public,
                params: (open.saturating_add(1), close),
                ret: (close, brace),
                body: (
                    brace,
                    if brace == close {
                        close
                    } else {
                        s.group(brace)
                    },
                ),
            });
        } else if s.ident(i) == Some("let") {
            let at = if s.ident(next) == Some("mut") {
                next.saturating_add(1)
            } else {
                next
            };
            let bar = at.saturating_add(2);
            if let Some(name) = s.ident(at)
                && s.punct(at.saturating_add(1), "=")
                && s.punct(bar, "|")
            {
                let close = s.end(bar.saturating_add(1), &["|"]);
                let brace = s.end(close.saturating_add(1), &["{", ";"]);
                out.push(Function {
                    name: name.to_owned(),
                    public: false,
                    params: (bar.saturating_add(1), close),
                    ret: (close, brace),
                    body: (brace, s.group(brace)),
                });
            }
        }
    }
    out
}

fn helpers(s: &Source) -> Vec<Helper> {
    let mut out = Vec::new();
    for f in functions(s) {
        let (mut params, mut fallbacks) = (Vec::new(), Vec::new());
        let list: Vec<_> = s
            .split(f.params.0, f.params.1, true)
            .into_iter()
            .filter(|&(a, b)| !(a..b).any(|i| s.ident(i) == Some("self")))
            .collect();
        for (n, &(a, b)) in list.iter().enumerate() {
            let Some(colon) = (a..b).find(|&i| s.punct(i, ":")) else {
                continue;
            };
            let Some(param) = s.ident(colon.saturating_sub(1)) else {
                continue;
            };
            if !(colon..b).any(|i| s.ident(i) == Some("str")) {
                continue;
            }
            let passed = (f.body.0..f.body.1).any(|i| {
                s.ident(i) == Some(param)
                    && s.punct(i.saturating_sub(1), "(")
                    && s.punct(i.saturating_add(1), ")")
                    && s.ident(i.saturating_sub(2)).is_some_and(|c| {
                        ICON_CALLS.contains(&c)
                            || (c == "new" && s.ident(i.saturating_sub(4)) == Some("IconName"))
                    })
            });
            if icon_word(param) || passed {
                params.push(n);
            } else if param == "fallback" {
                fallbacks.push(n);
            }
        }
        // A `fallback` is an icon name only beside one: `image(glyph, fallback)`.
        if !params.is_empty() {
            params.append(&mut fallbacks);
        }
        if !params.is_empty() {
            out.push(Helper {
                name: f.name,
                public: f.public,
                params,
            });
        }
    }
    out
}

/// How a name reaches the theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Via {
    /// Some way that may or may not add `-symbolic`.
    Named,
    /// A literal argument of a GTK call: the name exactly as written.
    Gtk,
    /// A literal argument of `IconName::new`, which adds `-symbolic`.
    Kit,
}

/// The icon names in one Rust source, with the line.
fn rust_names(s: &Source, helpers: &[&Helper]) -> Vec<(usize, String, Via)> {
    let mut found: BTreeMap<usize, Via> = BTreeMap::new();
    let mut add = |at: &[usize], via: Via| {
        for &i in at {
            let v = found.entry(i).or_insert(via);
            *v = (*v).max(via);
        }
    };
    let functions = functions(s);
    for i in 0..s.toks.len() {
        let next = i.saturating_add(1);
        let after = i.saturating_add(2);
        let mut at = Vec::new();
        if let Some(Tok::Str(value)) = s.tok(i)
            && value.ends_with("-symbolic")
        {
            add(&[i], Via::Named);
        }
        let Some(word) = s.ident(i) else { continue };
        // `icon_name!("x")` builds an `IconName`, so it is read as `IconName::new`.
        if word == "icon_name" && s.punct(next, "!") && s.punct(after, "(") {
            if matches!(s.tok(i.saturating_add(3)), Some(Tok::Str(_))) {
                add(&[i.saturating_add(3)], Via::Kit);
            }
            continue;
        }
        let defines = matches!(s.before(i, 1), Some(Tok::Ident(k)) if k == "fn");
        if s.punct(next, "(") && !defines {
            let close = s.group(next);
            let kit = word == "new" && s.before(i, 2) == Some(&Tok::Ident("IconName".into()));
            let call = kit || word == "named" || ICON_CALLS.contains(&word);
            if call {
                let direct =
                    matches!(s.tok(after), Some(Tok::Str(_))) && close == after.saturating_add(1);
                s.values(after, close, &mut at);
                let via = match (direct, kit) {
                    (true, true) => Via::Kit,
                    (true, false) if word.ends_with("icon_name") => Via::Gtk,
                    _ => Via::Named,
                };
                add(&at, via);
            }
            if s.before(i, 1) != Some(&Tok::Punct(".")) {
                let args = s.split(after, close, false);
                for h in helpers.iter().filter(|h| h.name == word) {
                    for &(a, b) in h.params.iter().filter_map(|&n| args.get(n)) {
                        s.values(a, b, &mut at);
                    }
                }
                add(&at, Via::Named);
            }
        }
        at.clear();
        // `icon: <value>` in a struct.
        if word == "icon"
            && s.punct(next, ":")
            && matches!(s.before(i, 1), Some(Tok::Punct("{" | ",")))
        {
            s.values(after, s.end(after, &[",", ";"]), &mut at);
        }
        // `let icon = ...;`, `icon = ...;` and `const APP_ICON: &str = ...;`.
        if icon_word(word) && s.punct(next, "=") {
            s.values(after, s.end(after, &[";"]), &mut at);
        }
        if word == "const" && s.ident(next).is_some_and(icon_word) {
            s.values(after, s.end(after, &[";"]), &mut at);
        }
        // `let (glyph, ..) = ...;` and `for (glyph, ..) in ... {`.
        if matches!(word, "let" | "for") && s.punct(next, "(") {
            let close = s.group(next);
            let parts = s.split(after, close, false);
            let index = parts
                .iter()
                .position(|&(a, b)| (a..b).any(|j| s.ident(j).is_some_and(icon_word)));
            if let Some(index) = index {
                let from = close.saturating_add(2);
                let to = s.end(from, if word == "let" { &[";"] } else { &["{"] });
                s.tuples(from, to, index, &mut at);
                for f in &functions {
                    if (from..to).any(|j| s.ident(j) == Some(f.name.as_str())) {
                        s.tuples(f.body.0, f.body.1, index, &mut at);
                    }
                }
            }
        }
        add(&at, Via::Named);
    }
    // A function named for an icon, returning a string.
    for f in &functions {
        if icon_word(&f.name) && (f.ret.0..f.ret.1).any(|i| s.ident(i) == Some("str")) {
            let mut at = Vec::new();
            s.values(f.body.0, f.body.1, &mut at);
            add(&at, Via::Named);
        }
    }
    found
        .into_iter()
        .filter_map(|(i, via)| match s.tok(i) {
            Some(Tok::Str(v)) if looks_like_name(v) => {
                Some((s.lines.get(i).copied().unwrap_or(0), v.clone(), via))
            }
            _ => None,
        })
        .collect()
}

fn looks_like_name(v: &str) -> bool {
    !v.is_empty()
        && !v.starts_with('-')
        && v.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// QML: `icon.name:`, `iconName:`, `icon:`, a theme name as an `Icon`'s `source:`, and any
/// `-symbolic` literal.
fn qml_names(s: &Source) -> Vec<(usize, String, Via)> {
    let mut out = Vec::new();
    for (i, t) in s.toks.iter().enumerate() {
        let Tok::Str(v) = t else { continue };
        let key = s
            .ident(i.saturating_sub(2))
            .filter(|_| i >= 2 && s.punct(i.saturating_sub(1), ":"));
        let named = v.ends_with("-symbolic")
            || matches!(key, Some("iconName" | "icon"))
            || (key == Some("name") && s.ident(i.saturating_sub(4)) == Some("icon"))
            || (key == Some("source") && !v.contains(['/', '.']));
        if named && looks_like_name(v) {
            out.push((s.lines.get(i).copied().unwrap_or(0), v.clone(), Via::Named));
        }
    }
    out
}

/// What the repository ships.
#[derive(Default)]
struct Shipped {
    /// The theme's and hicolor's icon file stems, symbolic and full colour.
    theme: BTreeSet<String>,
    apps: BTreeSet<String>,
}

impl Shipped {
    fn fault(&self, name: &str, via: Via) -> Option<&'static str> {
        let has = |n: &str| self.theme.contains(n) || self.apps.contains(n);
        match via {
            Via::Kit if name.ends_with("-symbolic") => {
                Some("IconName adds -symbolic itself: a double suffix")
            }
            Via::Gtk if has(name) => None,
            Via::Named if has(name) || has(&format!("{name}-symbolic")) => None,
            Via::Kit if has(&format!("{name}-symbolic")) || has(name) => None,
            _ => Some("not in Alder's icon set"),
        }
    }
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    file: String,
    line: usize,
    name: String,
    why: &'static str,
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), Box<dyn Error>> {
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if !path.is_dir() {
            out.push(path);
        } else if !matches!(name, "target" | "node_modules" | ".git" | "output") {
            walk(&path, out)?;
        }
    }
    Ok(())
}

fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn is_test_file(rel: &str) -> bool {
    rel.split('/')
        .any(|p| p == "tests" || p == "benches" || p == "tests.rs" || p.ends_with("_tests.rs"))
}

/// The `Icon=` values of a desktop entry, its actions' included.
fn desktop_icons(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.lines()
        .enumerate()
        .filter_map(|(n, l)| Some((n.saturating_add(1), l.strip_prefix("Icon=")?.trim())))
}

struct Tree {
    shipped: Shipped,
    files: Vec<PathBuf>,
}

fn tree(root: &Path) -> Result<Tree, Box<dyn Error>> {
    let mut files = Vec::new();
    for top in ["apps", "crates", "shell", "services", "image/rootfs"] {
        walk(&root.join(top), &mut files)?;
    }
    files.sort();
    let mut shipped = Shipped::default();
    for path in &files {
        let rel = relative(root, path);
        let ext = path.extension().and_then(|e| e.to_str());
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if !matches!(ext, Some("svg" | "png")) {
            continue;
        }
        if rel.starts_with(THEME) {
            shipped.theme.insert(stem.to_owned());
        } else if rel.contains("/icons/hicolor/") {
            shipped.apps.insert(stem.to_owned());
        }
    }
    if shipped.theme.is_empty() {
        return Err(format!("no icons under {THEME}").into());
    }
    Ok(Tree { shipped, files })
}

/// The names `text`, at `rel`, asks for that Alder does not ship.
fn judge_file(rel: &str, text: &str, helpers: &[Helper], shipped: &Shipped) -> Vec<Finding> {
    let names = if rel.ends_with(".rs") {
        let s = lex(text, false).drop_tests();
        let local = self::helpers(&s);
        let shared = helpers
            .iter()
            .filter(|h| !local.iter().any(|l| l.name == h.name));
        rust_names(&s, &local.iter().chain(shared).collect::<Vec<_>>())
    } else if rel.ends_with(".qml") {
        qml_names(&lex(text, true))
    } else if rel.ends_with(".desktop") {
        return desktop_icons(text)
            .filter(|(_, name)| !shipped.apps.contains(*name))
            .map(|(line, name)| Finding {
                file: rel.to_owned(),
                line,
                name: name.to_owned(),
                why: "no app icon of this name is shipped",
            })
            .collect();
    } else {
        return Vec::new();
    };
    names
        .into_iter()
        .filter_map(|(line, name, via)| {
            let why = shipped.fault(&name, via)?;
            Some(Finding {
                file: rel.to_owned(),
                line,
                name,
                why,
            })
        })
        .collect()
}

/// The directory of the crate a source belongs to.
fn krate(rel: &str) -> &str {
    rel.split_once("/src/").map_or(rel, |(dir, _)| dir)
}

fn scan(root: &Path) -> Result<(Vec<Finding>, Shipped), Box<dyn Error>> {
    let Tree { shipped, files } = tree(root)?;
    let mut sources = Vec::new();
    let mut public: BTreeMap<String, Vec<Helper>> = BTreeMap::new();
    for path in &files {
        let rel = relative(root, path);
        let ext = path.extension().and_then(|e| e.to_str());
        if !matches!(ext, Some("rs" | "qml" | "desktop")) || is_test_file(&rel) {
            continue;
        }
        let text = fs::read_to_string(path)?;
        if ext == Some("rs") {
            let found = helpers(&lex(&text, false).drop_tests());
            public
                .entry(krate(&rel).to_owned())
                .or_default()
                .extend(found.into_iter().filter(|h| h.public));
        }
        sources.push((rel, text));
    }
    let mut out = Vec::new();
    for (rel, text) in &sources {
        let shared = public.get(krate(rel)).map_or(&[][..], Vec::as_slice);
        out.extend(judge_file(rel, text, shared, &shipped));
    }
    out.sort();
    Ok((out, shipped))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    file: String,
    names: Vec<String>,
    /// The child of #1300 that removes the entry.
    issue: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Allow {
    #[serde(default)]
    allow: Vec<Entry>,
}

/// The failures, and the allowed names no longer found. The second list does not fail the check:
/// the branches of #1300 land one after another, and one that was checked before an entry existed
/// must not turn `main` red by removing the name.
fn judge(findings: &[Finding], allow: &[Entry]) -> (Vec<String>, Vec<String>) {
    let mut allowed = BTreeSet::new();
    let (mut failures, mut stale) = (Vec::new(), Vec::new());
    for e in allow {
        if e.issue == 0 {
            failures.push(format!("{}: the allow-list entry names no issue", e.file));
        }
        for n in &e.names {
            allowed.insert((e.file.as_str(), n.as_str()));
        }
    }
    for f in findings {
        if !allowed.contains(&(f.file.as_str(), f.name.as_str())) {
            failures.push(format!("{}:{}: `{}`: {}", f.file, f.line, f.name, f.why));
        }
    }
    for (file, name) in allowed {
        if !findings.iter().any(|f| f.file == file && f.name == name) {
            stale.push(format!(
                "{file}: `{name}` is no longer asked for: delete it from {ALLOW}"
            ));
        }
    }
    (failures, stale)
}

/// Plants an unknown name and a double suffix and requires both to fail.
fn self_check(shipped: &Shipped) -> Result<(), Box<dyn Error>> {
    let planted = [
        (
            "planted.rs",
            "fn f() { let _ = IconName::new(\"no-such-glyph\"); }",
            "no-such-glyph",
        ),
        (
            "planted.rs",
            "fn f() { let _ = IconName::new(\"folder-symbolic\"); }",
            "folder-symbolic",
        ),
        (
            "planted.desktop",
            "[Desktop Entry]\nIcon=dev.alderlinux.NoSuchApp\n",
            "dev.alderlinux.NoSuchApp",
        ),
    ];
    for (file, text, name) in planted {
        let found = judge_file(file, text, &[], shipped);
        let (failures, _) = judge(&found, &[]);
        if failures.len() != 1 || !found.iter().any(|f| f.name == name) {
            return Err(format!("self-check: the planted `{name}` was not refused").into());
        }
        for f in failures {
            println!("refused as planted: {f}");
        }
    }
    println!("self-check: detected every planted name");
    Ok(())
}

pub fn run(args: &[String], root: &Path) -> Result<(), Box<dyn Error>> {
    match args {
        [] => {}
        [a] if a == "--self-check" => return self_check(&tree(root)?.shipped),
        _ => return Err("usage: cargo xtask icons [--self-check]".into()),
    }
    let (findings, _) = scan(root)?;
    let allow: Allow = toml::from_str(&fs::read_to_string(root.join(ALLOW))?)?;
    let (failures, stale) = judge(&findings, &allow.allow);
    for s in &stale {
        println!("warning: {s}");
    }
    for f in &failures {
        println!("{f}");
    }
    if failures.is_empty() {
        println!(
            "icons: every name is in Alder's set, or on the allow-list ({} finding(s))",
            findings.len()
        );
        Ok(())
    } else {
        Err(format!("icons: {} name(s) Alder does not ship", failures.len()).into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(rust: &str) -> Vec<String> {
        let s = lex(rust, false).drop_tests();
        let h = helpers(&s);
        rust_names(&s, &h.iter().collect::<Vec<_>>())
            .into_iter()
            .map(|(_, n, _)| n)
            .collect()
    }

    #[test]
    fn finds_names_where_the_code_says_they_are_icons() {
        assert_eq!(names(r#"fn f() { IconName::new("a"); }"#), ["a"]);
        assert_eq!(
            names(r#"fn f() { gtk::Image::from_icon_name("b"); }"#),
            ["b"]
        );
        assert_eq!(names(r#"fn f() { S { icon: "c", title: "no" }; }"#), ["c"]);
        assert_eq!(names(r#"fn f() { x(["d-symbolic"]); }"#), ["d-symbolic"]);
        assert_eq!(
            names(r#"fn f() { let icon = if a == "no" { "e" } else { "f" }; }"#),
            ["e", "f"]
        );
        assert_eq!(
            names(r#"fn f() { let (glyph, note) = match x { "no" => ("g", "no") }; }"#),
            ["g"]
        );
        assert_eq!(
            names(r#"fn f() { for (glyph, l) in [("h", "no")] {} }"#),
            ["h"]
        );
        assert_eq!(
            names(r#"fn icon(self) -> &'static str { match self { A => "i" } }"#),
            ["i"]
        );
        assert_eq!(
            names(r#"fn row(id: &str, icon: &str) {} fn f() { row("no", "j"); }"#),
            ["j"]
        );
        assert_eq!(
            names(r#"fn folder_icon(n: &str) -> &str { match n { ("no", _) => "k", _ => "l" } }"#),
            ["k", "l"]
        );
        assert_eq!(
            names(r#"fn f() { let icon = space("no"); let c = |fallback: &str| 1; c("no"); }"#),
            Vec::<String>::new()
        );
        assert_eq!(
            names(r#"fn tool(id: &str) { IconName::new(id); } fn f() { tool("k"); }"#),
            ["k"]
        );
    }

    #[test]
    fn leaves_comments_tests_and_formats_out() {
        assert!(names(r#"// IconName::new("a")"#).is_empty());
        assert!(names(r#"fn f() { format!("{n}-symbolic"); }"#).is_empty());
        assert_eq!(
            names(
                r#"#[cfg(test)] mod t { fn f() { IconName::new("a"); } } fn g() { IconName::new("b"); }"#
            ),
            ["b"]
        );
    }

    #[test]
    fn reads_qml() {
        let q = lex(
            "Item { icon.name: 'a'; source: \"b\"; source: \"x/y.svg\" }",
            true,
        );
        let got: Vec<_> = qml_names(&q).into_iter().map(|(_, n, _)| n).collect();
        assert_eq!(got, ["a", "b"]);
    }

    #[test]
    fn allows_by_file_and_name_and_only_warns_of_a_stale_one() {
        let found = [Finding {
            file: "f".into(),
            line: 1,
            name: "a".into(),
            why: "",
        }];
        let entry = |names: &[&str], issue| Entry {
            file: "f".into(),
            names: names.iter().map(|&n| n.to_owned()).collect(),
            issue,
        };
        let (failures, stale) = judge(&found, &[entry(&["a", "gone"], 1303)]);
        assert!(failures.is_empty());
        assert_eq!(stale.len(), 1);
        assert_eq!(judge(&found, &[]).0.len(), 1);
        assert_eq!(judge(&found, &[entry(&["a"], 0)]).0.len(), 1);
    }
}
