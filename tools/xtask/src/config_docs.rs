//! `cargo xtask config-docs [--check]`: writes `docs/reference/configuration.md`, every setting
//! Alder has, from the schemas the desk validates with (`alder_config::areas`) and the table of
//! derived files. With `--check` it writes nothing and fails when the committed page differs. A
//! test does the same on every `cargo test`, so the page cannot drift.
//!
//! An app's area appears here when its model crate's schema is added to [`areas`]; an app with
//! none is not listed.

use std::{error::Error, fs, path::Path};

use alder_config::{Kind, Schema, render};

const PAGE: &str = "docs/reference/configuration.md";

/// The type of a key, and what it may hold, in words.
fn kind_text(kind: &Kind) -> String {
    match kind {
        Kind::Bool => "true or false".to_owned(),
        Kind::Int { min, max } if *max == i64::MAX => format!("whole number, {min} or more"),
        Kind::Int { min, max } => format!("whole number, {min} to {max}"),
        Kind::Num { min, max } => format!("number, {min} to {max}"),
        Kind::Text => "text".to_owned(),
        Kind::OneOf(words) => format!(
            "one of {}",
            words
                .iter()
                .map(|w| format!("`{w}`"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Kind::Font => "font, `Family Size`".to_owned(),
        Kind::Accent => "the name of an accent".to_owned(),
        Kind::App => "application id".to_owned(),
        Kind::Chord => "key chord".to_owned(),
        Kind::Path => "path (empty means none)".to_owned(),
        Kind::Binding => "key chord, or `none`".to_owned(),
        Kind::List(item) => format!("list of {}", kind_text(item)),
        Kind::Table(item) => format!("table of {}", kind_text(item)),
    }
}

/// A complete example file: every key at its default, in its table.
fn example(schema: &Schema) -> String {
    let mut out = String::new();
    let mut group = String::new();
    for key in schema.keys {
        let (prefix, name) = key.path.rsplit_once('.').unwrap_or(("", key.path));
        if matches!(key.kind, Kind::Table(_)) {
            out.push_str(&format!("\n[{}]\n", key.path));
            group = key.path.to_owned();
            continue;
        }
        if prefix != group {
            out.push_str(&format!("\n[{prefix}]\n"));
            group = prefix.to_owned();
        }
        out.push_str(&format!("{name} = {}\n", render(&key.default_value())));
    }
    out.trim_start().to_owned()
}

/// Escapes what would break a table cell.
fn cell(text: &str) -> String {
    text.replace('|', "\\|").replace('\n', " ")
}

fn section(schema: &Schema) -> Result<String, String> {
    let file = schema.area.file();
    let mut out = format!(
        "## {file}\n\n`~/.config/alder/{file}`. A complete file, every key at its default:\n\n```toml\n{}```\n\n| Key | Type | Default | What it does | Earlier names |\n| --- | --- | --- | --- | --- |\n",
        example(schema)
    );
    for key in schema.keys {
        if key.description.trim().is_empty() {
            return Err(format!("{file}: `{}` has no description", key.path));
        }
        let earlier = if key.earlier.is_empty() {
            String::new()
        } else {
            key.earlier
                .iter()
                .map(|e| format!("`{e}`"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let default = match key.kind {
            Kind::Table(_) => "empty".to_owned(),
            _ => format!("`{}`", cell(&render(&key.default_value()))),
        };
        out.push_str(&format!(
            "| `{}` | {} | {} | {} | {} |\n",
            key.path,
            cell(&kind_text(&key.kind)),
            default,
            cell(key.description),
            earlier
        ));
    }
    out.push('\n');
    Ok(out)
}

/// The whole page.
pub fn page() -> Result<String, String> {
    let mut out = String::from(
        "# Configuration reference\n\n\
<!-- Generated from the schemas by `cargo xtask config-docs`. Do not edit. -->\n\n\
Alder is pre-alpha: these keys are not stable until a release reads them.\n\n\
Alder's whole desktop is configured in plain text files in `~/.config/alder`, one file per area. Any dotfiles tool can carry that folder from one machine to another.\n\n\
- **Where.** `~/.config/alder/<area>.toml` is yours. `/etc/alder/<area>.toml` is an administrator's, and the image's defaults are in `/usr/share/alder/defaults`. Your file wins over the administrator's, which wins over the image's.\n\
- **Every key is optional.** A key you leave out has its default. A file that is missing or empty is the defaults.\n\
- **A mistake is not a failure.** A key with a wrong value is ignored and the desk keeps the last good value; Alder says which file, line and key, and where to fix it. A whole file that does not parse is skipped the same way.\n\
- **Changes apply live.** Save the file and the desk follows; nothing needs a restart.\n\
- **Dotfiles.** Keep the TOML files. Do not keep the derived files listed below: they are regenerated at sign-in and on every change. `alder-config` reads and writes these files from a terminal.\n\n\
Settings, the shell and the apps read and write the same files. Settings keeps your comments and your layout when it changes a value.\n\n",
    );
    for schema in alder_app_schemas::all().map_err(|e| e.to_string())? {
        out.push_str(&section(schema)?);
    }
    out.push_str("## Derived files\n\nAlder writes these from your settings. Keep the settings, not these.\n\n| File or key | Format | From | Alder owns |\n| --- | --- | --- | --- |\n");
    for r in alder_appearance_core::derived() {
        out.push_str(&format!(
            "| `{}` | {} | {} | {} |\n",
            r.target,
            r.format,
            cell(r.from),
            r.owns
        ));
    }
    out.push_str("\n`alder-config derived` prints this table.\n\n## What is not here\n\n- **Default apps** are `~/.config/mimeapps.list`.\n- **Startup apps** are `~/.config/autostart/*.desktop`.\n- **Displays** (arrangement, scale, refresh rate) are KScreen's.\n- **Networks, paired devices, sound devices and power profiles** belong to NetworkManager, BlueZ, PipeWire and power-profiles-daemon; Settings talks to them.\n- **State** such as window sizes, recent files and history is not configuration and is not kept here.\n");
    Ok(out)
}

pub fn run(flags: &[String], root: &Path) -> Result<(), Box<dyn Error>> {
    let check = match flags {
        [] => false,
        [f] if f == "--check" => true,
        _ => return Err("usage: cargo xtask config-docs [--check]".into()),
    };
    let text = page()?;
    let path = root.join(PAGE);
    if check {
        return if fs::read_to_string(&path).ok().as_deref() == Some(text.as_str()) {
            println!("config-docs: {PAGE} matches the schemas");
            Ok(())
        } else {
            Err(format!("{PAGE} differs from the schemas (run `cargo xtask config-docs`)").into())
        };
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(&path, text)?;
    println!("{PAGE}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use alder_config::{Layer, Source, resolve};

    #[test]
    fn the_committed_page_is_what_the_schemas_generate() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let on_disk = fs::read_to_string(root.join(PAGE)).unwrap_or_default();
        assert!(on_disk == page().unwrap(), "run `cargo xtask config-docs`");
    }

    #[test]
    fn every_example_resolves_with_no_diagnostics() {
        for schema in alder_app_schemas::all().unwrap() {
            let text = example(schema);
            let (_, diagnostics) = resolve(
                schema,
                &[Layer {
                    source: Source::User,
                    text: &text,
                }],
            );
            assert!(
                diagnostics.is_empty(),
                "{}: {diagnostics:?}",
                schema.area.file()
            );
        }
    }

    #[test]
    fn every_key_is_in_the_page_and_says_what_it_does() {
        let page = page().unwrap();
        for schema in alder_app_schemas::all().unwrap() {
            for key in schema.keys {
                assert!(!key.description.trim().is_empty(), "{}", key.path);
                assert!(
                    page.contains(&format!("| `{}` |", key.path)),
                    "{}",
                    key.path
                );
            }
        }
    }
}
