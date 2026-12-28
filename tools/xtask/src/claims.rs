//! `cargo xtask claims`: the bookkeeping of `docs/verification.md`. Every claim in its tables
//! (an ID like `F2`, `PS3`, `KB1`, `FH1`, or `R4` in the first cell) must have the state its
//! "How" cell says (FH4: `verification_truthful`):
//!
//! - "Not written ..." or "Planned ...": no test carries the claim's ID.
//! - "Proved ...": must reference an existing proof file under `proofs/`.
//! - "Modelled ...": must reference an existing model file under `models/`.
//! - a claim established by a drill ("the drill" in its first cell) is run by a workflow, not by
//!   a unit test, and is not checked here either.
//! - anything else (property-tested, tested, by construction ...): a test must carry the ID.
//!
//! A test carries an ID when its name starts with the lower-cased ID and an underscore
//! (`f2_no_silent_overwrite`) and it is marked `#[test]`. A test whose name starts with an ID
//! the document does not list is an error too, and so is a test named in backticks in a claim's
//! "How" cell that does not exist, or any backticked/linked `proofs/...` or `models/...` artifact
//! path that does not exist on disk.

use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, PartialEq, Eq)]
pub enum State {
    NotWritten,
    Planned,
    Proved,
    Modelled,
    Drill,
    Tested,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Claim {
    pub id: String,
    pub state: State,
    /// Backticked identifiers in the "How" cell that look like test names of this claim.
    pub named: Vec<String>,
    /// Referenced artifact paths under `proofs/` or `models/` found in the "How" cell.
    pub artifacts: Vec<String>,
}

fn is_id(s: &str) -> bool {
    let letters = s.chars().take_while(char::is_ascii_uppercase).count();
    let digits = &s[letters..];
    (1..=2).contains(&letters) && !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())
}

fn normalize_artifact(raw: &str) -> Option<String> {
    let mut trimmed = raw.trim();
    while let Some(rest) = trimmed
        .strip_prefix("../")
        .or_else(|| trimmed.strip_prefix("./"))
    {
        trimmed = rest;
    }
    let trimmed = trimmed.split('#').next().unwrap_or(trimmed);
    let is_artifact = (trimmed.starts_with("proofs/") && trimmed.len() > "proofs/".len())
        || (trimmed.starts_with("models/") && trimmed.len() > "models/".len());
    if is_artifact && !trimmed.ends_with('/') {
        Some(trimmed.to_owned())
    } else {
        None
    }
}

fn extract_artifacts(how: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut push = |candidate: &str| {
        if let Some(norm) = normalize_artifact(candidate)
            && !out.contains(&norm)
        {
            out.push(norm);
        }
    };
    for token in how.split('`').skip(1).step_by(2) {
        push(token);
    }
    let mut rest = how;
    while let Some(idx) = rest.find("](") {
        rest = &rest[idx + 2..];
        if let Some(end) = rest.find(')') {
            push(&rest[..end]);
            rest = &rest[end + 1..];
        } else {
            break;
        }
    }
    out
}

/// The claims in the document's tables: rows whose first cell starts with an ID.
pub fn parse(doc: &str) -> Vec<Claim> {
    let mut out = Vec::new();
    for line in doc.lines().filter(|l| l.starts_with('|')) {
        let cells: Vec<&str> = line
            .trim()
            .trim_matches('|')
            .split('|')
            .map(str::trim)
            .collect();
        let [first, .., how] = cells.as_slice() else {
            continue;
        };
        let Some(id) = first.split_whitespace().next().filter(|t| is_id(t)) else {
            continue;
        };
        let lower = how.to_ascii_lowercase();
        let state = if lower.starts_with("not written") {
            State::NotWritten
        } else if lower.starts_with("planned") {
            State::Planned
        } else if lower.starts_with("proved") {
            State::Proved
        } else if lower.starts_with("modelled") {
            State::Modelled
        } else if first.to_ascii_lowercase().contains("drill") {
            State::Drill
        } else {
            State::Tested
        };
        let prefix = format!("{}_", id.to_ascii_lowercase());
        let named = how
            .split('`')
            .skip(1)
            .step_by(2)
            .filter(|t| {
                t.starts_with(&prefix)
                    && t.len() > prefix.len()
                    && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            })
            .map(str::to_owned)
            .collect();
        let artifacts = extract_artifacts(how);
        out.push(Claim {
            id: id.to_owned(),
            state,
            named,
            artifacts,
        });
    }
    out
}

const PRIMITIVES: &[&str] = &[
    "u8", "u16", "u32", "u64", "u128", "i8", "i16", "i32", "i64", "i128", "f32", "f64", "x86",
];

/// The ID a test name starts with (`ps3_force_quit` is `PS3`), if it has the shape of one.
pub fn id_of(test: &str) -> Option<String> {
    let (head, _) = test.split_once('_')?;
    let letters = head.chars().take_while(char::is_ascii_lowercase).count();
    let ok = (1..=2).contains(&letters)
        && head.len() > letters
        && head[letters..].chars().all(|c| c.is_ascii_digit())
        && !PRIMITIVES.contains(&head);
    ok.then(|| head.to_ascii_uppercase())
}

/// Names of the `#[test]` functions in a Rust source text.
pub fn tests_in(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let t = line.trim_start();
        let Some(rest) = t.strip_prefix("fn ") else {
            continue;
        };
        let name: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        // The attributes directly above the function (and doc comments between them).
        let marked = lines[..i]
            .iter()
            .rev()
            .map(|l| l.trim_start())
            .take_while(|l| l.starts_with("#[") || l.starts_with("//") || l.is_empty())
            .any(|l| l.starts_with("#[test]") || l.contains("::test]"));
        if marked && !name.is_empty() {
            out.push(name);
        }
    }
    out
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            if !matches!(
                e.file_name().to_string_lossy().as_ref(),
                "target" | "node_modules" | ".git"
            ) {
                walk(&p, out);
            }
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// Test names by file, for every Rust file under `crates/`, `shell/`, `services/`, `apps/`, and
/// `tools/`.
fn workspace_tests(root: &Path) -> BTreeMap<String, String> {
    let mut files = Vec::new();
    for d in ["crates", "shell", "services", "apps", "tools"] {
        walk(&root.join(d), &mut files);
    }
    files.sort();
    let mut out = BTreeMap::new();
    for f in files {
        if let Ok(text) = fs::read_to_string(&f) {
            let rel = f
                .strip_prefix(root)
                .unwrap_or(&f)
                .to_string_lossy()
                .into_owned();
            for t in tests_in(&text) {
                out.entry(t).or_insert_with(|| rel.clone());
            }
        }
    }
    out
}

/// The failures, one line each.
pub fn check(claims: &[Claim], tests: &BTreeSet<String>, root: &Path) -> Vec<String> {
    let mut failures = Vec::new();
    let mut listed = BTreeSet::new();
    for c in claims {
        if !listed.insert(c.id.as_str()) {
            failures.push(format!("{}: listed twice", c.id));
        }
        let prefix = format!("{}_", c.id.to_ascii_lowercase());
        let have = tests.iter().any(|t| t.starts_with(&prefix));
        match c.state {
            State::Tested if !have => failures.push(format!(
                "{}: says it is tested, but no test is named `{prefix}...` (write one, or mark the claim \"Not written\")",
                c.id
            )),
            State::NotWritten if have => failures.push(format!(
                "{}: says \"Not written\", but a test named `{prefix}...` exists (mark its true state)",
                c.id
            )),
            State::Planned if have => failures.push(format!(
                "{}: says \"Planned\", but a test named `{prefix}...` exists (mark its true state)",
                c.id
            )),
            State::Proved if !c.artifacts.iter().any(|a| a.starts_with("proofs/")) => {
                failures.push(format!(
                    "{}: marked Proved, but does not reference an existing proof file under `proofs/`",
                    c.id
                ));
            }
            State::Modelled if !c.artifacts.iter().any(|a| a.starts_with("models/")) => {
                failures.push(format!(
                    "{}: marked Modelled, but does not reference an existing model file under `models/`",
                    c.id
                ));
            }
            _ => {}
        }
        for art in &c.artifacts {
            if !root.join(art).is_file() {
                failures.push(format!(
                    "{}: references artifact `{art}`, which does not exist",
                    c.id
                ));
            }
        }
        for n in &c.named {
            if !tests.contains(n) {
                failures.push(format!(
                    "{}: names the test `{n}`, which does not exist",
                    c.id
                ));
            }
        }
    }
    for t in tests {
        if let Some(id) = id_of(t)
            && !listed.contains(id.as_str())
        {
            failures.push(format!(
                "test `{t}`: {id} is not a claim in docs/verification.md"
            ));
        }
    }
    failures
}

pub fn run(args: &[String], root: &Path) -> Result<(), Box<dyn Error>> {
    if !args.is_empty() {
        return Err("usage: cargo xtask claims".into());
    }
    let doc = fs::read_to_string(root.join("docs/verification.md"))?;
    let claims = parse(&doc);
    let found = workspace_tests(root);
    let names: BTreeSet<String> = found.keys().cloned().collect();
    let failures = check(&claims, &names, root);
    for f in &failures {
        println!("{f}");
    }
    let count = |s: State| claims.iter().filter(|c| c.state == s).count();
    if failures.is_empty() {
        println!(
            "claims: {} listed; {} with tests, {} proved, {} modelled, {} planned, {} drill, {} not written",
            claims.len(),
            count(State::Tested),
            count(State::Proved),
            count(State::Modelled),
            count(State::Planned),
            count(State::Drill),
            count(State::NotWritten)
        );
        Ok(())
    } else {
        Err(format!("claims: {} problem(s)", failures.len()).into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempRoot(PathBuf);

    impl TempRoot {
        fn new(label: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("alder-xtask-claims-{label}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("create temp root");
            Self(dir)
        }

        fn write(&self, rel: &str, text: &str) {
            let p = self.0.join(rel);
            if let Some(parent) = p.parent() {
                fs::create_dir_all(parent).expect("create parent");
            }
            fs::write(p, text).expect("write fixture");
        }
    }

    impl Drop for TempRoot {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const DOC: &str = "| Claim | Statement | How |
| --- | --- | --- |
| F1 `plan_total` | x | Property-tested (`f1_plan_total`) |
| F2 `no_overwrite` | x | Not written |
| U1 `verify` | x | Proved (`proofs/u1.lean`) |
| U2 `known_good` | x | Modelled (`models/update-rollback.tla`) |
| U7 the drill | x | Tested on a real image |
| T1 contrast | x | Tested over the tokens |
| PS3 `gate` | x | By construction |
| E4 `converge` | x | Planned (Lean 4) |
| The round trip | x | Tested in CI |
| Area | Today |
";

    fn set(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn parses_ids_states_and_named_tests() {
        let c = parse(DOC);
        let ids: Vec<_> = c.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["F1", "F2", "U1", "U2", "U7", "T1", "PS3", "E4"]);
        assert_eq!(c[0].named, ["f1_plan_total"]);
        assert_eq!(c[2].artifacts, ["proofs/u1.lean"]);
        assert_eq!(c[3].artifacts, ["models/update-rollback.tla"]);
        let states: Vec<_> = c.iter().map(|c| &c.state).collect();
        assert_eq!(
            states,
            [
                &State::Tested,
                &State::NotWritten,
                &State::Proved,
                &State::Modelled,
                &State::Drill,
                &State::Tested,
                &State::Tested,
                &State::Planned,
            ]
        );
    }

    #[test]
    fn a_consistent_document_passes() {
        let root = TempRoot::new("consistent");
        root.write("proofs/u1.lean", "-- ok\n");
        root.write("models/update-rollback.tla", "---- MODULE m ----\n====\n");
        let c = parse(DOC);
        assert_eq!(
            check(
                &c,
                &set(&["f1_plan_total", "t1_contrast", "ps3_gate_ok"]),
                &root.0
            ),
            Vec::<String>::new()
        );
    }

    #[test]
    fn planted_mismatches_fail() {
        let root = TempRoot::new("mismatches");
        root.write("proofs/u1.lean", "-- ok\n");
        root.write("models/update-rollback.tla", "---- MODULE m ----\n====\n");
        let c = parse(DOC);
        // Tested with no test.
        let f = check(&c, &set(&["f1_plan_total", "ps3_gate"]), &root.0);
        assert!(f.iter().any(|l| l.starts_with("T1:")), "{f:?}");
        // Not written, but a test exists.
        let f = check(
            &c,
            &set(&["f1_plan_total", "t1_x", "ps3_x", "f2_x"]),
            &root.0,
        );
        assert!(f.iter().any(|l| l.starts_with("F2:")), "{f:?}");
        // A test with an ID the document does not list.
        let f = check(
            &c,
            &set(&["f1_plan_total", "t1_x", "ps3_x", "f9_x"]),
            &root.0,
        );
        assert!(f.iter().any(|l| l.contains("F9 is not a claim")), "{f:?}");
        // A named test that is missing.
        let f = check(&c, &set(&["t1_x", "ps3_x", "f1_other"]), &root.0);
        assert!(
            f.iter()
                .any(|l| l.contains("`f1_plan_total`, which does not exist")),
            "{f:?}"
        );
    }

    #[test]
    fn fh4_verification_truthful_rejects_missing_proof_artifact() {
        let root = TempRoot::new("fh4");
        let unbacked = "| Claim | Statement | How |
| --- | --- | --- |
| P1 `reset_keeps_home` | x | Proved |
| P2 `delete_needs_permit` | x | Proved (`proofs/missing.lean`) |
| U1 `verify` | x | Modelled |
| U2 `known_good` | x | Modelled (`models/missing.tla`) |
";
        let claims = parse(unbacked);
        let failures = check(&claims, &BTreeSet::new(), &root.0);
        assert!(
            failures
                .iter()
                .any(|l| l.starts_with("P1:") && l.contains("proofs/")),
            "{failures:?}"
        );
        assert!(
            failures
                .iter()
                .any(|l| l.starts_with("P2:") && l.contains("proofs/missing.lean")),
            "{failures:?}"
        );
        assert!(
            failures
                .iter()
                .any(|l| l.starts_with("U1:") && l.contains("models/")),
            "{failures:?}"
        );
        assert!(
            failures
                .iter()
                .any(|l| l.starts_with("U2:") && l.contains("models/missing.tla")),
            "{failures:?}"
        );

        // Once the referenced artifacts actually exist under `proofs/` and `models/`, they pass.
        root.write("proofs/real.lean", "-- theorem\n");
        root.write("models/real.tla", "---- MODULE real ----\n====\n");
        let backed = "| Claim | Statement | How |
| --- | --- | --- |
| P1 `reset_keeps_home` | x | Proved (`proofs/real.lean`) |
| U2 `known_good` | x | Modelled (`models/real.tla`) |
";
        assert_eq!(
            check(&parse(backed), &BTreeSet::new(), &root.0),
            Vec::<String>::new()
        );
    }

    #[test]
    fn primitive_type_names_are_not_ids() {
        assert_eq!(id_of("u8_roundtrip"), None);
        assert_eq!(id_of("f64_nan"), None);
        assert_eq!(id_of("ps3_force"), Some("PS3".into()));
        assert_eq!(id_of("parses_it"), None);
    }

    #[test]
    fn finds_marked_tests_only() {
        let src = "#[test]\nfn f1_a() {}\nfn f2_helper() {}\nproptest! {\n    #[test]\n    fn f3_b(x in 0..1) {}\n}\n";
        assert_eq!(tests_in(src), ["f1_a", "f3_b"]);
    }
}
