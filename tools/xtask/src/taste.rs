//! `cargo xtask taste tokens`: no literal colour, radius, duration or font family outside the
//! tokens. Scans the Rust of `alder-ui` and of every layer `app` crate, every `*.css`, and the
//! mockup sources; skips generated files (a "generated ... do not edit" header) and test code
//! (from the first `#[cfg(test)]` of a Rust file). Findings are counted per file and kind and
//! compared with `design/taste-allow.toml`, whose counts may only fall.

use serde::Deserialize;
use std::{
    collections::BTreeMap,
    error::Error,
    fmt, fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Colour,
    Radius,
    Duration,
    Font,
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Kind::Colour => "colour",
            Kind::Radius => "radius",
            Kind::Duration => "duration",
            Kind::Font => "font",
        })
    }
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    pub file: String,
    pub line: usize,
    pub kind: Kind,
    pub literal: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    file: String,
    kind: Kind,
    count: usize,
    reason: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Allow {
    #[serde(default)]
    allow: Vec<Entry>,
}

const NAMED: &[&str] = &[
    "white",
    "black",
    "red",
    "green",
    "blue",
    "yellow",
    "orange",
    "purple",
    "pink",
    "gray",
    "grey",
    "silver",
    "gold",
    "navy",
    "teal",
    "maroon",
    "olive",
    "lime",
    "aqua",
    "fuchsia",
    "cyan",
    "magenta",
    "brown",
    "tomato",
    "crimson",
    "coral",
    "salmon",
    "indigo",
    "violet",
    "khaki",
    "ivory",
    "beige",
    "tan",
    "orchid",
    "plum",
    "lavender",
    "turquoise",
    "slategray",
    "dimgray",
];
const COLOUR_PROPS: &[&str] = &[
    "color",
    "background",
    "background-color",
    "border",
    "border-color",
    "border-top",
    "border-right",
    "border-bottom",
    "border-left",
    "border-top-color",
    "border-right-color",
    "border-bottom-color",
    "border-left-color",
    "outline",
    "outline-color",
    "fill",
    "stroke",
    "box-shadow",
    "text-shadow",
    "caret-color",
    "accent-color",
];
const TIME_PROPS: &[&str] = &[
    "transition",
    "transition-duration",
    "transition-delay",
    "animation",
    "animation-duration",
    "animation-delay",
];

fn is_hex(b: u8) -> bool {
    b.is_ascii_hexdigit()
}

fn is_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'&')
}

/// Hex colours: `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`, not part of a word or an HTML entity.
fn hex_colours(line: &str, out: &mut Vec<(Kind, String)>) {
    let b = line.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'#' && (i == 0 || !is_word(b[i - 1])) {
            let end = b[i + 1..]
                .iter()
                .position(|c| !is_hex(*c))
                .map_or(b.len(), |n| i + 1 + n);
            let digits = end - i - 1;
            let after = b.get(end).copied();
            if matches!(digits, 3 | 4 | 6 | 8) && after.is_none_or(|c| !is_word(c)) {
                out.push((Kind::Colour, line[i..end].to_owned()));
            }
            i = end.max(i + 1);
        } else {
            i += 1;
        }
    }
}

/// `rgb(`, `rgba(`, `hsl(`, `hsla(` with literal arguments (not `var(...)`, not a format hole).
fn functional_colours(line: &str, out: &mut Vec<(Kind, String)>) {
    for name in ["rgba(", "rgb(", "hsla(", "hsl("] {
        let mut from = 0;
        while let Some(p) = line[from..].find(name) {
            let at = from + p;
            from = at + name.len();
            let word_before = at > 0 && is_word(line.as_bytes()[at - 1]);
            // `rgb(` inside `rgba(` is not a second finding; `rgba(` contains no `rgb(`.
            if word_before {
                continue;
            }
            let Some(close) = line[from..].find(')') else {
                continue;
            };
            let args = &line[from..from + close];
            if args.contains("var(")
                || args.contains('{')
                || args.contains('%') && args.contains('s')
            {
                continue;
            }
            out.push((Kind::Colour, line[at..from + close + 1].to_owned()));
        }
    }
}

/// `prop: value` declarations on one line: yields (property, value).
fn declarations(line: &str) -> Vec<(String, String)> {
    line.split([';', '{', '}'])
        .filter_map(|seg| {
            let (head, value) = seg.split_once(':')?;
            let prop: String = head
                .chars()
                .rev()
                .take_while(|c| c.is_ascii_alphabetic() || *c == '-')
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            (!prop.is_empty()).then(|| (prop.to_ascii_lowercase(), value.trim().to_owned()))
        })
        .collect()
}

fn words(value: &str) -> impl Iterator<Item = &str> {
    value
        .split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '%')))
        .filter(|w| !w.is_empty())
}

fn is_time(w: &str) -> bool {
    let n = w
        .strip_suffix("ms")
        .or_else(|| w.strip_suffix('s'))
        .unwrap_or("");
    !n.is_empty()
        && n.chars().all(|c| c.is_ascii_digit() || c == '.')
        && n.chars().any(|c| c != '0' && c != '.')
}

fn is_length(w: &str) -> bool {
    let n = w.trim_end_matches(|c: char| c.is_ascii_alphabetic() || c == '%');
    !n.is_empty()
        && n.chars().all(|c| c.is_ascii_digit() || c == '.')
        && n.chars().any(|c| c != '0' && c != '.')
}

pub fn scan_line(line: &str) -> Vec<(Kind, String)> {
    let mut out = Vec::new();
    hex_colours(line, &mut out);
    functional_colours(line, &mut out);
    for (prop, value) in declarations(line) {
        let p = prop.as_str();
        if COLOUR_PROPS.contains(&p) {
            for w in words(&value) {
                if NAMED.contains(&w.to_ascii_lowercase().as_str()) {
                    out.push((Kind::Colour, w.to_owned()));
                }
            }
        }
        if p.starts_with("border") && p.ends_with("radius") {
            let v = value.trim_matches(|c| c == '"' || c == '\'');
            if !v.contains("var(") {
                for w in words(v).filter(|w| is_length(w)) {
                    out.push((Kind::Radius, format!("border-radius: {w}")));
                }
            }
        }
        if TIME_PROPS.contains(&p) && !value.contains("var(") {
            for w in words(&value).filter(|w| is_time(w)) {
                out.push((Kind::Duration, w.to_owned()));
            }
        }
        if p == "font-family" {
            let v = value.trim_end_matches(['"', '\'', ' ']);
            let first = v.trim_start().to_ascii_lowercase();
            if !(first.starts_with("var(")
                || first.starts_with("inherit")
                || first.starts_with("initial")
                || first.starts_with("unset")
                || first.starts_with('{'))
            {
                out.push((Kind::Font, v.trim().to_owned()));
            }
        }
    }
    out
}

/// Findings in one file's text. `rust` skips `//` comment lines and everything from the first
/// `#[cfg(test)]`; CSS-ish text drops `/* ... */` comments.
pub fn scan_text(text: &str, rust: bool) -> Vec<(usize, Kind, String)> {
    let mut out = Vec::new();
    let mut in_comment = false;
    for (n, raw) in text.lines().enumerate() {
        let mut line = raw.to_owned();
        if rust {
            let t = line.trim_start();
            if t.starts_with("#[cfg(test)]") {
                break;
            }
            if t.starts_with("//") {
                continue;
            }
        } else {
            // Strip comments, keeping what is outside them.
            let mut kept = String::new();
            let mut rest = line.as_str();
            loop {
                if in_comment {
                    match rest.find("*/") {
                        Some(e) => {
                            in_comment = false;
                            rest = &rest[e + 2..];
                        }
                        None => break,
                    }
                } else {
                    match rest.find("/*") {
                        Some(s) => {
                            kept.push_str(&rest[..s]);
                            in_comment = true;
                            rest = &rest[s + 2..];
                        }
                        None => {
                            kept.push_str(rest);
                            break;
                        }
                    }
                }
            }
            line = kept;
        }
        for (kind, literal) in scan_line(&line) {
            out.push((n + 1, kind, literal));
        }
        if rust {
            for family in ["Inter", "Fraunces", "JetBrains Mono"] {
                if line.contains(&format!("\"{family}\"")) {
                    out.push((n + 1, Kind::Font, family.to_owned()));
                }
            }
        }
    }
    out
}

fn generated(text: &str) -> bool {
    let head: String = text
        .lines()
        .take(5)
        .collect::<Vec<_>>()
        .join("\n")
        .to_ascii_lowercase();
    head.contains("generated") && head.contains("do not edit")
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name();
        let name = name.to_string_lossy();
        if p.is_dir() {
            if !matches!(name.as_ref(), "target" | "node_modules" | ".git" | "output") {
                walk(&p, out);
            }
        } else {
            out.push(p);
        }
    }
}

/// Directories whose Rust is linted: `alder-ui` and every crate whose layer is `app`.
fn rust_roots(root: &Path, files: &[PathBuf]) -> Vec<PathBuf> {
    files
        .iter()
        .filter(|f| f.file_name().is_some_and(|n| n == "Cargo.toml"))
        .filter(|f| {
            let Ok(text) = fs::read_to_string(f) else {
                return false;
            };
            let Ok(doc) = toml::from_str::<toml::Table>(&text) else {
                return false;
            };
            let pkg = doc.get("package").and_then(|p| p.as_table());
            let name = pkg.and_then(|p| p.get("name")).and_then(|n| n.as_str());
            let layer = pkg
                .and_then(|p| p.get("metadata"))
                .and_then(|m| m.get("tauten"))
                .and_then(|t| t.get("layer"))
                .and_then(|l| l.as_str());
            name == Some("alder-ui") || layer == Some("app")
        })
        .filter_map(|f| f.parent().map(Path::to_path_buf))
        .filter(|d| d != root)
        .collect()
}

pub fn scan(root: &Path) -> Vec<Finding> {
    let mut files = Vec::new();
    walk(root, &mut files);
    files.sort();
    let roots = rust_roots(root, &files);
    let mut out = Vec::new();
    for f in &files {
        let rel = f.strip_prefix(root).unwrap_or(f);
        let rel_s = rel.to_string_lossy().replace('\\', "/");
        let ext = f.extension().and_then(|e| e.to_str()).unwrap_or("");
        let in_mock = rel_s.starts_with("design/mockups/src/");
        let rust = ext == "rs"
            && roots.iter().any(|r| f.starts_with(r))
            && !rel_s.split('/').any(|p| p == "tests" || p == "tests.rs");
        let css = ext == "css";
        let mock = in_mock && matches!(ext, "html" | "js" | "mjs");
        if !(rust || css || mock) {
            continue;
        }
        let Ok(text) = fs::read_to_string(f) else {
            continue;
        };
        if generated(&text) {
            continue;
        }
        for (line, kind, literal) in scan_text(&text, rust) {
            out.push(Finding {
                file: rel_s.clone(),
                line,
                kind,
                literal,
            });
        }
    }
    out
}

/// Compares findings with the allowlist; the returned lines are the failures.
pub fn judge(findings: &[Finding], allow: &[Entry]) -> Vec<String> {
    let mut by: BTreeMap<(&str, Kind), Vec<&Finding>> = BTreeMap::new();
    for f in findings {
        by.entry((f.file.as_str(), f.kind)).or_default().push(f);
    }
    let mut allowed: BTreeMap<(&str, Kind), usize> = BTreeMap::new();
    let mut failures = Vec::new();
    for e in allow {
        if e.reason.trim().is_empty() {
            failures.push(format!(
                "{} ({}): the allowlist entry has no reason",
                e.file, e.kind
            ));
        }
        if allowed.insert((e.file.as_str(), e.kind), e.count).is_some() {
            failures.push(format!("{} ({}): listed twice", e.file, e.kind));
        }
    }
    for (key, found) in &by {
        let ok = allowed.get(key).copied().unwrap_or(0);
        if found.len() > ok {
            for f in found {
                failures.push(format!(
                    "{}:{}: literal {} `{}` (allowed in this file: {ok}, found {})",
                    f.file,
                    f.line,
                    f.kind,
                    f.literal,
                    found.len()
                ));
            }
        }
    }
    for (key, ok) in &allowed {
        let found = by.get(key).map_or(0, Vec::len);
        if found < *ok {
            failures.push(format!(
                "{} ({}): stale allowlist entry, allows {ok} but found {found}; lower the count to {found} or delete it (the list only shrinks)",
                key.0, key.1
            ));
        }
    }
    failures
}

pub fn run(args: &[String], root: &Path) -> Result<(), Box<dyn Error>> {
    let print = match args {
        [a] if a == "tokens" => false,
        [a, b] if a == "tokens" && b == "--print-allow" => true,
        _ => return Err("usage: cargo xtask taste tokens [--print-allow]".into()),
    };
    let findings = scan(root);
    if print {
        let mut counts: BTreeMap<(&str, Kind), usize> = BTreeMap::new();
        for f in &findings {
            *counts.entry((f.file.as_str(), f.kind)).or_default() += 1;
        }
        for ((file, kind), count) in counts {
            println!(
                "[[allow]]\nfile = \"{file}\"\nkind = \"{kind}\"\ncount = {count}\nreason = \"\"\n"
            );
        }
        return Ok(());
    }
    let allow: Allow = toml::from_str(&fs::read_to_string(root.join("design/taste-allow.toml"))?)?;
    let failures = judge(&findings, &allow.allow);
    for f in &failures {
        println!("{f}");
    }
    if failures.is_empty() {
        println!(
            "taste tokens: {} literal(s), all on the allowlist ({} entries)",
            findings.len(),
            allow.allow.len()
        );
        Ok(())
    } else {
        Err(format!("taste tokens: {} problem(s)", failures.len()).into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(line: &str) -> Vec<(Kind, String)> {
        scan_line(line)
    }

    #[test]
    fn catches_one_of_each_kind() {
        assert_eq!(kinds("color: #B85C2A;"), [(Kind::Colour, "#B85C2A".into())]);
        assert_eq!(
            kinds("a { background: rgba(0, 0, 0, 0.5); }")[0].0,
            Kind::Colour
        );
        assert_eq!(kinds("border-color: red;"), [(Kind::Colour, "red".into())]);
        assert_eq!(kinds("border-radius: 8px;")[0].0, Kind::Radius);
        assert_eq!(
            kinds("transition: opacity 0.2s ease;"),
            [(Kind::Duration, "0.2s".into())]
        );
        assert_eq!(kinds("font-family: Inter, sans-serif;")[0].0, Kind::Font);
    }

    #[test]
    fn leaves_tokens_and_neutral_values() {
        for ok in [
            "color: var(--ink);",
            "background: var(--paper, transparent);",
            "border-radius: var(--r-card);",
            "border-radius: 0;",
            "transition: none;",
            "font-family: var(--font-ui);",
            "color: {};",
            "color: rgba(var(--ink-rgb), 0.5);",
            "<p>&#9650; and href=\"#top\"</p>",
            "format!(\"rgba({}, {}, {}, {:.3})\")",
            "box-shadow: 0 1px var(--shadow);",
        ] {
            assert!(kinds(ok).is_empty(), "{ok}: {:?}", kinds(ok));
        }
    }

    #[test]
    fn rust_skips_comments_and_tests() {
        let src = "// colour #B85C2A here\nlet x = 1;\n#[cfg(test)]\nmod t { const C: &str = \"#B85C2A\"; }\n";
        assert!(scan_text(src, true).is_empty());
        let css = "/* #B85C2A\n   rgb(1,2,3) */ .a { color: var(--ink); }\n";
        assert!(scan_text(css, false).is_empty());
    }

    #[test]
    fn rust_font_names_are_findings() {
        let found = scan_text("let f = \"Inter\";\n", true);
        assert_eq!(found, [(1, Kind::Font, "Inter".into())]);
    }

    #[test]
    fn generated_files_are_skipped() {
        assert!(generated("/* Generated by tools/x.mjs. Do not edit. */\n"));
        assert!(!generated(".a { color: red; }\n"));
    }

    fn finding(file: &str, line: usize) -> Finding {
        Finding {
            file: file.into(),
            line,
            kind: Kind::Colour,
            literal: "#fff".into(),
        }
    }
    fn entry(file: &str, count: usize, reason: &str) -> Entry {
        Entry {
            file: file.into(),
            kind: Kind::Colour,
            count,
            reason: reason.into(),
        }
    }

    #[test]
    fn a_new_finding_fails() {
        let f = [finding("a.css", 1), finding("a.css", 2)];
        assert_eq!(judge(&f, &[entry("a.css", 2, "r")]), Vec::<String>::new());
        assert!(!judge(&f, &[entry("a.css", 1, "r")]).is_empty());
        assert!(!judge(&f, &[]).is_empty());
    }

    #[test]
    fn a_stale_or_unexplained_entry_fails() {
        let f = [finding("a.css", 1)];
        assert!(judge(&f, &[entry("a.css", 2, "r")])[0].contains("stale"));
        assert!(judge(&[], &[entry("gone.css", 1, "r")])[0].contains("stale"));
        assert!(judge(&f, &[entry("a.css", 1, " ")])[0].contains("no reason"));
    }

    #[test]
    fn a_planted_tree_is_scanned_by_scope() {
        let root = std::env::temp_dir().join(format!("taste-plant-{}", std::process::id()));
        let write = |rel: &str, text: &str| {
            let p = root.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, text).unwrap();
        };
        let manifest = |name: &str, layer: &str| {
            format!(
                "[package]\nname = \"{name}\"\n[package.metadata.tauten]\nlayer = \"{layer}\"\n"
            )
        };
        write("crates/an-app/Cargo.toml", &manifest("an-app", "app"));
        write("crates/an-app/src/lib.rs", "const C: &str = \"#B85C2A\";\n");
        write("crates/a-model/Cargo.toml", &manifest("a-model", "model"));
        write(
            "crates/a-model/src/lib.rs",
            "const C: &str = \"#B85C2A\";\n",
        );
        write(
            "x/gen.css",
            "/* Generated by x. Do not edit. */\na { color: #fff; }\n",
        );
        write(
            "x/hand.css",
            "a { border-radius: 8px; transition: all 0.3s; font-family: Inter; }\n",
        );
        write(
            "design/mockups/src/m.html",
            "<div style=\"color: red\"></div>\n",
        );
        let mut found: Vec<_> = scan(&root).into_iter().map(|f| (f.file, f.kind)).collect();
        found.sort();
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(
            found,
            [
                ("crates/an-app/src/lib.rs".to_owned(), Kind::Colour),
                ("design/mockups/src/m.html".to_owned(), Kind::Colour),
                ("x/hand.css".to_owned(), Kind::Radius),
                ("x/hand.css".to_owned(), Kind::Duration),
                ("x/hand.css".to_owned(), Kind::Font),
            ]
        );
    }
}
