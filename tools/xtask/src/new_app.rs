//! `cargo xtask new-app <name>` (#336): the two crates every app starts from, wired the way
//! every app is wired. The templates are `tools/xtask/templates/app/`, taken from the real
//! scaffolds (Editor, Files, Terminal, Settings) with the flaw of #874 fixed in the copy: no
//! dropped `ViewError`, no ignored command, and a `--fixture` that draws or is refused.

use std::error::Error;
use std::fs;
use std::path::Path;

const USAGE: &str =
    "usage: cargo xtask new-app <name> (lower-case letters and digits, starting with a letter)";

/// A template, and where its result goes (`{{name}}` and `{{Name}}` in both).
const FILES: &[(&str, &str)] = &[
    (
        include_str!("../templates/app/model/Cargo.toml"),
        "apps/{{name}}/model/Cargo.toml",
    ),
    (
        include_str!("../templates/app/model/src/lib.rs"),
        "apps/{{name}}/model/src/lib.rs",
    ),
    (
        include_str!("../templates/app/model/src/fixtures.rs"),
        "apps/{{name}}/model/src/fixtures.rs",
    ),
    (
        include_str!("../templates/app/model/src/tests.rs"),
        "apps/{{name}}/model/src/tests.rs",
    ),
    (
        include_str!("../templates/app/app/Cargo.toml"),
        "apps/{{name}}/app/Cargo.toml",
    ),
    (
        include_str!("../templates/app/app/src/main.rs"),
        "apps/{{name}}/app/src/main.rs",
    ),
    (
        include_str!("../templates/app/data/desktop"),
        "apps/{{name}}/data/dev.alderlinux.{{Name}}.desktop",
    ),
    (
        include_str!("../templates/app/data/service"),
        "apps/{{name}}/data/dev.alderlinux.{{Name}}.service",
    ),
    (
        include_str!("../templates/app/data/icon.svg"),
        "apps/{{name}}/data/icons/hicolor/scalable/apps/dev.alderlinux.{{Name}}.svg",
    ),
    (
        include_str!("../templates/app/evidence/README.md"),
        "docs/evidence/apps/{{name}}/README.md",
    ),
];

/// Why a name is refused, or the name with its first letter up.
pub fn title(name: &str) -> Result<String, String> {
    let mut chars = name.chars();
    let ok = chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && name.len() >= 2
        && name.len() <= 24
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    if !ok {
        return Err(format!("`{name}` is not a name: {USAGE}"));
    }
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        out.push(if i == 0 { c.to_ascii_uppercase() } else { c });
    }
    Ok(out)
}

fn fill(text: &str, name: &str, title: &str) -> String {
    text.replace("{{name}}", name).replace("{{Name}}", title)
}

/// Every file of the scaffold for `name`: path relative to the workspace root, and contents.
pub fn files(name: &str) -> Result<Vec<(String, String)>, String> {
    let title = title(name)?;
    Ok(FILES
        .iter()
        .map(|(text, path)| (fill(path, name, &title), fill(text, name, &title)))
        .collect())
}

/// `Cargo.toml` with the two crates among the workspace members.
pub fn add_members(manifest: &str, name: &str) -> Result<String, String> {
    let start = manifest
        .find("members = [")
        .ok_or("Cargo.toml has no `members = [`")?;
    let end = manifest[start..]
        .find("\n]")
        .map(|i| start + i + 1)
        .ok_or("Cargo.toml's `members` is not closed")?;
    let mut out = manifest[..end].to_owned();
    out.push_str(&format!(
        "    \"apps/{name}/model\",\n    \"apps/{name}/app\",\n"
    ));
    out.push_str(&manifest[end..]);
    Ok(out)
}

/// `rings.toml` with the bus name the app's service file owns, at the end of `[bus]`.
pub fn add_bus_name(rings: &str, name: &str, title: &str) -> Result<String, String> {
    let start = rings.find("\n[bus]\n").ok_or("rings.toml has no [bus]")? + 1;
    let end = rings[start..]
        .find("\n\n")
        .map(|i| start + i + 1)
        .ok_or("rings.toml's [bus] is not followed by a blank line")?;
    let mut out = rings[..end].to_owned();
    out.push_str(&format!("\"dev.alderlinux.{title}\" = \"alder-{name}\"\n"));
    out.push_str(&rings[end..]);
    Ok(out)
}

/// The crate map with the two rows, after the last app row that names `apps/<x>/data/`.
pub fn add_crate_rows(map: &str, name: &str, title: &str) -> Result<String, String> {
    let rows = format!(
        "| **`alder-{name}-model`** | core | model | {title}'s state, reducer and empty fixture, with its view expressed as `alder-view` data. |\n\
         | **`alder-{name}`** | edge | app | The {title} window (`dev.alderlinux.{title}`), styled by `alder-ui`; accepts `--scheme` and, with the `fixture` feature, `--fixture`. Data in `apps/{name}/data/`. |\n"
    );
    let lines: Vec<&str> = map.split_inclusive('\n').collect();
    let last = lines
        .iter()
        .rposition(|l| l.starts_with('|') && l.contains("Data in `apps/"))
        .ok_or("docs/engineering.md has no app row naming `Data in `apps/...``")?;
    let mut out = String::new();
    for (i, line) in lines.iter().enumerate() {
        out.push_str(line);
        if i == last {
            out.push_str(&rows);
        }
    }
    Ok(out)
}

fn write(root: &Path, relative: &str, text: &str) -> Result<(), Box<dyn Error>> {
    let path = root.join(relative);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(path, text)?;
    Ok(())
}

/// Write the scaffold for `name` under `root` and enter it in the workspace, `rings.toml` and
/// the crate map. Refuses an existing app. Returns the files it wrote.
pub fn create(root: &Path, name: &str) -> Result<Vec<String>, Box<dyn Error>> {
    let title = title(name)?;
    if root.join("apps").join(name).exists() {
        return Err(format!("apps/{name} exists already").into());
    }
    // Every edit is computed before anything is written, so a refusal leaves the tree alone.
    let manifest = add_members(&fs::read_to_string(root.join("Cargo.toml"))?, name)?;
    let rings = add_bus_name(&fs::read_to_string(root.join("rings.toml"))?, name, &title)?;
    let map = add_crate_rows(
        &fs::read_to_string(root.join("docs/engineering.md"))?,
        name,
        &title,
    )?;
    let mut written = Vec::new();
    for (path, text) in files(name)? {
        write(root, &path, &text)?;
        written.push(path);
    }
    write(root, "Cargo.toml", &manifest)?;
    write(root, "rings.toml", &rings)?;
    write(root, "docs/engineering.md", &map)?;
    Ok(written)
}

pub fn run(args: &[String], root: &Path) -> Result<(), Box<dyn Error>> {
    let [name] = args else {
        return Err(USAGE.into());
    };
    let written = create(root, name)?;
    for path in &written {
        println!("wrote {path}");
    }
    println!(
        "entered alder-{name}-model and alder-{name} in Cargo.toml, rings.toml and docs/engineering.md"
    );
    println!(
        "next: cargo test -p alder-{name}-model && cargo build -p alder-{name} --features fixture && cargo xtask graph"
    );
    Ok(())
}

/// Every file under `from`, copied to `to`, leaving out build output and version control.
#[cfg(test)]
fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        if matches!(name.to_str(), Some("target" | ".git")) {
            continue;
        }
        let target = to.join(&name);
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else if entry.file_type()?.is_file() {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> std::path::PathBuf {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    #[test]
    fn names_are_lower_case_words() {
        assert_eq!(title("demo").as_deref(), Ok("Demo"));
        assert_eq!(title("files2").as_deref(), Ok("Files2"));
        for bad in ["", "d", "Demo", "my-app", "9lives", "a b", "../x"] {
            assert!(title(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn every_placeholder_is_filled_and_every_path_is_under_the_app() {
        for (path, text) in files("demo").unwrap_or_default() {
            assert!(!path.contains("{{") && !text.contains("{{"), "{path}");
            assert!(
                path.starts_with("apps/demo/") || path.starts_with("docs/evidence/apps/demo/"),
                "{path}"
            );
        }
        assert_eq!(files("demo").map(|f| f.len()), Ok(FILES.len()));
    }

    #[test]
    fn the_template_closes_the_flaw_of_874() {
        let main = files("demo")
            .unwrap_or_default()
            .into_iter()
            .find(|(p, _)| p.ends_with("app/src/main.rs"))
            .map(|(_, t)| t)
            .unwrap_or_default();
        assert!(
            !main.contains("if let Ok"),
            "a view error must not be dropped"
        );
        assert!(!main.contains("_command"), "the command must be matched");
        assert!(main.contains("model::Command::None => {}"));
        assert!(main.contains("tracing::error!(%error"));
    }

    #[test]
    fn the_edits_land_where_the_real_files_have_their_lists() {
        let manifest = fs::read_to_string(root().join("Cargo.toml")).unwrap_or_default();
        let added = add_members(&manifest, "demo").unwrap_or_default();
        assert!(added.contains("\"apps/demo/model\",\n    \"apps/demo/app\",\n]"));
        let rings = fs::read_to_string(root().join("rings.toml")).unwrap_or_default();
        let added = add_bus_name(&rings, "demo", "Demo").unwrap_or_default();
        assert!(added.contains("\"dev.alderlinux.Demo\" = \"alder-demo\"\n"));
        assert!(added.contains("\"dev.alderlinux.Terminal\""));
        let map = fs::read_to_string(root().join("docs/engineering.md")).unwrap_or_default();
        let added = add_crate_rows(&map, "demo", "Demo").unwrap_or_default();
        assert!(added.contains("`alder-demo-model`") && added.contains("`apps/demo/data/`"));
    }

    #[test]
    fn an_existing_app_is_refused_and_nothing_is_written() {
        let dir = std::env::temp_dir().join(format!("new-app-refuse-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        assert!(fs::create_dir_all(dir.join("apps/demo")).is_ok());
        assert!(create(&dir, "demo").is_err());
        assert!(!dir.join("Cargo.toml").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    /// The acceptance of #336: a generated app compiles, passes its tests, and `cargo xtask graph`
    /// accepts it. Slow and it needs the GTK libraries, so CI runs it where they are
    /// (`ALDER_NEW_APP_E2E=1`); it builds in this checkout's `target/`.
    #[test]
    fn a_generated_app_builds_tests_and_passes_the_graph() {
        if std::env::var_os("ALDER_NEW_APP_E2E").is_none() {
            return;
        }
        let source = root().canonicalize().unwrap_or_else(|_| root());
        let copy = std::env::temp_dir().join(format!("new-app-e2e-{}", std::process::id()));
        let _ = fs::remove_dir_all(&copy);
        assert!(copy_tree(&source, &copy).is_ok());
        assert!(create(&copy, "demo").is_ok());
        let target = source.join("target/new-app-e2e");
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        for args in [
            &["test", "-p", "alder-demo-model"][..],
            &["test", "-p", "alder-demo", "--features", "fixture"][..],
            &["build", "-p", "alder-demo"][..],
            &["run", "-p", "xtask", "--", "graph"][..],
        ] {
            let status = std::process::Command::new(&cargo)
                .args(args)
                .current_dir(&copy)
                .env("CARGO_TARGET_DIR", &target)
                .status();
            assert!(status.is_ok_and(|s| s.success()), "cargo {args:?} failed");
        }
        let _ = fs::remove_dir_all(&copy);
    }
}
