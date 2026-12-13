//! `cargo xtask fixtures [--deny]` (#336): the strings a fixture shows must be in the mockup it
//! names. A fixture typed from memory drifts from the picture; this makes the copy checkable.
//! Warning first: it reports and exits 0 unless `--deny` is given.
//!
//! `tools/xtask/fixture-mockups.toml` maps each `apps/*/model/src/fixtures.rs` to its mockup
//! sources. Checked: every string literal that looks like display text (it has a letter, and is
//! not a path, a format string, a `match` arm or a module path), and every non-empty line of a
//! file the fixtures `include_str!`.

use serde::Deserialize;
use std::error::Error;
use std::fs;
use std::path::Path;

#[derive(Deserialize)]
struct Manifest {
    #[serde(default)]
    fixture: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    file: String,
    #[serde(default)]
    mockup: Vec<String>,
    /// Why this fixture copies no mockup.
    none: Option<String>,
    #[serde(default)]
    ignore: Vec<String>,
}

/// A string in a fixture that the mockup does not contain.
#[derive(Debug, PartialEq, Eq)]
pub struct Finding {
    pub file: String,
    pub line: usize,
    pub text: String,
}

/// The string literals of `source` that are display text, with their lines. Comments, `match`
/// arms and obvious non-text (paths, format strings, `Type::path`) are left out.
pub fn literals(source: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    for (i, raw) in source.lines().enumerate() {
        let line = raw.trim_start();
        if line.starts_with("//") || raw.contains("=>") {
            continue;
        }
        let mut chars = raw.chars().peekable();
        let mut text = String::new();
        let mut inside = false;
        while let Some(c) = chars.next() {
            if !inside {
                if c == '/' && chars.peek() == Some(&'/') {
                    break;
                }
                inside = c == '"';
                text.clear();
            } else if c == '\\' {
                match chars.next() {
                    Some('n') => text.push('\n'),
                    Some(other) => text.push(other),
                    None => {}
                }
            } else if c == '"' {
                inside = false;
                if display(&text) {
                    out.push((i + 1, text.clone()));
                }
            } else {
                text.push(c);
            }
        }
    }
    out
}

fn display(text: &str) -> bool {
    text.chars().any(char::is_alphabetic)
        && text.chars().count() >= 2
        && !text.starts_with('/')
        && !text.contains(['{', '}'])
        && !text.contains("::")
        && !text.ends_with(".md")
        && !text.ends_with(".rs")
}

/// The file names the fixtures read with `include_str!`.
pub fn includes(source: &str) -> Vec<String> {
    source
        .match_indices("include_str!(\"")
        .filter_map(|(at, m)| {
            let rest = &source[at + m.len()..];
            rest.find('"').map(|end| rest[..end].to_owned())
        })
        .collect()
}

/// A mockup's text says `needle`, allowing for the quotes a script escapes.
fn says(mockup: &str, needle: &str) -> bool {
    mockup.contains(needle) || mockup.contains(&needle.replace('\'', "\\'"))
}

/// What of `source` (and its included text) the mockup does not say.
pub fn missing(
    file: &str,
    source: &str,
    included: &[(String, String)],
    mockup: &str,
    ignore: &[String],
) -> Vec<Finding> {
    let mut out = Vec::new();
    for (line, text) in literals(source) {
        if !ignore.contains(&text) && !says(mockup, &text) {
            out.push(Finding {
                file: file.to_owned(),
                line,
                text,
            });
        }
    }
    for (name, body) in included {
        for (i, line) in body.lines().enumerate() {
            if !line.trim().is_empty() && !says(mockup, line) {
                out.push(Finding {
                    file: format!("{name} (included by {file})"),
                    line: i + 1,
                    text: line.to_owned(),
                });
            }
        }
    }
    out
}

/// Fixture files that name more than the empty fixture but have no entry in the manifest.
fn unlisted(root: &Path, listed: &[String]) -> Result<Vec<String>, Box<dyn Error>> {
    let mut out = Vec::new();
    let Ok(apps) = fs::read_dir(root.join("apps")) else {
        return Ok(out);
    };
    for app in apps {
        let relative = format!(
            "apps/{}/model/src/fixtures.rs",
            app?.file_name().to_string_lossy()
        );
        let Ok(source) = fs::read_to_string(root.join(&relative)) else {
            continue;
        };
        let more = source.lines().any(|l| {
            let l = l.trim();
            l.contains("=>") && l.starts_with('"') && !l.starts_with("\"empty\"")
        });
        if more && !listed.contains(&relative) {
            out.push(relative);
        }
    }
    out.sort();
    Ok(out)
}

pub fn run(flags: &[String], root: &Path) -> Result<(), Box<dyn Error>> {
    let deny = match flags {
        [] => false,
        [flag] if flag == "--deny" => true,
        _ => return Err("usage: cargo xtask fixtures [--deny]".into()),
    };
    let manifest: Manifest = toml::from_str(&fs::read_to_string(
        root.join("tools/xtask/fixture-mockups.toml"),
    )?)?;
    let mut warnings = 0usize;
    for entry in &manifest.fixture {
        if entry.none.is_some() {
            continue;
        }
        let source = fs::read_to_string(root.join(&entry.file))?;
        let mut mockup = String::new();
        for path in &entry.mockup {
            match fs::read_to_string(root.join(path)) {
                Ok(text) => mockup.push_str(&text),
                Err(e) => {
                    println!(
                        "{}: the mockup source {path} cannot be read: {e}",
                        entry.file
                    );
                    warnings += 1;
                }
            }
        }
        let dir = Path::new(&entry.file).parent().unwrap_or(Path::new(""));
        let mut included = Vec::new();
        for name in includes(&source) {
            let path = dir.join(&name);
            included.push((
                path.to_string_lossy().replace('\\', "/"),
                fs::read_to_string(root.join(&path))?,
            ));
        }
        for f in missing(&entry.file, &source, &included, &mockup, &entry.ignore) {
            println!(
                "{}:{}: {:?} is not in {}",
                f.file,
                f.line,
                f.text,
                entry.mockup.join(", ")
            );
            warnings += 1;
        }
    }
    let listed: Vec<String> = manifest.fixture.iter().map(|e| e.file.clone()).collect();
    for file in unlisted(root, &listed)? {
        println!(
            "{file}: names fixtures but tools/xtask/fixture-mockups.toml has no entry (add its mockup, or `none = \"reason\"`)"
        );
        warnings += 1;
    }
    println!(
        "{warnings} fixture string(s) not found in their mockup{}",
        if deny { "" } else { "; reporting only" }
    );
    if deny && warnings > 0 {
        return Err("fixtures differ from their mockups".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_text_is_found_and_the_rest_is_not() {
        let source = "\
//! \"a comment\"
let a = Text::new(\"hugo server\");
let b = Path::parse(&format!(\"/home/{name}\"));
\"empty\" => Some(empty()),
let c = IconName::new(\"lock\");
let d = Monogram::new('U'); // \"trailing\"
let e = \"12\";
";
        let found: Vec<String> = literals(source).into_iter().map(|(_, t)| t).collect();
        assert_eq!(found, ["hugo server", "lock"]);
    }

    #[test]
    fn a_string_the_mockup_lacks_is_reported_with_its_line() {
        let source = "x(\"work\");\nx(\"wrok\");\n";
        let found = missing("f.rs", source, &[], "tabs: [{ g: 'work' }]", &[]);
        assert_eq!(
            found,
            [Finding {
                file: "f.rs".into(),
                line: 2,
                text: "wrok".into()
            }]
        );
        assert!(missing("f.rs", source, &[], "work wrok", &[]).is_empty());
        assert!(missing("f.rs", source, &[], "work", &["wrok".to_owned()]).is_empty());
    }

    #[test]
    fn an_included_text_is_checked_line_by_line() {
        let included = [("n.md".to_owned(), "# Title\n\nbody\n".to_owned())];
        let found = missing("f.rs", "", &included, "'# Title',", &[]);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].line, found[0].text.as_str()), (3, "body"));
    }

    #[test]
    fn escaped_quotes_in_a_script_still_match() {
        assert!(says("'it\\'s here'", "it's here"));
        assert_eq!(includes("include_str!(\"a.md\")"), ["a.md"]);
    }
}
