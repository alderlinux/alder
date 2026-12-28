//! `cargo xtask spawn`: which crates start a process.
//!
//! Starting another program is a capability with one owner per crate (docs/shared-capabilities.md):
//! the `Launcher` adapter, Terminal's backend and Groves' engine. The crates allowed to use
//! `std::process::Command` are the `[spawn]` table of `rings.toml`, each with its reason. Any other
//! non-test use is a finding. `tools/` and test code are exempt.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::{error::Error, fs, path::Path};

#[derive(Deserialize)]
struct Rings {
    #[serde(default)]
    spawn: BTreeMap<String, String>,
}

/// One use of `process::Command` in a crate that may not start processes.
pub struct Site {
    pub krate: String,
    pub file: String,
    pub line: usize,
}

/// Whether a source line names the standard (or tokio) process `Command`.
fn spawns(line: &str) -> bool {
    let code = line.trim_start();
    !code.starts_with("//") && code.contains("process::") && code.contains("Command")
}

fn crate_name(manifest: &Path) -> Option<String> {
    let value: toml::Value = toml::from_str(&fs::read_to_string(manifest).ok()?).ok()?;
    value
        .get("package")?
        .get("name")?
        .as_str()
        .map(str::to_owned)
}

fn walk(
    dir: &Path,
    root: &Path,
    krate: &str,
    allowed: &BTreeMap<String, String>,
    out: &mut Vec<Site>,
) -> Result<(), Box<dyn Error>> {
    let mut entries: Vec<_> = fs::read_dir(dir)?.collect::<Result<_, _>>()?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            if matches!(
                entry.file_name().to_str(),
                Some("target" | ".git" | "tests")
            ) {
                continue;
            }
            // A nested package is its own crate.
            let manifest = path.join("Cargo.toml");
            let name = crate_name(&manifest).unwrap_or_else(|| krate.to_owned());
            walk(&path, root, &name, allowed, out)?;
        } else if path.extension().is_some_and(|e| e == "rs")
            && path.file_name().is_some_and(|n| n != "tests.rs")
            && !allowed.contains_key(krate)
        {
            for (n, text) in fs::read_to_string(&path)?.lines().enumerate() {
                // Test modules come last in this workspace.
                if text.starts_with("#[cfg(test)]") {
                    break;
                }
                if spawns(text) {
                    out.push(Site {
                        krate: krate.to_owned(),
                        file: path
                            .strip_prefix(root)?
                            .to_string_lossy()
                            .replace('\\', "/"),
                        line: n.saturating_add(1),
                    });
                }
            }
        }
    }
    Ok(())
}

/// Every use of `process::Command` under `crates/` and `apps/` in a crate that `rings.toml` does
/// not list in `[spawn]`.
pub fn find(root: &Path) -> Result<Vec<Site>, Box<dyn Error>> {
    let rings: Rings = toml::from_str(&fs::read_to_string(root.join("rings.toml"))?)?;
    let mut sites = Vec::new();
    for top in ["crates", "shell", "services", "apps"] {
        if !root.join(top).is_dir() {
            continue;
        }
        walk(&root.join(top), root, "", &rings.spawn, &mut sites)?;
    }
    Ok(sites)
}

/// The crates in `[spawn]` that are ring 0 or ring 1 (`tier = "core"` in their manifest), or that
/// are not in the workspace at all. A kernel, domain or model crate has no world to start a
/// process in; it returns values and the edge acts.
pub fn misplaced(root: &Path) -> Result<Vec<String>, Box<dyn Error>> {
    let rings: Rings = toml::from_str(&fs::read_to_string(root.join("rings.toml"))?)?;
    let mut tiers: BTreeMap<String, String> = BTreeMap::new();
    for top in ["crates", "shell", "services", "apps"] {
        if root.join(top).is_dir() {
            tiers_in(&root.join(top), &mut tiers)?;
        }
    }
    let mut out = Vec::new();
    for name in rings.spawn.keys() {
        match tiers.get(name).map(String::as_str) {
            None => out.push(format!(
                "{name}: in [spawn] but not a crate of this workspace"
            )),
            Some("core" | "kernel") => out.push(format!(
                "{name}: ring 0 or 1 (tier core) may not start a process"
            )),
            Some(_) => {}
        }
    }
    Ok(out)
}

fn tiers_in(dir: &Path, out: &mut BTreeMap<String, String>) -> Result<(), Box<dyn Error>> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if !path.is_dir() || path.file_name().is_some_and(|n| n == "target") {
            continue;
        }
        if let Ok(text) = fs::read_to_string(path.join("Cargo.toml"))
            && let Ok(v) = toml::from_str::<toml::Value>(&text)
            && let Some(name) = v
                .get("package")
                .and_then(|p| p.get("name"))
                .and_then(|n| n.as_str())
        {
            let tier = v
                .get("package")
                .and_then(|p| p.get("metadata"))
                .and_then(|m| m.get("tauten"))
                .and_then(|t| t.get("tier"))
                .and_then(|t| t.as_str())
                .unwrap_or("")
                .to_owned();
            out.insert(name.to_owned(), tier);
        }
        tiers_in(&path, out)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_standard_command_and_not_a_domain_type() {
        assert!(spawns("use std::process::Command;"));
        assert!(spawns("use std::process::{Command, Stdio};"));
        assert!(spawns("let c = std::process::Command::new(\"x\");"));
        assert!(spawns("use tokio::process::Command;"));
        assert!(!spawns("use alder_domain::Command;"));
        assert!(!spawns("// use std::process::Command;"));
    }

    #[test]
    fn a_planted_spawn_in_an_unlisted_crate_is_found() {
        let root = std::env::temp_dir().join(format!("alder-spawn-{}", std::process::id()));
        let krate = root.join("crates/planted");
        fs::create_dir_all(krate.join("src")).unwrap_or_else(|e| panic!("{e}"));
        fs::write(krate.join("Cargo.toml"), "[package]\nname = \"planted\"\n")
            .unwrap_or_else(|e| panic!("{e}"));
        fs::write(krate.join("src/lib.rs"), "use std::process::Command;\n")
            .unwrap_or_else(|e| panic!("{e}"));
        fs::write(root.join("rings.toml"), "[spawn]\nother = \"x\"\n")
            .unwrap_or_else(|e| panic!("{e}"));
        let found = find(&root).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].krate, "planted");
        // Listed, it is allowed.
        fs::write(root.join("rings.toml"), "[spawn]\nplanted = \"x\"\n")
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(find(&root).unwrap_or_default().is_empty());
        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn a_core_crate_in_spawn_is_an_error() {
        let root = std::env::temp_dir().join(format!("alder-spawn-rings-{}", std::process::id()));
        for (name, tier) in [("pure", "core"), ("edgy", "edge")] {
            let d = root.join("crates").join(name);
            fs::create_dir_all(&d).unwrap_or_else(|e| panic!("{e}"));
            fs::write(
                d.join("Cargo.toml"),
                format!(
                    "[package]\nname = \"{name}\"\n[package.metadata.tauten]\ntier = \"{tier}\"\n"
                ),
            )
            .unwrap_or_else(|e| panic!("{e}"));
        }
        fs::write(
            root.join("rings.toml"),
            "[spawn]\npure = \"x\"\nedgy = \"x\"\nghost = \"x\"\n",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let bad = misplaced(&root).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(bad.len(), 2, "{bad:?}");
        assert!(bad.iter().any(|b| b.starts_with("pure:")));
        assert!(bad.iter().any(|b| b.starts_with("ghost:")));
        fs::remove_dir_all(root).ok();
    }
}
