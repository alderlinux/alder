//! R7 `one_owner`, the rest of it: who may make a permit, and who owns a generated file.
//!
//! A permit (`DeletePermit`, `OverwritePermit`, `ForceQuitPermit`, `ReplacePermit`, ...) is proof
//! that the user answered a specific question, and only the dialog may make one. The compiler
//! cannot close that across crates, since each constructor is public. So `rings.toml` `[permit]`
//! lists every constructor with the modules (source files) allowed to name it and the reason, and
//! this check fails for
//!
//! - a non-test use of a listed constructor in any other file, and
//! - a public constructor of a type named `*Permit` that the table does not list.
//!
//! `[generated]` names an owning crate for each generated file or folder of generated files, and
//! fails for a path that is not there or an owner that is not a crate of the workspace.
//!
//! Persisted shapes are not checked: the lock file they would be checked against
//! (`tauten-persisted.lock`) does not exist yet.
//!
//! The scan is textual, like `spawn`: test code is exempt (files named `tests.rs`, `*_tests.rs`,
//! `conformance*.rs`, anything under `tests/`, and everything after a `#[cfg(test)]` line).

use serde::Deserialize;
use std::collections::BTreeMap;
use std::{error::Error, fs, path::Path};

/// One permit constructor: where it may be named, and why.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub modules: Vec<String>,
    // Read by people, in `rings.toml`; the check does not use it.
    #[expect(dead_code, reason = "read by people in rings.toml, not by the check")]
    pub reason: String,
}

#[derive(Deserialize)]
struct Rings {
    #[serde(default)]
    permit: BTreeMap<String, Rule>,
    #[serde(default)]
    generated: BTreeMap<String, String>,
}

/// A source file: its path from the workspace root and its text.
pub struct Source {
    pub path: String,
    pub text: String,
}

fn is_test_file(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name == "tests.rs"
        || name.ends_with("_tests.rs")
        || name.starts_with("conformance")
        || path.split('/').any(|part| part == "tests")
}

/// The non-test lines of a source, with their numbers.
fn code_lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.lines()
        .enumerate()
        .take_while(|(_, l)| !l.starts_with("#[cfg(test)]"))
        .filter(|(_, l)| !l.trim_start().starts_with("//"))
        .map(|(n, l)| (n.saturating_add(1), l))
}

/// The `Type::constructor` names a file makes public: associated functions of an `impl *Permit`
/// that return the permit (or an `Option` of it), and the variants of a `pub enum *Permit`.
fn public_constructors(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut inside: Option<(String, bool)> = None; // (type, it is an enum)
    for (_, line) in code_lines(text) {
        if let Some((ty, is_enum)) = &inside {
            if line.starts_with('}') {
                inside = None;
                continue;
            }
            let t = line.trim_start();
            if *is_enum {
                let indent = line.len().saturating_sub(t.len());
                let name: String = t
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect();
                if indent == 4 && name.chars().next().is_some_and(char::is_uppercase) {
                    found.push(format!("{ty}::{name}"));
                }
            } else if let Some(rest) = t.strip_prefix("pub ") {
                let rest = rest
                    .trim_start_matches("const ")
                    .trim_start_matches("unsafe ");
                if let Some(sig) = rest.strip_prefix("fn ") {
                    let name: String = sig
                        .chars()
                        .take_while(|c| c.is_alphanumeric() || *c == '_')
                        .collect();
                    let returns = sig.split("->").nth(1).unwrap_or("");
                    if returns.contains("Self") || returns.contains(ty.as_str()) {
                        found.push(format!("{ty}::{name}"));
                    }
                }
            }
            continue;
        }
        let t = line.trim_end();
        let word = |s: &str| -> String {
            s.chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect()
        };
        if let Some(rest) = t.strip_prefix("impl ") {
            let ty = word(rest);
            if ty.ends_with("Permit") && t.ends_with('{') && !rest.contains(" for ") {
                inside = Some((ty, false));
            }
        } else if let Some(rest) = t.strip_prefix("pub enum ") {
            let ty = word(rest);
            if ty.ends_with("Permit") && t.ends_with('{') {
                inside = Some((ty, true));
            }
        }
    }
    found
}

/// Whether `line` names `constructor` (`Type::name`) as a path.
fn names(line: &str, constructor: &str) -> bool {
    line.match_indices(constructor).any(|(at, _)| {
        let before = line.get(..at).and_then(|b| b.chars().next_back());
        let after = line
            .get(at.saturating_add(constructor.len())..)
            .and_then(|a| a.chars().next());
        !before.is_some_and(|c| c.is_alphanumeric() || c == '_')
            && !after.is_some_and(|c| c.is_alphanumeric() || c == '_')
    })
}

/// The findings for `sources` under the `[permit]` table.
pub fn scan(rules: &BTreeMap<String, Rule>, sources: &[Source]) -> Vec<String> {
    let mut out = Vec::new();
    for src in sources.iter().filter(|s| !is_test_file(&s.path)) {
        for ctor in public_constructors(&src.text) {
            if !rules.contains_key(&ctor) {
                out.push(format!(
                    "R7 one_owner: {ctor} ({}) is a public permit constructor that `[permit]` does not list",
                    src.path
                ));
            }
        }
        for (ctor, rule) in rules {
            if rule.modules.contains(&src.path) {
                continue;
            }
            for (n, line) in code_lines(&src.text) {
                if names(line, ctor) {
                    out.push(format!(
                        "R7 one_owner: {ctor} is named in {}:{n}, which `[permit]` does not allow",
                        src.path
                    ));
                }
            }
        }
    }
    for (ctor, rule) in rules {
        for m in &rule.modules {
            if !sources.iter().any(|s| s.path == *m) {
                out.push(format!(
                    "R7 one_owner: [permit] {ctor} allows {m}, which is not a source file"
                ));
            }
        }
    }
    out
}

fn collect(dir: &Path, root: &Path, out: &mut Vec<Source>) -> Result<(), Box<dyn Error>> {
    let mut entries: Vec<_> = fs::read_dir(dir)?.collect::<Result<_, _>>()?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            if !matches!(entry.file_name().to_str(), Some("target" | ".git")) {
                collect(&path, root, out)?;
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(Source {
                path: path
                    .strip_prefix(root)?
                    .to_string_lossy()
                    .replace('\\', "/"),
                text: fs::read_to_string(&path)?,
            });
        }
    }
    Ok(())
}

/// The findings for the tree at `root`, with `crates` the names of the workspace's crates.
pub fn find(root: &Path, crates: &[String]) -> Result<Vec<String>, Box<dyn Error>> {
    let rings: Rings = toml::from_str(&fs::read_to_string(root.join("rings.toml"))?)?;
    let mut sources = Vec::new();
    for top in ["crates", "shell", "services", "apps"] {
        if root.join(top).is_dir() {
            collect(&root.join(top), root, &mut sources)?;
        }
    }
    let mut out = scan(&rings.permit, &sources);
    out.extend(generated(&rings.generated, crates, |p| {
        root.join(p).exists()
    }));
    Ok(out)
}

/// The findings for the `[generated]` table: each path exists and its owner is a workspace crate.
pub fn generated(
    table: &BTreeMap<String, String>,
    crates: &[String],
    exists: impl Fn(&str) -> bool,
) -> Vec<String> {
    let mut out = Vec::new();
    for (path, owner) in table {
        if !exists(path) {
            out.push(format!("R7 one_owner: [generated] {path} does not exist"));
        }
        if !crates.iter().any(|c| c == owner) {
            out.push(format!(
                "R7 one_owner: [generated] {path} names absent owner {owner}"
            ));
        }
    }
    out
}

/// The permit table as a self-check plants it: one constructor, one allowed module.
pub fn plant_rules() -> BTreeMap<String, Rule> {
    BTreeMap::from([(
        "PlantPermit::confirmed".to_owned(),
        Rule {
            modules: vec!["plant/dialog.rs".to_owned()],
            reason: "the plant's dialog".to_owned(),
        },
    )])
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFINING: &str = "pub struct PlantPermit(());\nimpl PlantPermit {\n    pub const fn confirmed() -> Self {\n        Self(())\n    }\n    pub fn id(self) -> u8 {\n        0\n    }\n}\n";

    fn src(path: &str, text: &str) -> Source {
        Source {
            path: path.into(),
            text: text.into(),
        }
    }

    fn rules() -> BTreeMap<String, Rule> {
        let mut r = plant_rules();
        if let Some(rule) = r.get_mut("PlantPermit::confirmed") {
            rule.modules.push("plant/def.rs".into());
        }
        r
    }

    #[test]
    fn r7_one_owner_a_permit_made_in_a_listed_module_is_allowed() {
        let sources = [
            src("plant/def.rs", DEFINING),
            src("plant/dialog.rs", "let p = PlantPermit::confirmed();\n"),
        ];
        assert_eq!(scan(&rules(), &sources), Vec::<String>::new());
    }

    #[test]
    fn r7_one_owner_a_permit_made_elsewhere_is_a_finding() {
        let sources = [
            src("plant/def.rs", DEFINING),
            src("plant/dialog.rs", ""),
            src(
                "plant/other.rs",
                "fn f() {\n    let p = PlantPermit::confirmed();\n}\n",
            ),
        ];
        assert_eq!(
            scan(&rules(), &sources),
            [
                "R7 one_owner: PlantPermit::confirmed is named in plant/other.rs:2, which `[permit]` does not allow"
            ]
        );
        // Test code, comments and look-alike names are not call sites.
        let exempt = [
            src("plant/def.rs", DEFINING),
            src("plant/dialog.rs", ""),
            src("plant/other_tests.rs", "PlantPermit::confirmed();\n"),
            src(
                "plant/b.rs",
                "// PlantPermit::confirmed()\nMyPlantPermit::confirmed();\nPlantPermit::confirmed_by_x();\n#[cfg(test)]\nPlantPermit::confirmed();\n",
            ),
        ];
        assert_eq!(scan(&rules(), &exempt), Vec::<String>::new());
    }

    #[test]
    fn r7_one_owner_an_unlisted_public_permit_constructor_is_a_finding() {
        let sources = [src(
            "plant/def.rs",
            "pub enum OtherPermit {\n    Once(u8),\n    All,\n}\nimpl OtherPermit {\n    pub fn forged() -> Option<Self> {\n        None\n    }\n    pub fn id(&self) -> u8 {\n        0\n    }\n}\n",
        )];
        let found = scan(&BTreeMap::new(), &sources);
        for ctor in [
            "OtherPermit::Once",
            "OtherPermit::All",
            "OtherPermit::forged",
        ] {
            assert!(
                found
                    .iter()
                    .any(|f| f.starts_with(&format!("R7 one_owner: {ctor} "))),
                "{ctor}: {found:?}"
            );
        }
        assert_eq!(
            found.len(),
            3,
            "an accessor is not a constructor: {found:?}"
        );
    }

    #[test]
    fn r7_one_owner_a_listed_module_must_exist() {
        let found = scan(&plant_rules(), &[]);
        assert_eq!(
            found,
            [
                "R7 one_owner: [permit] PlantPermit::confirmed allows plant/dialog.rs, which is not a source file"
            ]
        );
    }

    #[test]
    fn r7_one_owner_a_generated_file_has_an_owning_crate() {
        let table = BTreeMap::from([("a.md".to_owned(), "alder-config".to_owned())]);
        let crates = ["alder-config".to_owned()];
        assert!(generated(&table, &crates, |_| true).is_empty());
        assert_eq!(
            generated(&table, &[], |_| false),
            [
                "R7 one_owner: [generated] a.md does not exist",
                "R7 one_owner: [generated] a.md names absent owner alder-config"
            ]
        );
    }
}
