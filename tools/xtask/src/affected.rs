//! `cargo xtask affected [--base <ref> | --all] [--github]`: which CI lanes a change needs.
//!
//! Changed paths (`git diff --name-only <base>...HEAD`) map to workspace crates by directory;
//! the reverse dependencies of those crates (every edge Cargo resolves, dev-dependencies
//! included) are affected too. A crate is `inner` when it is ring 0 or 1 (or a tool) and its
//! resolved dependencies hold no GUI toolkit: it tests on a plain runner. Every other crate is
//! `outer` and tests in the image's Fedora. A path that belongs to no crate is either known to
//! matter to some (see [`EXTRA`]), known not to matter to Rust at all (documents, the image,
//! mockups), or unknown, and an unknown path affects everything.

use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fs,
    path::Path,
    process::Command,
};

/// Files that every crate's build or checks depend on.
const GLOBAL: &[&str] = &[
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain.toml",
    ".cargo/",
    ".github/workflows/ci.yml",
    ".github/scripts/",
    "tauten.v2.toml",
];
/// Paths outside every crate that some crates read at build or test time.
const EXTRA: &[(&str, &[&str])] = &[
    ("design/tokens.json", &["alder-tokens", "alder-view"]),
    // The kit draws its glyphs from the image's theme folder, in the gallery too.
    ("image/rootfs/usr/share/icons/Alder/", &["alder-ui"]),
    (
        "apps/groves/data/",
        &["groves-client", "groves-backend", "groves"],
    ),
];
/// Paths that no Rust build reads.
const IGNORED: &[&str] = &[
    "docs/",
    "design/",
    "image/",
    "tools/first-boot/",
    "LICENSES/",
    ".github/workflows/drill.yml",
    ".github/workflows/groves-e2e.yml",
    ".github/ISSUE_TEMPLATE/",
    ".github/PULL_REQUEST_TEMPLATE.md",
    ".github/dependabot.yml",
    "deny.toml",
    "rings.toml",
    ".containerignore",
    ".dockerignore",
    ".gitignore",
];
/// Paths that the installer tool tests (`tools/first-boot`, #1491) read.
const FIRST_BOOT: &[&str] = &["tools/first-boot/", "image/Containerfile"];
const TOOLKIT: &[&str] = &[
    "gtk4",
    "gdk4",
    "glib",
    "gio",
    "libadwaita",
    "relm4",
    "wayland",
    "vte4",
    "sourceview5",
    "libdbus",
    "dbus",
];
/// Crates whose change puts the gallery's pictures in question.
const GALLERY: &[&str] = &["alder-ui", "alder-view", "alder-tokens", "gallery"];

#[derive(Deserialize)]
struct Metadata {
    workspace_root: String,
    workspace_members: BTreeSet<String>,
    packages: Vec<Package>,
    resolve: Resolve,
}
#[derive(Deserialize)]
struct Package {
    id: String,
    name: String,
    manifest_path: String,
    metadata: serde_json::Value,
}
#[derive(Deserialize)]
struct Resolve {
    nodes: Vec<Node>,
}
#[derive(Deserialize)]
struct Node {
    id: String,
    dependencies: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub name: String,
    /// Directory relative to the workspace root, `/` separated, no trailing slash.
    pub dir: String,
    pub inner: bool,
    pub deps: BTreeSet<String>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub everything: bool,
    pub affected: BTreeSet<String>,
    pub inner: BTreeSet<String>,
    pub outer: BTreeSet<String>,
    pub gallery: bool,
    pub rust: bool,
    pub first_boot: bool,
}

fn under(path: &str, prefix: &str) -> bool {
    path == prefix || (prefix.ends_with('/') && path.starts_with(prefix))
}

pub fn plan(members: &[Member], changed: &[String], all: bool) -> Result<Plan, String> {
    let names: BTreeSet<&str> = members.iter().map(|m| m.name.as_str()).collect();
    for (_, crates) in EXTRA {
        if let Some(missing) = crates.iter().find(|c| !names.contains(**c)) {
            return Err(format!(
                "EXTRA in tools/xtask/src/affected.rs names `{missing}`, which is not a workspace crate"
            ));
        }
    }
    let mut hit: BTreeSet<String> = BTreeSet::new();
    let mut everything = all;
    let mut first_boot = all;
    for path in changed {
        if FIRST_BOOT.iter().any(|f| under(path, f)) {
            first_boot = true;
        }
        if GLOBAL.iter().any(|g| under(path, g)) {
            everything = true;
        } else if let Some(m) = members
            .iter()
            .filter(|m| path == &m.dir || path.starts_with(&format!("{}/", m.dir)))
            .max_by_key(|m| m.dir.len())
        {
            hit.insert(m.name.clone());
        } else if let Some((_, crates)) = EXTRA.iter().find(|(p, _)| under(path, p)) {
            hit.extend(crates.iter().map(|c| (*c).to_owned()));
        } else if IGNORED.iter().any(|i| under(path, i)) || path.ends_with(".md") {
            continue;
        } else {
            // Unknown: it may be read by anything.
            everything = true;
        }
    }
    if everything {
        first_boot = true;
        hit = members.iter().map(|m| m.name.clone()).collect();
    }
    // Reverse closure.
    let mut affected = hit.clone();
    let mut grew = true;
    while grew {
        grew = false;
        for m in members {
            if !affected.contains(&m.name) && m.deps.iter().any(|d| affected.contains(d)) {
                affected.insert(m.name.clone());
                grew = true;
            }
        }
    }
    let inner_of: BTreeMap<&str, bool> =
        members.iter().map(|m| (m.name.as_str(), m.inner)).collect();
    let (inner, outer): (BTreeSet<String>, BTreeSet<String>) = affected
        .iter()
        .cloned()
        .partition(|n| inner_of.get(n.as_str()).copied().unwrap_or(false));
    Ok(Plan {
        everything,
        gallery: GALLERY.iter().any(|g| affected.contains(*g)),
        rust: !affected.is_empty(),
        first_boot,
        affected,
        inner,
        outer,
    })
}

fn packages(set: &BTreeSet<String>) -> String {
    set.iter()
        .map(|n| format!("-p {n}"))
        .collect::<Vec<_>>()
        .join(" ")
}

impl Plan {
    /// `key=value` lines for `$GITHUB_OUTPUT`. On `everything` the outer lane tests the
    /// whole workspace.
    pub fn github_outputs(&self) -> String {
        let outer_args = if self.everything {
            "--workspace".to_owned()
        } else {
            packages(&self.outer)
        };
        format!(
            "everything={}\nrust={}\ninner={}\ninner_args={}\nouter={}\nouter_args={}\ngallery={}\nfirst_boot={}\n",
            self.everything,
            self.rust,
            !self.inner.is_empty(),
            packages(&self.inner),
            !self.outer.is_empty(),
            outer_args,
            self.gallery,
            self.first_boot
        )
    }

    pub fn summary(&self) -> String {
        let list = |s: &BTreeSet<String>| {
            if s.is_empty() {
                "-".to_owned()
            } else {
                s.iter().cloned().collect::<Vec<_>>().join(" ")
            }
        };
        format!(
            "affected: {}{}\ninner lane: {}\nouter lane: {}\ngallery: {}  tauten: {}  first_boot: {}\n",
            self.affected.len(),
            if self.everything { " (everything)" } else { "" },
            list(&self.inner),
            list(&self.outer),
            self.gallery,
            self.rust,
            self.first_boot
        )
    }
}

fn load(metadata: Metadata) -> Result<(String, Vec<Member>), Box<dyn Error>> {
    let root = metadata.workspace_root.trim_end_matches('/').to_owned();
    let by_id: BTreeMap<&str, &Package> = metadata
        .packages
        .iter()
        .map(|p| (p.id.as_str(), p))
        .collect();
    let edges: BTreeMap<&str, &Vec<String>> = metadata
        .resolve
        .nodes
        .iter()
        .map(|n| (n.id.as_str(), &n.dependencies))
        .collect();
    let mut members = Vec::new();
    for id in &metadata.workspace_members {
        let p = by_id.get(id.as_str()).ok_or("unknown workspace member")?;
        let dir = Path::new(&p.manifest_path)
            .parent()
            .and_then(|d| d.to_str())
            .and_then(|d| d.strip_prefix(&root))
            .map(|d| d.trim_start_matches('/').to_owned())
            .ok_or("manifest outside the workspace")?;
        // Resolved closure: names of workspace deps (direct) and whether a toolkit is reached.
        let mut seen = BTreeSet::new();
        let mut stack = vec![id.as_str()];
        let mut toolkit = false;
        while let Some(cur) = stack.pop() {
            if !seen.insert(cur) {
                continue;
            }
            if let Some(pk) = by_id.get(cur)
                && cur != id.as_str()
                && TOOLKIT.iter().any(|t| {
                    pk.name == *t
                        || pk
                            .name
                            .strip_prefix(t)
                            .is_some_and(|s| s.starts_with('-') || s.starts_with('_'))
                })
            {
                toolkit = true;
            }
            for d in edges.get(cur).into_iter().flat_map(|v| v.iter()) {
                stack.push(d.as_str());
            }
        }
        let layer = p
            .metadata
            .pointer("/tauten/layer")
            .and_then(|l| l.as_str())
            .unwrap_or_default();
        let inner = matches!(layer, "kernel" | "domain" | "model" | "tools") && !toolkit;
        let deps = edges
            .get(id.as_str())
            .into_iter()
            .flat_map(|v| v.iter())
            .filter(|d| metadata.workspace_members.contains(*d))
            .filter_map(|d| by_id.get(d.as_str()).map(|p| p.name.clone()))
            .collect();
        members.push(Member {
            name: p.name.clone(),
            dir,
            inner,
            deps,
        });
    }
    Ok((root, members))
}

pub fn run(args: &[String]) -> Result<(), Box<dyn Error>> {
    let (mut base, mut all, mut github) = (None, false, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--base" => base = Some(it.next().ok_or("--base needs a ref")?.clone()),
            "--all" => all = true,
            "--github" => github = true,
            _ => {
                return Err("usage: cargo xtask affected [--base <ref> | --all] [--github]".into());
            }
        }
    }
    if base.is_none() && !all {
        return Err("usage: cargo xtask affected [--base <ref> | --all] [--github]".into());
    }
    let out = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .args([
            "metadata",
            "--format-version=1",
            "--locked",
            "--all-features",
        ])
        .output()?;
    if !out.status.success() {
        return Err(format!(
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&out.stderr)
        )
        .into());
    }
    let (root, members) = load(serde_json::from_slice(&out.stdout)?)?;
    let changed: Vec<String> = match (&base, all) {
        (Some(b), false) => {
            let d = Command::new("git")
                .current_dir(&root)
                .args(["diff", "--name-only", &format!("{b}...HEAD")])
                .output()?;
            if !d.status.success() {
                return Err(
                    format!("git diff failed: {}", String::from_utf8_lossy(&d.stderr)).into(),
                );
            }
            String::from_utf8_lossy(&d.stdout)
                .lines()
                .map(str::to_owned)
                .collect()
        }
        _ => Vec::new(),
    };
    let plan = plan(&members, &changed, all)?;
    print!("{}", plan.summary());
    if github {
        let path = std::env::var("GITHUB_OUTPUT")
            .map_err(|e| format!("--github needs $GITHUB_OUTPUT: {e}"))?;
        use std::io::Write;
        fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(path)?
            .write_all(plan.github_outputs().as_bytes())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(name: &str, dir: &str, inner: bool, deps: &[&str]) -> Member {
        Member {
            name: name.into(),
            dir: dir.into(),
            inner,
            deps: deps.iter().map(|d| (*d).into()).collect(),
        }
    }
    fn ws() -> Vec<Member> {
        vec![
            m("alder-tokens", "crates/alder-tokens", true, &[]),
            m("alder-view", "crates/alder-view", true, &["alder-tokens"]),
            m("alder-kernel", "crates/alder-kernel", true, &[]),
            m("alder-ui", "crates/alder-ui", false, &["alder-tokens"]),
            m(
                "files",
                "apps/files/app",
                false,
                &["alder-ui", "alder-view"],
            ),
            m("monitor", "apps/monitor/app", false, &["alder-ui"]),
            m("groves-client", "crates/groves-client", false, &[]),
            m("groves-backend", "apps/groves/backend", false, &[]),
            m("groves", "apps/groves/app", false, &[]),
            m("gallery", "tools/gallery", false, &["alder-ui"]),
        ]
    }
    fn p(changed: &[&str]) -> Plan {
        let c: Vec<String> = changed.iter().map(|s| (*s).into()).collect();
        plan(&ws(), &c, false).unwrap()
    }
    fn set(n: &[&str]) -> BTreeSet<String> {
        n.iter().map(|s| (*s).into()).collect()
    }

    #[test]
    fn a_kernel_only_change_runs_the_inner_lane_alone() {
        let r = p(&["crates/alder-kernel/src/lib.rs"]);
        assert_eq!(r.inner, set(&["alder-kernel"]));
        assert!(r.outer.is_empty() && !r.gallery && r.rust && !r.everything);
    }

    #[test]
    fn the_kit_runs_every_app() {
        let r = p(&["crates/alder-ui/src/lib.rs"]);
        assert_eq!(r.outer, set(&["alder-ui", "files", "monitor", "gallery"]));
        assert!(r.inner.is_empty() && r.gallery);
    }

    #[test]
    fn an_app_runs_only_itself() {
        let r = p(&["apps/monitor/app/src/main.rs"]);
        assert_eq!(r.affected, set(&["monitor"]));
        assert!(!r.gallery);
    }

    #[test]
    fn a_low_crate_reaches_both_lanes() {
        let r = p(&["crates/alder-tokens/src/lib.rs"]);
        assert_eq!(r.inner, set(&["alder-tokens", "alder-view"]));
        assert!(r.outer.contains("files") && r.gallery);
    }

    #[test]
    fn documents_and_the_image_run_no_rust() {
        let r = p(&[
            "docs/engineering.md",
            "image/Containerfile",
            "design/mockups/src/a.html",
            "README.md",
        ]);
        assert!(r.affected.is_empty() && !r.rust && !r.everything);
    }

    #[test]
    fn shared_files_run_everything() {
        for f in [
            "Cargo.lock",
            "Cargo.toml",
            ".github/workflows/ci.yml",
            "rust-toolchain.toml",
            "something/unknown.bin",
        ] {
            let r = p(&[f]);
            assert!(r.everything, "{f}");
            assert_eq!(r.affected.len(), ws().len());
        }
    }

    #[test]
    fn a_change_to_the_icon_theme_retakes_the_gallery_pictures() {
        let r = p(&["image/rootfs/usr/share/icons/Alder/symbolic/actions/x-symbolic.svg"]);
        assert!(!r.everything);
        assert!(r.affected.contains("alder-ui"));
        assert!(r.gallery);
    }

    #[test]
    fn data_read_from_outside_a_crate_reaches_its_readers() {
        assert_eq!(
            p(&["design/tokens.json"]).inner,
            set(&["alder-tokens", "alder-view"])
        );
        let r = p(&["apps/groves/data/dev.alderlinux.Groves1.xml"]);
        assert_eq!(
            r.affected,
            set(&["groves-client", "groves-backend", "groves"])
        );
    }

    #[test]
    fn all_means_everything_and_a_workspace_outer_lane() {
        let r = plan(&ws(), &[], true).unwrap();
        assert!(r.everything && r.first_boot);
        assert!(r.github_outputs().contains("outer_args=--workspace"));
        assert!(r.github_outputs().contains("inner_args=-p alder-kernel"));
        assert!(r.github_outputs().contains("first_boot=true"));
    }

    #[test]
    fn first_boot_changes_run_the_installer_tests_without_rust() {
        for path in [
            "tools/first-boot/test_runtime.py",
            "tools/first-boot/runtime/Containerfile",
            "image/Containerfile",
        ] {
            let r = p(&[path]);
            assert!(r.first_boot, "{path}");
            assert!(!r.rust && !r.everything, "{path}");
        }
        assert!(!p(&["crates/alder-kernel/src/lib.rs"]).first_boot);
        assert!(!p(&["docs/engineering.md"]).first_boot);
    }

    #[test]
    fn a_table_naming_a_missing_crate_is_an_error() {
        assert!(plan(&ws()[..2], &[], false).is_err());
    }
}
