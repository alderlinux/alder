mod graph;
mod plants;

use graph::{Graph, Metadata, Policy};
use std::{env, error::Error, fs, process::Command};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    let self_check = match args.as_slice() {
        [cmd] if cmd == "graph" => false,
        [cmd, flag] if cmd == "graph" && flag == "--self-check" => true,
        _ => return Err("usage: cargo xtask graph [--self-check]".into()),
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
    let graph = Graph::load(metadata, &map)?;
    if self_check {
        plants::run(&graph, &policy)?;
        println!("self-check: detected all seven planted violations");
    } else {
        let findings = graph.check(&policy);
        for finding in &findings {
            println!("{finding}");
        }
        println!("{} architecture finding(s); reporting only", findings.len());
    }
    Ok(())
}
