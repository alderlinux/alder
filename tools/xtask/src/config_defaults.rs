//! `cargo xtask config-defaults [--check]`: writes `image/rootfs/usr/share/alder/defaults/<area>.toml`
//! from every registered schema, the desk's and the apps' (`alder_config::areas::all`). With `--check` it writes nothing and fails if a
//! committed file differs from what the schema generates. A test does the same on every
//! `cargo test`, so the files cannot drift.

use std::{error::Error, fs, path::Path};

const DIR: &str = "image/rootfs/usr/share/alder/defaults";

/// Each area's file name and the text the schema generates for it.
pub fn generated() -> Result<Vec<(String, String)>, Box<dyn Error>> {
    Ok(alder_config::areas::all()
        .into_iter()
        .map(|s| (s.area.file(), alder_config::defaults_file(s)))
        .collect())
}

/// Every file below `dir`, as a `/`-joined path relative to it (an app's area is `apps/<name>.toml`).
fn files_below(dir: &Path, prefix: &str, out: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let name = format!("{prefix}{}", e.file_name().to_string_lossy());
        if e.path().is_dir() {
            files_below(&e.path(), &format!("{name}/"), out);
        } else {
            out.push(name);
        }
    }
}

/// The files that differ from the generated text, or are missing, or are not generated at all.
pub fn stale(root: &Path) -> Result<Vec<String>, Box<dyn Error>> {
    let dir = root.join(DIR);
    let want = generated()?;
    let mut out: Vec<String> = want
        .iter()
        .filter(|(name, text)| fs::read_to_string(dir.join(name)).ok().as_deref() != Some(text))
        .map(|(name, _)| name.clone())
        .collect();
    let mut present = Vec::new();
    files_below(&dir, "", &mut present);
    out.extend(
        present
            .into_iter()
            .filter(|n| !want.iter().any(|(w, _)| w == n)),
    );
    Ok(out)
}

pub fn run(flags: &[String], root: &Path) -> Result<(), Box<dyn Error>> {
    let check = match flags {
        [] => false,
        [f] if f == "--check" => true,
        _ => return Err("usage: cargo xtask config-defaults [--check]".into()),
    };
    if check {
        let stale = stale(root)?;
        for s in &stale {
            println!("{DIR}/{s} differs from the schema (run `cargo xtask config-defaults`)");
        }
        return if stale.is_empty() {
            println!("config-defaults: the committed files match the schemas");
            Ok(())
        } else {
            Err("committed default files are stale".into())
        };
    }
    let dir = root.join(DIR);
    fs::create_dir_all(&dir)?;
    for (name, text) in generated()? {
        let file = dir.join(&name);
        if let Some(parent) = file.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(file, text)?;
        println!("{DIR}/{name}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_committed_default_files_are_what_the_schemas_generate() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let stale = stale(&root).unwrap();
        assert!(
            stale.is_empty(),
            "run `cargo xtask config-defaults`; stale: {stale:?}"
        );
    }

    #[test]
    fn every_area_has_a_file_of_its_own() {
        let names: Vec<_> = generated().unwrap().into_iter().map(|(n, _)| n).collect();
        let mut unique = names.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(names.len(), unique.len());
        assert!(names.contains(&"appearance.toml".to_owned()));
        assert!(names.contains(&"apps/files.toml".to_owned()));
    }
}
