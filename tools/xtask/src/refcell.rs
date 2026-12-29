//! `cargo xtask refcell`: finds `RefCell` borrows held in `if let`, `while let`, or `for`
//! scrutinees across bodies that may re-enter the same `RefCell` (#1480, #1486).
//!
//! In Rust, a temporary `Ref` or `RefMut` created inside the scrutinee of `if let` (including
//! let-chains), `while let`, or `for` stays alive until the end of the body — even when the
//! scrutinee already extracted an owned or `Copy` value via `.take()`, `.clone()`, `.upgrade()`,
//! or a getter. If the body calls a GTK widget setter, signal emitter, closure, or method on
//! `self` that re-borrows the same `RefCell`, the process aborts with `BorrowMutError`.
//!
//! Clippy's `significant_drop_in_scrutinee` does not catch this because `std::cell::Ref` and
//! `RefMut` are not marked `#[clippy::has_significant_drop]`, and `await_holding_refcell_ref`
//! only checks across `.await` points.
//!
//! Audited crates must have zero findings; crates not yet audited or verified non-re-entrant
//! non-`Clone` edge handles are listed in `tools/xtask/refcell-allowed.toml`. Use `--deny` to
//! fail on findings and `--all` to list every site including allowlisted paths.

use serde::Deserialize;
use std::{error::Error, fs, path::Path};

#[derive(Deserialize)]
struct Allowed {
    /// Path prefixes, relative to the workspace root, excluded from default/deny reports.
    allowed: Vec<String>,
}

/// One `RefCell` borrow held in a scrutinee.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Site {
    pub file: String,
    pub line: usize,
    pub text: String,
}

fn is_test_file(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name == "tests.rs"
        || name.ends_with("_tests.rs")
        || name.starts_with("conformance")
        || path.split('/').any(|part| part == "tests")
}

/// Strips a `//` line comment, ignoring `//` inside string literals.
fn strip_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_str = false;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && in_str {
            i = i.saturating_add(2);
            continue;
        }
        if bytes[i] == b'"' {
            in_str = !in_str;
        } else if !in_str && bytes[i] == b'/' && bytes.get(i.saturating_add(1)) == Some(&b'/') {
            return &line[..i];
        }
        i = i.saturating_add(1);
    }
    line
}

/// Whether `text` contains a word-bounded `.borrow(` or `.borrow_mut(` (not `try_borrow*`).
fn has_panicking_borrow(text: &str) -> bool {
    for needle in [".borrow(", ".borrow_mut("] {
        if text.contains(needle) {
            return true;
        }
    }
    // Also handle multiline `.borrow(\n` or `.borrow_mut(\n` already joined, or spaces before `(`.
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    compact.contains(".borrow()") || compact.contains(".borrow_mut()")
}

/// Whether `code` starts an `if let`, `while let`, or `for ... in` header (or `&& let` chain).
fn starts_scrutinee(code: &str) -> bool {
    let trimmed = code.trim_start();
    if trimmed.is_empty() {
        return false;
    }
    for kw in ["if let ", "while let ", "else if let ", "for "] {
        if trimmed.starts_with(kw) {
            return true;
        }
    }
    // `let x = if let ...` or `&& let ...`
    trimmed.contains(" if let ")
        || trimmed.contains(" while let ")
        || trimmed.starts_with("&& let ")
}

/// Returns true if a single-statement body obviously cannot re-enter (`return ...;` or atomic
/// `.store(...)` or `.retain(...)` without calling external code).
fn is_trivial_body(body: &str) -> bool {
    let stmts: Vec<&str> = body
        .lines()
        .map(strip_comment)
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let [only] = stmts.as_slice() else {
        return false;
    };
    only.starts_with("return ")
        || *only == "return;"
        || only.contains(".store(")
        || only.contains(".retain(")
}

/// Scans one Rust source file's text for `if let` / `while let` / `for` scrutinees that hold a
/// `RefCell::borrow()` or `borrow_mut()` across a non-trivial body.
pub fn scan_text(file: &str, text: &str) -> Vec<Site> {
    let lines: Vec<&str> = text.lines().collect();
    let mut sites = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let raw = lines[i];
        // Test modules come last in this workspace.
        if raw.starts_with("#[cfg(test)]") || raw.starts_with("#[cfg(all(test") {
            break;
        }
        let code = strip_comment(raw);
        if !starts_scrutinee(code) {
            i = i.saturating_add(1);
            continue;
        }
        // Collect the scrutinee header up to its opening `{` at paren/bracket depth 0.
        let start = i;
        let mut header = String::new();
        let mut depth: usize = 0;
        let mut brace_line = None;
        let mut j = i;
        let limit = lines.len().min(i.saturating_add(16));
        while j < limit {
            let line_code = strip_comment(lines[j]);
            if j > i {
                header.push(' ');
            }
            let mut hit_brace = false;
            for ch in line_code.chars() {
                match ch {
                    '(' | '[' => {
                        depth = depth.saturating_add(1);
                        header.push(ch);
                    }
                    ')' | ']' => {
                        depth = depth.saturating_sub(1);
                        header.push(ch);
                    }
                    '{' if depth == 0 => {
                        hit_brace = true;
                        break;
                    }
                    _ => header.push(ch),
                }
            }
            if hit_brace {
                brace_line = Some(j);
                break;
            }
            j = j.saturating_add(1);
        }
        let Some(open_idx) = brace_line else {
            i = i.saturating_add(1);
            continue;
        };
        if has_panicking_borrow(&header) {
            // Collect the block body (bounded) to filter trivial non-re-entrant single statements.
            let mut body = String::new();
            let mut brace_depth: usize = 1;
            let mut k = open_idx.saturating_add(1);
            let body_limit = lines.len().min(open_idx.saturating_add(32));
            while k < body_limit && brace_depth > 0 {
                let c = strip_comment(lines[k]);
                for ch in c.chars() {
                    if ch == '{' {
                        brace_depth = brace_depth.saturating_add(1);
                    } else if ch == '}' {
                        brace_depth = brace_depth.saturating_sub(1);
                    }
                }
                if brace_depth > 0 {
                    body.push_str(c);
                    body.push('\n');
                }
                k = k.saturating_add(1);
            }
            if !is_trivial_body(&body) {
                sites.push(Site {
                    file: file.to_owned(),
                    line: start.saturating_add(1),
                    text: lines[start].trim().to_owned(),
                });
            }
        }
        i = open_idx.saturating_add(1);
    }
    sites
}

fn walk(
    dir: &Path,
    root: &Path,
    allowed: &[String],
    out: &mut Vec<Site>,
) -> Result<(), Box<dyn Error>> {
    let mut entries: Vec<_> = fs::read_dir(dir)?.collect::<Result<_, _>>()?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        let rel = path
            .strip_prefix(root)?
            .to_string_lossy()
            .replace('\\', "/");
        if path.is_dir() {
            if matches!(
                entry.file_name().to_str(),
                Some("target" | "tests" | ".git")
            ) {
                continue;
            }
            walk(&path, root, allowed, out)?;
        } else if rel.ends_with(".rs")
            && !is_test_file(&rel)
            && !allowed.iter().any(|a| rel.starts_with(a.as_str()))
        {
            let text = fs::read_to_string(&path)?;
            out.extend(scan_text(&rel, &text));
        }
    }
    Ok(())
}

/// Every scrutinee `RefCell` borrow site under `crates/`, `shell/`, `services/`, `apps/`, and
/// `tools/` that is not covered by `tools/xtask/refcell-allowed.toml` (or all sites if
/// `ignore_allowed` is true).
pub fn find(root: &Path, ignore_allowed: bool) -> Result<Vec<Site>, Box<dyn Error>> {
    let allowed = if ignore_allowed {
        Vec::new()
    } else {
        let list: Allowed = toml::from_str(&fs::read_to_string(
            root.join("tools/xtask/refcell-allowed.toml"),
        )?)?;
        list.allowed
    };
    let mut sites = Vec::new();
    for top in ["crates", "shell", "services", "apps", "tools"] {
        let dir = root.join(top);
        if dir.is_dir() {
            walk(&dir, root, &allowed, &mut sites)?;
        }
    }
    Ok(sites)
}

#[cfg(test)]
mod tests {
    use super::scan_text;

    #[test]
    fn catches_if_let_while_let_for_and_let_chain_borrows() {
        let src = r#"
fn bad(this: &Ui) {
    if let Some(id) = this.state.borrow().id_of(&path) {
        this.select(id);
    }
    if let Some(dialog) = closer.borrow_mut().take() {
        dialog.force_close();
    }
    if let Some(ui) = weak.upgrade()
        && let Some(s) = ui.quick.borrow().as_ref()
    {
        s.query(&ui);
    }
    while let Some(item) = queue.borrow_mut().pop() {
        handle(item);
    }
    for stack in this.stacks.borrow().iter() {
        add_picture(stack);
    }
}
"#;
        let found = scan_text("app.rs", src);
        let lines: Vec<usize> = found.iter().map(|s| s.line).collect();
        assert_eq!(lines, vec![3, 6, 9, 14, 17], "{found:?}");
    }

    #[test]
    fn allows_extracted_locals_try_borrow_trivial_bodies_comments_and_tests() {
        let src = r#"
fn good(this: &Ui) {
    // if let Some(id) = this.state.borrow().id_of(&path) {
    let id = this.state.borrow().id_of(&path);
    if let Some(id) = id {
        this.select(id);
    }
    let dialog = closer.borrow_mut().take();
    if let Some(dialog) = dialog {
        dialog.force_close();
    }
    if let Ok(mut s) = this.state.try_borrow_mut() {
        s.flag = true;
    }
    if let Some(pending) = this.pending.borrow().as_ref() {
        pending.cancelled.store(true, Ordering::Release);
    }
    if let Some(reason) = refusal(&this.list.borrow()) {
        return Err(reason);
    }
}

#[cfg(test)]
mod tests {
    fn in_test() {
        if let Some(x) = cell.borrow().as_ref() {
            do_thing(x);
        }
    }
}
"#;
        let found = scan_text("app.rs", src);
        assert!(found.is_empty(), "{found:?}");
    }
}
