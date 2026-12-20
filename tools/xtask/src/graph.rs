use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub ring: BTreeMap<String, u8>,
    pub closed: BTreeMap<String, BTreeSet<String>>,
    bus: BTreeMap<String, String>,
    /// The one crate that lists every app's configuration schema (#1086). It may depend on the
    /// apps' model crates, and anything may depend on it.
    #[serde(default)]
    schemas: Option<Schemas>,
    /// Crates that may start a process, each with its reason (`cargo xtask spawn`).
    #[serde(default, rename = "spawn")]
    _spawn: BTreeMap<String, String>,
    /// Permit constructors and the modules allowed to name them (`crate::permit`).
    #[serde(default, rename = "permit")]
    _permit: BTreeMap<String, toml::Value>,
    /// Generated files and their owning crates (`crate::permit`).
    #[serde(default, rename = "generated")]
    _generated: BTreeMap<String, String>,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Schemas {
    pub registry: String,
}

#[derive(Deserialize)]
pub struct Metadata {
    pub workspace_root: PathBuf,
    workspace_members: BTreeSet<String>,
    packages: Vec<Package>,
    resolve: Resolve,
}
#[derive(Deserialize)]
struct Package {
    id: String,
    name: String,
    manifest_path: PathBuf,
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
    /// The same edges with their kinds. A package left out of it (an old Cargo) counts as a
    /// normal dependency.
    #[serde(default)]
    deps: Vec<NodeDep>,
}
#[derive(Deserialize)]
struct NodeDep {
    pkg: String,
    #[serde(default)]
    dep_kinds: Vec<DepKind>,
}
#[derive(Deserialize)]
struct DepKind {
    /// `null` is a normal dependency, `"build"` a build dependency, `"dev"` a dev-dependency.
    kind: Option<String>,
}

impl Node {
    /// What the crate ships with or builds with: an edge that is only a dev-dependency (proptest,
    /// a test helper) is not part of the architecture the rules are about (#486).
    fn shipped(&self) -> Vec<String> {
        self.dependencies
            .iter()
            .filter(|id| {
                self.deps.iter().find(|d| &d.pkg == *id).is_none_or(|d| {
                    d.dep_kinds.is_empty()
                        || d.dep_kinds.iter().any(|k| k.kind.as_deref() != Some("dev"))
                })
            })
            .cloned()
            .collect()
    }
}

#[derive(Clone, Default)]
pub struct Crate {
    pub name: String,
    pub tier: String,
    pub layer: String,
    pub member: bool,
    pub mapped: bool,
    pub(super) app: Option<String>,
    /// Whether the manifest declares `allowed-deps` in `[package.metadata.tauten]` (TAU-T003).
    pub closed_deps: bool,
    pub deps: Vec<String>,
}

// Keys are opaque Cargo package IDs: registry versions and renamed dependencies
// must not collapse into one node just because they share a package name.
#[derive(Clone, Default)]
pub struct Graph(pub BTreeMap<String, Crate>);

fn mapped_crates(doc: &str) -> BTreeSet<&str> {
    doc.lines()
        .skip_while(|l| *l != "### `alderlinux/alder`")
        .skip(1)
        .take_while(|l| !l.starts_with('#'))
        .filter_map(|l| l.strip_prefix('|')?.split('|').next())
        .flat_map(|cell| cell.split(','))
        .filter_map(|name| name.trim().strip_prefix("**`")?.strip_suffix("`**"))
        .collect()
}

impl Graph {
    pub fn load(data: Metadata, doc: &str) -> Result<Self, String> {
        let map = mapped_crates(doc);
        let mut graph = Self::default();
        for p in data.packages {
            let field = |key| {
                p.metadata
                    .pointer(key)
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_owned()
            };
            let app = p
                .manifest_path
                .strip_prefix(data.workspace_root.join("apps"))
                .ok()
                .and_then(|path| path.iter().next())
                .and_then(|s| s.to_str())
                .map(String::from);
            graph.0.insert(
                p.id.clone(),
                Crate {
                    mapped: map.contains(p.name.as_str()),
                    member: data.workspace_members.contains(&p.id),
                    tier: field("/tauten/tier"),
                    layer: field("/tauten/layer"),
                    closed_deps: p
                        .metadata
                        .pointer("/tauten/allowed-deps")
                        .is_some_and(serde_json::Value::is_array),
                    name: p.name,
                    app,
                    deps: Vec::new(),
                },
            );
        }
        for node in data.resolve.nodes {
            if node.dependencies.iter().any(|id| !graph.0.contains_key(id)) {
                return Err("unresolved dependency ID in cargo metadata".into());
            }
            let shipped = node.shipped();
            graph
                .0
                .get_mut(&node.id)
                .ok_or("unknown package ID in resolve.nodes")?
                .deps = shipped;
        }
        Ok(graph)
    }

    /// The ring rules, and the names in `served` (a bus name and the service file that names it)
    /// against `[bus]`.
    /// The names of the workspace's crates.
    pub fn names(&self) -> Vec<String> {
        self.0
            .values()
            .filter(|c| c.member)
            .map(|c| c.name.clone())
            .collect()
    }

    pub fn check(&self, policy: &Policy, served: &[(String, String)]) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        for (name, file) in served {
            if ours(name) && !policy.bus.contains_key(name) {
                out.insert(format!(
                    "R7 one_owner: {name} is served ({file}) and not listed under [bus]"
                ));
            }
        }
        let members: BTreeSet<_> = self
            .0
            .values()
            .filter(|c| c.member)
            .map(|c| &c.name)
            .collect();
        for (name, owner) in &policy.bus {
            if !members.contains(owner) {
                out.insert(format!("R7 one_owner: {name} names absent owner {owner}"));
            }
        }
        for c in self.0.values().filter(|c| c.member) {
            let ring = policy.ring.get(&c.layer).copied();
            let tools = c.layer == "tools" && c.tier == "edge";
            let placed = matches!(
                (ring, c.tier.as_str()),
                (Some(0), "kernel") | (Some(1), "core") | (Some(2..=4), "edge")
            ) || tools;
            if !placed || !c.mapped {
                out.insert(format!(
                    "R1 every_crate_placed: {} (tier: {}, layer: {}, in crate map: {})",
                    c.name, c.tier, c.layer, c.mapped
                ));
            }
            for d in c.deps.iter().filter_map(|id| self.0.get(id)) {
                let mut report = |rule| {
                    out.insert(format!("{rule}: {} -> {}", c.name, d.name));
                };
                if !d.member {
                    continue;
                }
                // A kernel has no workspace dependency; third-party ones are Tauten's
                // (`allowed-deps`, TAU-T003), so a dev-dependency such as proptest is not ours.
                if c.tier == "kernel" {
                    report("R3 kernels_alone");
                }
                let to = policy.ring.get(&d.layer).copied();
                if ring.zip(to).is_some_and(|(a, b)| a < b) || (!tools && d.layer == "tools") {
                    report("R2 inward_only");
                }
                if matches!((ring, to), (Some(2), Some(3)) | (Some(3), Some(2))) {
                    report("R4 pixels_and_world_apart");
                }
                // An app may be several crates (a binary and its UI library); the rule is about
                // crossing the app's directory, so an edge inside one `apps/<name>/` is fine.
                let same_app = c.app.is_some() && c.app == d.app;
                // The schema registry (#1086) is the one crate that names other apps' models, and
                // the one app crate others may name, so a schema is declared once, in its app.
                let registry = policy.schemas.as_ref().map(|s| s.registry.as_str());
                let registry_edge = registry == Some(d.name.as_str())
                    || (registry == Some(c.name.as_str())
                        && (d.tier.as_str(), d.layer.as_str()) == ("core", "model"));
                if !same_app && !registry_edge && (to == Some(4) || d.app.is_some()) {
                    report("R5 apps_are_leaves");
                }
                if policy
                    .closed
                    .get(&d.name)
                    .is_some_and(|allowed| !allowed.contains(&c.name))
                {
                    report("R7 one_owner");
                }
            }
            if matches!(c.tier.as_str(), "kernel" | "core") {
                self.toolkit_deps(c, &mut out);
                // Rings 0 and 1 name what they may depend on (#745): Tauten holds a crate to its
                // `allowed-deps` only when the list is there, so a missing list is the finding.
                let outside = c
                    .deps
                    .iter()
                    .filter_map(|id| self.0.get(id))
                    .any(|d| !d.member);
                if outside && !c.closed_deps {
                    out.insert(format!(
                        "R6 no_toolkit_inside: {} has third-party dependencies and no allowed-deps",
                        c.name
                    ));
                }
            }
        }
        out
    }

    fn toolkit_deps(&self, root: &Crate, out: &mut BTreeSet<String>) {
        let mut pending: Vec<_> = root.deps.iter().collect();
        let mut seen = BTreeSet::new();
        while let Some(id) = pending.pop() {
            if !seen.insert(id) {
                continue;
            }
            if let Some(d) = self.0.get(id) {
                if toolkit(&d.name) {
                    out.insert(format!(
                        "R6 no_toolkit_inside: {} reaches {}",
                        root.name, d.name
                    ));
                }
                pending.extend(&d.deps);
            }
        }
    }
}

/// A name Alder serves under its own prefix, or a portal backend: the ones `[bus]` must list.
fn ours(name: &str) -> bool {
    name.starts_with("dev.alderlinux.") || name.starts_with("org.freedesktop.impl.portal.")
}

/// The `Name=` of a D-Bus service file.
pub fn service_name(text: &str) -> Option<&str> {
    text.lines()
        .find_map(|l| l.trim().strip_prefix("Name="))
        .map(str::trim)
        .filter(|n| !n.is_empty())
}

fn toolkit(name: &str) -> bool {
    [
        "gtk4",
        "glib",
        "gio",
        "libadwaita",
        "relm4",
        "wayland",
        "zbus",
        "dbus",
        "libdbus",
    ]
    .iter()
    .any(|family| {
        name == *family
            || name
                .strip_prefix(family)
                .is_some_and(|suffix| suffix.starts_with('-') || suffix.starts_with('_'))
    })
}

#[cfg(test)]
mod shipped_tests {
    use super::Node;

    /// #486: an edge that is only a dev-dependency is not an architecture edge; one that is also
    /// a normal or build dependency still is; an edge with no kinds (an old Cargo) counts.
    #[test]
    fn dev_only_edges_are_not_architecture_edges() {
        let node: Node = serde_json::from_value(serde_json::json!({
            "id": "k",
            "dependencies": ["dev-only", "normal", "build", "both", "unknown"],
            "deps": [
                {"pkg": "dev-only", "dep_kinds": [{"kind": "dev"}]},
                {"pkg": "normal", "dep_kinds": [{"kind": null}]},
                {"pkg": "build", "dep_kinds": [{"kind": "build"}]},
                {"pkg": "both", "dep_kinds": [{"kind": "dev"}, {"kind": null}]},
            ]
        }))
        .unwrap();
        assert_eq!(node.shipped(), ["normal", "build", "both", "unknown"]);
    }
}
