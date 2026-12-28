//! `cargo xtask crate-map [--check]`: generates the crate table in `docs/engineering.md` from
//! the workspace's `Cargo.toml` manifests (`name`, relative directory, Tauten `tier`/`layer`,
//! and `description`). With `--check` it writes nothing and fails if the committed table drifts.

use serde::Deserialize;
use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
};

const DOC: &str = "docs/engineering.md";
const BEGIN: &str = "<!-- BEGIN GENERATED CRATE MAP -->";
const END: &str = "<!-- END GENERATED CRATE MAP -->";

#[derive(Deserialize)]
struct MemberManifest {
    package: Option<Package>,
}

#[derive(Deserialize)]
struct Package {
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    metadata: Option<Metadata>,
}

#[derive(Deserialize)]
struct Metadata {
    #[serde(default)]
    tauten: Option<Tauten>,
}

#[derive(Deserialize)]
struct Tauten {
    #[serde(default)]
    tier: String,
    #[serde(default)]
    layer: String,
}

struct Row {
    name: String,
    dir: String,
    tier: String,
    layer: String,
    description: String,
}

fn group_rank(dir: &str) -> u8 {
    match dir.split('/').next().unwrap_or_default() {
        "crates" => 0,
        "shell" => 1,
        "services" => 2,
        "apps" => 3,
        "tools" => 4,
        _ => 5,
    }
}

fn layer_rank(layer: &str) -> u8 {
    match layer {
        "kernel" => 0,
        "domain" => 1,
        "model" => 2,
        "adapter" => 3,
        "ui" => 4,
        "app" => 5,
        "tools" => 6,
        _ => 7,
    }
}

/// Expand the workspace's `members` patterns (supporting `*` path segments) to member directories.
fn member_dirs(root: &Path) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    #[derive(Deserialize)]
    struct RootManifest {
        workspace: Workspace,
    }
    #[derive(Deserialize)]
    struct Workspace {
        members: Vec<String>,
        #[serde(default)]
        exclude: Vec<String>,
    }

    let raw = fs::read_to_string(root.join("Cargo.toml"))?;
    let ws: RootManifest = toml::from_str(&raw)?;
    let mut dirs = Vec::new();
    for pattern in &ws.workspace.members {
        let mut current = vec![root.to_path_buf()];
        for seg in pattern.split('/') {
            let mut next = Vec::new();
            for base in current {
                if seg == "*" {
                    if let Ok(entries) = fs::read_dir(&base) {
                        for entry in entries.flatten() {
                            if entry.path().is_dir() {
                                next.push(entry.path());
                            }
                        }
                    }
                } else {
                    let candidate = base.join(seg);
                    if candidate.is_dir() {
                        next.push(candidate);
                    }
                }
            }
            current = next;
        }
        for dir in current {
            if dir.join("Cargo.toml").is_file() {
                let rel = dir
                    .strip_prefix(root)
                    .unwrap_or(&dir)
                    .to_string_lossy()
                    .replace('\\', "/");
                if !ws
                    .workspace
                    .exclude
                    .iter()
                    .any(|e| rel == *e || rel.starts_with(&format!("{e}/")))
                {
                    dirs.push(dir);
                }
            }
        }
    }
    dirs.sort();
    dirs.dedup();
    Ok(dirs)
}

fn cell(text: &str) -> String {
    text.trim()
        .replace('\n', " ")
        .replace('|', "\\|")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Render the Markdown table for all current workspace crates.
pub fn render(root: &Path) -> Result<String, Box<dyn Error>> {
    let mut rows = Vec::new();
    for dir in member_dirs(root)? {
        let raw = fs::read_to_string(dir.join("Cargo.toml"))?;
        let manifest: MemberManifest = toml::from_str(&raw)?;
        let Some(pkg) = manifest.package else {
            continue;
        };
        let tauten = pkg.metadata.and_then(|m| m.tauten);
        let rel = dir
            .strip_prefix(root)
            .unwrap_or(&dir)
            .to_string_lossy()
            .replace('\\', "/");
        rows.push(Row {
            name: pkg.name,
            dir: rel,
            tier: tauten.as_ref().map(|t| t.tier.clone()).unwrap_or_default(),
            layer: tauten.as_ref().map(|t| t.layer.clone()).unwrap_or_default(),
            description: pkg.description,
        });
    }
    rows.sort_by(|a, b| {
        (group_rank(&a.dir), layer_rank(&a.layer), &a.name).cmp(&(
            group_rank(&b.dir),
            layer_rank(&b.layer),
            &b.name,
        ))
    });

    let mut out = String::from(
        "| Crate | Path | Tier | Layer | What it holds |\n| --- | --- | --- | --- | --- |\n",
    );
    for r in rows {
        let desc = if r.description.trim().is_empty() {
            "—".to_owned()
        } else {
            cell(&r.description)
        };
        out.push_str(&format!(
            "| **`{}`** | `{}` | {} | {} | {} |\n",
            r.name, r.dir, r.tier, r.layer, desc
        ));
    }
    Ok(out)
}

fn updated_doc(root: &Path) -> Result<String, Box<dyn Error>> {
    let text = fs::read_to_string(root.join(DOC))?;
    let start = text
        .find(BEGIN)
        .ok_or_else(|| format!("{DOC} is missing `{BEGIN}`"))?;
    let end = text
        .find(END)
        .ok_or_else(|| format!("{DOC} is missing `{END}`"))?;
    if end < start {
        return Err(format!("{DOC} has `{END}` before `{BEGIN}`").into());
    }
    let table = render(root)?;
    let mut out = String::with_capacity(text.len() + table.len());
    out.push_str(&text[..start + BEGIN.len()]);
    out.push('\n');
    out.push_str(&table);
    out.push_str(&text[end..]);
    Ok(out)
}

pub fn run(flags: &[String], root: &Path) -> Result<(), Box<dyn Error>> {
    let check = match flags {
        [] => false,
        [f] if f == "--check" => true,
        _ => return Err("usage: cargo xtask crate-map [--check]".into()),
    };
    let next = updated_doc(root)?;
    let path = root.join(DOC);
    if check {
        let current = fs::read_to_string(&path)?;
        return if current == next {
            println!("crate-map: {DOC} matches the workspace manifests");
            Ok(())
        } else {
            Err(format!("{DOC} crate map is stale (run `cargo xtask crate-map`)").into())
        };
    }
    fs::write(&path, next)?;
    println!("{DOC}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_committed_crate_map_matches_the_workspace() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let current = fs::read_to_string(root.join(DOC)).unwrap();
        let want = updated_doc(&root).unwrap();
        assert_eq!(current, want, "run `cargo xtask crate-map`");
    }
}
