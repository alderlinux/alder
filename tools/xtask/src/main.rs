mod affected;
mod claims;
mod config_defaults;
mod config_docs;
mod crate_map;
mod gate;
mod graph;
mod icons;
mod logging;
mod permit;
mod plants;
mod refcell;
mod shot;
mod spawn;
mod taste;

use graph::{Graph, Metadata, Policy};
use std::{env, error::Error, fs, process::Command};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.first().is_some_and(|c| c == "shot") {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        return shot::run(&args[1..], &root.canonicalize()?);
    }
    if let Some((cmd, flags)) = args.split_first()
        && cmd == "affected"
    {
        return affected::run(flags);
    }
    if args.first().is_some_and(|c| c == "icons") {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        return icons::run(&args[1..], &root.canonicalize()?);
    }
    if args.first().is_some_and(|c| c == "claims") {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        return claims::run(&args[1..], &root.canonicalize()?);
    }
    if args.first().is_some_and(|c| c == "taste") {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        return taste::run(&args[1..], &root.canonicalize()?);
    }
    if let Some((cmd, flags)) = args.split_first()
        && cmd == "config-defaults"
    {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        return config_defaults::run(flags, &root.canonicalize()?);
    }
    if let Some((cmd, flags)) = args.split_first()
        && cmd == "config-docs"
    {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        return config_docs::run(flags, &root.canonicalize()?);
    }
    if let Some((cmd, flags)) = args.split_first()
        && cmd == "crate-map"
    {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        return crate_map::run(flags, &root.canonicalize()?);
    }
    if let Some((cmd, flags)) = args.split_first()
        && cmd == "gate"
    {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        return gate::run(flags, &root.canonicalize()?);
    }
    if let Some((cmd, flags)) = args.split_first()
        && cmd == "spawn"
    {
        return run_spawn(flags);
    }
    if let Some((cmd, flags)) = args.split_first()
        && cmd == "logging"
    {
        return run_logging(flags);
    }
    if let Some((cmd, flags)) = args.split_first()
        && cmd == "refcell"
    {
        return run_refcell(flags);
    }
    let self_check = match args.as_slice() {
        [cmd] if cmd == "graph" => false,
        [cmd, flag] if cmd == "graph" && flag == "--self-check" => true,
        _ => return Err("usage: cargo xtask gate [--fast | --full] [--strict] [--list] | cargo xtask graph [--self-check] | cargo xtask affected --base <ref> | cargo xtask claims | cargo xtask icons [--self-check] | cargo xtask taste tokens | logging [--deny] | spawn [--deny] | refcell [--deny] [--all] | config-defaults [--check] | config-docs [--check] | cargo xtask shot --out <png> --size <WxH> -- <program>".into()),
    };
    let output = Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .args([
            "metadata",
            "--format-version=1",
            "--locked",
            "--all-features",
        ])
        .output()?;
    if !output.status.success() {
        return Err(format!(
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    let metadata: Metadata = serde_json::from_slice(&output.stdout)?;
    let root = &metadata.workspace_root;
    let policy: Policy = toml::from_str(&fs::read_to_string(root.join("rings.toml"))?)?;
    let map = fs::read_to_string(root.join("docs/engineering.md"))?;
    let served = served_names(root)?;
    let root = root.clone();
    let graph = Graph::load(metadata, &map)?;
    if self_check {
        plants::run(&graph, &policy, &served)?;
        println!("self-check: detected every planted violation");
    } else {
        let mut findings: Vec<String> = graph.check(&policy, &served).into_iter().collect();
        findings.extend(permit::find(&root, &graph.names())?);
        for finding in &findings {
            println!("{finding}");
        }
        if !findings.is_empty() {
            return Err(format!("{} architecture finding(s)", findings.len()).into());
        }
        println!("no architecture findings");
    }
    Ok(())
}

/// Reports where the workspace prints instead of logging.
fn run_logging(flags: &[String]) -> Result<(), Box<dyn Error>> {
    let deny = match flags {
        [] => false,
        [flag] if flag == "--deny" => true,
        _ => return Err("usage: cargo xtask logging [--deny]".into()),
    };
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let sites = logging::find(&fs::canonicalize(root)?)?;
    for site in &sites {
        println!("{}:{}: {}", site.file, site.line, site.text);
    }
    println!(
        "{} printing site(s) outside the allowed entry points{}",
        sites.len(),
        if deny { "" } else { "; reporting only" }
    );
    if deny && !sites.is_empty() {
        return Err("printing outside the allowed entry points".into());
    }
    Ok(())
}

/// Reports which crates start a process without being listed in `rings.toml` `[spawn]`.
fn run_spawn(flags: &[String]) -> Result<(), Box<dyn Error>> {
    let deny = match flags {
        [] => false,
        [flag] if flag == "--deny" => true,
        _ => return Err("usage: cargo xtask spawn [--deny]".into()),
    };
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let root = fs::canonicalize(root)?;
    let sites = spawn::find(&root)?;
    let wrong = spawn::misplaced(&root)?;
    for w in &wrong {
        println!("rings.toml [spawn] {w}");
    }
    for site in &sites {
        println!(
            "{}:{}: {} starts a process",
            site.file, site.line, site.krate
        );
    }
    println!("{} unlisted spawn site(s)", sites.len());
    if deny && !wrong.is_empty() {
        return Err("rings.toml [spawn] lists a crate that may not start a process".into());
    }
    if deny && !sites.is_empty() {
        return Err("a crate that is not in rings.toml [spawn] starts a process".into());
    }
    Ok(())
}

/// Reports where `RefCell::borrow()` / `borrow_mut()` lives across an `if let` / `while let` /
/// `for` scrutinee over a non-trivial body (#1486).
fn run_refcell(flags: &[String]) -> Result<(), Box<dyn Error>> {
    let mut deny = false;
    let mut all = false;
    for flag in flags {
        match flag.as_str() {
            "--deny" => deny = true,
            "--all" => all = true,
            _ => return Err("usage: cargo xtask refcell [--deny] [--all]".into()),
        }
    }
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let sites = refcell::find(&fs::canonicalize(root)?, all)?;
    for site in &sites {
        println!("{}:{}: {}", site.file, site.line, site.text);
    }
    println!(
        "{} scrutinee RefCell borrow site(s){}",
        sites.len(),
        if deny { "" } else { "; reporting only" }
    );
    if deny && !sites.is_empty() {
        return Err("RefCell borrow held across scrutinee body".into());
    }
    Ok(())
}

/// Every bus name a D-Bus service file in the tree names, with the file: the apps' under
/// `apps/*/data/` and the image's under `usr/share/dbus-1/services/` (#741).
fn served_names(root: &std::path::Path) -> Result<Vec<(String, String)>, Box<dyn Error>> {
    let mut dirs = vec![root.join("image/rootfs/usr/share/dbus-1/services")];
    if let Ok(apps) = fs::read_dir(root.join("apps")) {
        for app in apps {
            dirs.push(app?.path().join("data"));
        }
    }
    let mut out = Vec::new();
    for dir in dirs {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries {
            let path = entry?.path();
            if path.extension().is_some_and(|e| e == "service")
                && let Some(name) = graph::service_name(&fs::read_to_string(&path)?)
            {
                let file = path.strip_prefix(root).unwrap_or(&path);
                out.push((name.to_owned(), file.to_string_lossy().replace('\\', "/")));
            }
        }
    }
    out.sort();
    Ok(out)
}
