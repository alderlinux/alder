//! `cargo xtask logging`: where a workspace source file prints instead of logging.
//!
//! Alder logs through `alder-log` (`tracing`, to the journal). `println!`, `print!`, `eprintln!`,
//! `eprint!` and `dbg!` are for command-line entry points only, which are listed in
//! `tools/xtask/print-allowed.toml` and nowhere else. This reports every other use. It reports
//! only (exit 0); `--deny` makes a finding an error, and CI passes it (#474).

use serde::Deserialize;
use std::{error::Error, fs, path::Path};

#[derive(Deserialize)]
struct Allowed {
    /// Path prefixes, relative to the workspace root, where printing is the job.
    allowed: Vec<String>,
}

const MACROS: [&str; 5] = ["println!", "print!", "eprintln!", "eprint!", "dbg!"];

/// One use of a printing macro.
pub struct Site {
    pub file: String,
    pub line: usize,
    pub text: String,
}

/// Whether `line` (a source line) uses a printing macro outside a comment.
fn prints(line: &str) -> bool {
    let code = line.trim_start();
    if code.starts_with("//") {
        return false;
    }
    MACROS.iter().any(|m| {
        code.match_indices(m).any(|(at, _)| {
            // `eprintln!` contains `println!`: only a macro name that starts at a word boundary.
            code.get(..at)
                .and_then(|before| before.chars().next_back())
                .is_none_or(|c| !(c.is_alphanumeric() || c == '_'))
        })
    })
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
        } else if rel.ends_with(".rs") && !allowed.iter().any(|a| rel.starts_with(a.as_str())) {
            for (n, text) in fs::read_to_string(&path)?.lines().enumerate() {
                if prints(text) {
                    out.push(Site {
                        file: rel.clone(),
                        line: n.saturating_add(1),
                        text: text.trim().to_owned(),
                    });
                }
            }
        }
    }
    Ok(())
}

/// Every printing site under `crates/`, `apps/` and `tools/` that the allow list does not cover.
pub fn find(root: &Path) -> Result<Vec<Site>, Box<dyn Error>> {
    let list: Allowed = toml::from_str(&fs::read_to_string(
        root.join("tools/xtask/print-allowed.toml"),
    )?)?;
    let mut sites = Vec::new();
    for top in ["crates", "shell", "services", "apps", "tools"] {
        walk(&root.join(top), root, &list.allowed, &mut sites)?;
    }
    Ok(sites)
}

#[cfg(test)]
mod tests {
    use super::prints;

    #[test]
    fn finds_macros_and_not_words_or_comments() {
        assert!(prints("    eprintln!(\"x\");"));
        assert!(prints("println!(\"x\")"));
        assert!(prints("let v = dbg!(x);"));
        assert!(prints("|_, name| eprintln!(\"{name}\"),"));
        assert!(!prints("    // eprintln!(\"x\");"));
        assert!(!prints("fn my_println!(x)"));
        assert!(!prints("let s = format!(\"x\");"));
    }
}
