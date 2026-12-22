//! Each negative control has a specific diagnostic. Findings already on main
//! (even for the same rule) cannot make a broken detector pass.
use crate::graph::{Crate, Graph, Policy};

fn fixture(name: &str, tier: &str, layer: &str, deps: &[&str]) -> Crate {
    Crate {
        name: name.into(),
        member: true,
        mapped: true,
        closed_deps: true,
        tier: tier.into(),
        layer: layer.into(),
        deps: deps.iter().map(|s| (*s).into()).collect(),
        ..Default::default()
    }
}

const CASES: [(&str, &str, &str, &str, &str); 7] = [
    ("R1 every_crate_placed", "edge", "ui", "core", "domain"),
    ("R2 inward_only", "core", "domain", "edge", "adapter"),
    ("R3 kernels_alone", "kernel", "kernel", "kernel", "kernel"),
    ("R4 pixels_and_world_apart", "edge", "ui", "edge", "adapter"),
    ("R5 apps_are_leaves", "edge", "app", "edge", "app"),
    ("R6 no_toolkit_inside", "core", "model", "core", "domain"),
    ("R7 one_owner", "edge", "app", "edge", "adapter"),
];

pub fn run(graph: &Graph, policy: &Policy, served: &[(String, String)]) -> Result<(), String> {
    // #741: a service file whose name `[bus]` does not list.
    let mut with_plant = served.to_vec();
    with_plant.push((
        "dev.alderlinux.Plant".into(),
        "plant/dev.alderlinux.Plant.service".into(),
    ));
    let expected = "R7 one_owner: dev.alderlinux.Plant is served (plant/dev.alderlinux.Plant.service) and not listed under [bus]";
    if !graph.check(policy, &with_plant).contains(expected) {
        return Err(format!("self-check missed: {expected}"));
    }
    // #740: a permit made from a module the table does not list, and a public permit
    // constructor the table does not list.
    let defining = "pub struct PlantPermit(());\nimpl PlantPermit {\n    pub const fn confirmed() -> Self {\n        Self(())\n    }\n}\n";
    let planted = |path: &str, text: &str| crate::permit::Source {
        path: path.into(),
        text: text.into(),
    };
    let rules = crate::permit::plant_rules();
    let call = crate::permit::scan(
        &rules,
        &[
            planted("plant/dialog.rs", defining),
            planted("plant/unlisted.rs", "let p = PlantPermit::confirmed();\n"),
        ],
    );
    let expected = "R7 one_owner: PlantPermit::confirmed is named in plant/unlisted.rs:1, which `[permit]` does not allow";
    if !call.iter().any(|f| f == expected) {
        return Err(format!("self-check missed: {expected}"));
    }
    let ctor = crate::permit::scan(
        &std::collections::BTreeMap::new(),
        &[planted("plant/dialog.rs", defining)],
    );
    let expected = "R7 one_owner: PlantPermit::confirmed (plant/dialog.rs) is a public permit constructor that `[permit]` does not list";
    if !ctor.iter().any(|f| f == expected) {
        return Err(format!("self-check missed: {expected}"));
    }
    for (rule, tier, layer, dep_tier, dep_layer) in CASES {
        let mut copy = graph.clone();
        let mut policy = policy.clone();
        let mut caller = fixture("plant-caller", tier, layer, &["plant-dep"]);
        let mut dep = fixture("plant-dep", dep_tier, dep_layer, &[]);
        let expected = match rule {
            "R1 every_crate_placed" => {
                caller.mapped = false;
                format!("{rule}: plant-caller (tier: edge, layer: ui, in crate map: false)")
            }
            "R6 no_toolkit_inside" => {
                dep.deps.push("plant-toolkit".into());
                copy.0.insert(
                    "plant-toolkit".into(),
                    Crate {
                        name: "gio".into(),
                        ..Default::default()
                    },
                );
                format!("{rule}: plant-caller reaches gio")
            }
            _ => format!("{rule}: plant-caller -> plant-dep"),
        };
        if rule == "R7 one_owner" {
            policy.closed.insert("plant-dep".into(), Default::default());
        }
        copy.0.insert("plant-caller".into(), caller);
        copy.0.insert("plant-dep".into(), dep);
        if !copy.check(&policy, served).contains(&expected) {
            return Err(format!("self-check missed: {expected}"));
        }
    }
    // #745: a ring 1 crate with a third-party dependency and no `allowed-deps`.
    let mut copy = graph.clone();
    let mut open = fixture("plant-open", "core", "model", &["plant-outside"]);
    open.closed_deps = false;
    let mut outside = fixture("plant-outside", "", "", &[]);
    outside.member = false;
    copy.0.insert("plant-open".into(), open);
    copy.0.insert("plant-outside".into(), outside);
    let expected =
        "R6 no_toolkit_inside: plant-open has third-party dependencies and no allowed-deps";
    if !copy.check(policy, served).contains(expected) {
        return Err(format!("self-check missed: {expected}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const POLICY: &str =
        "[ring]\nkernel=0\ndomain=1\nmodel=1\nadapter=2\nui=3\napp=4\n[closed]\n[bus]\n";
    #[test]
    fn r1_every_crate_placed_checks_the_tier_as_well_as_the_map() {
        let mut g = Graph::default();
        g.0.insert("bad".into(), fixture("bad", "edge", "domain", &[]));
        assert!(
            g.check(&toml::from_str(POLICY).unwrap(), &[])
                .iter()
                .any(|s| s.starts_with("R1 "))
        );
    }
    fn reports(from: (&str, &str), to: (&str, &str), rule: &str) -> bool {
        let mut g = Graph::default();
        g.0.insert("a".into(), fixture("a", from.0, from.1, &["b"]));
        g.0.insert("b".into(), fixture("b", to.0, to.1, &[]));
        g.check(&toml::from_str(POLICY).unwrap(), &[])
            .iter()
            .any(|s| s.starts_with(rule))
    }
    #[test]
    fn r2_inward_only() {
        assert!(reports(("edge", "adapter"), ("edge", "ui"), "R2 "));
        assert!(!reports(("edge", "ui"), ("core", "domain"), "R2 "));
    }
    #[test]
    fn r3_kernels_alone() {
        assert!(reports(("kernel", "kernel"), ("kernel", "kernel"), "R3 "));
    }
    #[test]
    fn r4_pixels_and_world_apart() {
        for (from, to) in [("ui", "adapter"), ("adapter", "ui")] {
            assert!(reports(("edge", from), ("edge", to), "R4 "));
        }
    }
    #[test]
    fn r6_no_toolkit_inside() {
        let mut g = Graph::default();
        g.0.insert("a".into(), fixture("a", "core", "domain", &["b"]));
        g.0.insert(
            "b".into(),
            Crate {
                deps: vec!["c".into()],
                ..Default::default()
            },
        );
        g.0.insert(
            "c".into(),
            Crate {
                name: "wayland-client".into(),
                ..Default::default()
            },
        );
        assert!(
            g.check(&toml::from_str(POLICY).unwrap(), &[])
                .contains("R6 no_toolkit_inside: a reaches wayland-client")
        );
    }
    #[test]
    fn r6_a_core_crate_with_outside_dependencies_declares_them() {
        let policy: Policy = toml::from_str(POLICY).unwrap();
        let mut g = Graph::default();
        let mut outside = fixture("serde", "", "", &[]);
        outside.member = false;
        let mut open = fixture("a", "core", "model", &["serde"]);
        open.closed_deps = false;
        g.0.insert("serde".into(), outside);
        g.0.insert("a".into(), open.clone());
        assert!(
            g.check(&policy, &[]).contains(
                "R6 no_toolkit_inside: a has third-party dependencies and no allowed-deps"
            )
        );
        open.closed_deps = true;
        g.0.insert("a".into(), open);
        assert!(g.check(&policy, &[]).is_empty());
    }
    #[test]
    fn r7_one_owner_a_served_name_is_listed() {
        let listed = POLICY.replace("[bus]", "[bus]\n'dev.alderlinux.A'='a'");
        let policy: Policy = toml::from_str(&listed).unwrap();
        let mut g = Graph::default();
        g.0.insert("a".into(), fixture("a", "edge", "app", &[]));
        let served = |name: &str| vec![(name.to_owned(), "a.service".to_owned())];
        assert!(g.check(&policy, &served("dev.alderlinux.A")).is_empty());
        // A name Alder only calls, or someone else's, is not ours to list.
        assert!(
            g.check(&policy, &served("org.freedesktop.Notifications"))
                .is_empty()
        );
        for name in ["dev.alderlinux.B", "org.freedesktop.impl.portal.desktop.b"] {
            assert_eq!(
                g.check(&policy, &served(name)),
                [format!(
                    "R7 one_owner: {name} is served (a.service) and not listed under [bus]"
                )]
                .into()
            );
        }
        // A listed name whose owner is not in the workspace.
        let absent: Policy =
            toml::from_str(&POLICY.replace("[bus]", "[bus]\n'dev.alderlinux.A'='gone'")).unwrap();
        assert!(
            g.check(&absent, &[])
                .contains("R7 one_owner: dev.alderlinux.A names absent owner gone")
        );
        assert_eq!(
            crate::graph::service_name("[D-BUS Service]\nName=dev.alderlinux.A\nExec=a\n"),
            Some("dev.alderlinux.A")
        );
    }
    #[test]
    fn r7_one_owner_allows_named_shell_consumer() {
        let mut graph = Graph::default();
        let policy: Policy =
            toml::from_str(&POLICY.replace("[closed]", "[closed]\nworld=['shell']")).unwrap();
        for c in [
            fixture("shell", "edge", "app", &["world", "kit"]),
            fixture("kit", "edge", "ui", &["model"]),
            fixture("world", "edge", "adapter", &["model"]),
            fixture("model", "core", "model", &["kernel"]),
            fixture("kernel", "kernel", "kernel", &[]),
        ] {
            graph.0.insert(c.name.clone(), c);
        }
        assert!(graph.check(&policy, &[]).is_empty());
    }
    #[test]
    fn r5_apps_are_leaves_and_foreign_app_models_are_private() {
        let mut g = Graph::default();
        for (name, app, deps) in [("a", "files", vec!["b"]), ("b", "editor", vec![])] {
            let mut c = fixture(name, "core", "model", &deps);
            c.app = Some(app.into());
            g.0.insert(name.into(), c);
        }
        assert_eq!(
            g.check(&toml::from_str(POLICY).unwrap(), &[]),
            ["R5 apps_are_leaves: a -> b".to_owned()].into()
        );
    }
    #[test]
    fn r3_ignores_third_party_dependencies_of_a_kernel() {
        let mut g = Graph::default();
        let mut outside = fixture("proptest", "core", "model", &[]);
        outside.member = false;
        for c in [
            outside,
            fixture("kernel", "kernel", "kernel", &["proptest"]),
        ] {
            g.0.insert(c.name.clone(), c);
        }
        assert!(g.check(&toml::from_str(POLICY).unwrap(), &[]).is_empty());
    }
    #[test]
    fn r5_allows_only_the_schema_registry_to_name_other_apps_models() {
        let policy: Policy =
            toml::from_str(&format!("{POLICY}\n[schemas]\nregistry = 'reg'\n")).unwrap();
        let build = |ui_dep: bool| {
            let mut g = Graph::default();
            let mut reg_deps = vec!["files-model"];
            if ui_dep {
                reg_deps.push("files-ui");
            }
            for (name, tier, layer, app, deps) in [
                ("reg", "core", "model", "schemas", reg_deps),
                ("files-model", "core", "model", "files", vec![]),
                ("files-ui", "edge", "ui", "files", vec![]),
                ("tool", "edge", "tools", "", vec!["reg"]),
                ("other", "core", "model", "editor", vec!["files-model"]),
            ] {
                let mut c = fixture(name, tier, layer, &deps);
                c.app = (!app.is_empty()).then(|| app.into());
                g.0.insert(name.into(), c);
            }
            g.check(&policy, &[])
        };
        assert_eq!(
            build(false),
            ["R5 apps_are_leaves: other -> files-model".to_owned()].into()
        );
        assert!(build(true).contains("R5 apps_are_leaves: reg -> files-ui"));
    }
    #[test]
    fn r5_allows_crates_of_one_app_to_depend_on_each_other() {
        let mut g = Graph::default();
        for (name, deps) in [("bin", vec!["ui"]), ("ui", vec![])] {
            let mut c = fixture(name, "edge", "app", &deps);
            c.app = Some("groves".into());
            g.0.insert(name.into(), c);
        }
        assert!(g.check(&toml::from_str(POLICY).unwrap(), &[]).is_empty());
    }
}
