use std::path::{Path, PathBuf};

use alder_config::{Diagnostic, Layer, Reason, Severity, Source, resolve};
use alder_config_gio::Store;

use crate::{Outcome, schema_for};

pub fn message(d: &Diagnostic) -> String {
    let key = d.key.as_deref().unwrap_or("");
    match &d.reason {
        Reason::Syntax(m) => m.clone(),
        Reason::WrongKind { expected } => format!("{key} must be {expected}"),
        Reason::OutOfRange { min, max } => format!("{key} must be between {min} and {max}"),
        Reason::UnknownValue { allowed } => {
            let shown: Vec<&str> = allowed.iter().take(12).map(String::as_str).collect();
            format!("{key} is not one of: {}", shown.join(", "))
        }
        Reason::UnknownKey { nearest: Some(n) } => format!("unknown key {key} (did you mean {n}?)"),
        Reason::UnknownKey { nearest: None } => format!("unknown key {key}"),
        Reason::EarlierName { current } => format!("{key} is an earlier name of {current}"),
    }
}

pub fn severity(d: &Diagnostic) -> &'static str {
    match d.severity() {
        Severity::Note => "note",
        Severity::Error => "error",
    }
}

/// Every `.toml` file under `dir`, sorted.
fn files_under(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for p in paths {
        if p.is_dir() {
            out.extend(files_under(&p));
        } else if p.extension().is_some_and(|e| e == "toml") {
            out.push(p);
        }
    }
    out
}

/// The area a file is: its path below `dir` without `.toml`, or its stem if it is elsewhere.
fn area_of(file: &Path, dir: &Path) -> String {
    let rel = file
        .strip_prefix(dir)
        .unwrap_or_else(|_| Path::new(file.file_name().unwrap_or_default()));
    rel.with_extension("").to_string_lossy().into_owned()
}

pub fn run(args: &[String], store: &Store) -> Outcome {
    let mut dir = store.dir(Source::User).to_path_buf();
    let mut names = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--dir" => match it.next() {
                Some(d) => dir = PathBuf::from(d),
                None => return Outcome::usage("--dir needs a folder"),
            },
            flag if flag.starts_with("--") => {
                return Outcome::usage(&format!("unknown option `{flag}`"));
            }
            name => names.push(name.to_owned()),
        }
    }
    let files: Vec<PathBuf> = if names.is_empty() {
        files_under(&dir)
    } else {
        names
            .iter()
            .map(|n| {
                if n.ends_with(".toml")
                    || n.contains(std::path::MAIN_SEPARATOR) && Path::new(n).is_file()
                {
                    PathBuf::from(n)
                } else {
                    dir.join(format!("{n}.toml"))
                }
            })
            .collect()
    };
    let mut out = String::new();
    let mut failed = false;
    for file in files {
        let shown = file.display();
        let text = match std::fs::read(&file) {
            Ok(b) => String::from_utf8_lossy(&b).into_owned(),
            Err(e)
                if e.kind() == std::io::ErrorKind::NotFound && names_area(&names, &file, &dir) =>
            {
                continue;
            }
            Err(e) => {
                out.push_str(&format!("{shown}:1:1: error: cannot read the file: {e}\n"));
                failed = true;
                continue;
            }
        };
        let schema = schema_for(&area_of(&file, &dir));
        let (_, diagnostics) = resolve(
            &schema,
            &[Layer {
                source: Source::User,
                text: &text,
            }],
        );
        let mut diagnostics = diagnostics;
        diagnostics.sort_by_key(|d| (d.line, d.column));
        for d in diagnostics {
            failed |= d.severity() == Severity::Error;
            out.push_str(&format!(
                "{shown}:{}:{}: {}: {}\n",
                d.line,
                d.column,
                severity(&d),
                message(&d)
            ));
        }
    }
    Outcome {
        stdout: out,
        stderr: String::new(),
        code: u8::from(failed),
    }
}

/// An area named on the command line that has no file is fine: it is all defaults.
fn names_area(names: &[String], file: &Path, dir: &Path) -> bool {
    names
        .iter()
        .any(|n| !n.ends_with(".toml") && dir.join(format!("{n}.toml")) == file)
}
