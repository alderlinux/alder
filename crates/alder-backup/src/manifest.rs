//! The manifest: the one small file (`backup.json`) beside a backup's `Home/` folder. It is the
//! only format Alder invents here. Its presence means the copy beside it is whole, so it is
//! written last.

use std::collections::BTreeMap;
use std::fmt;

use alder_fileops::{Mtime, Name, Path, Size};
use serde_json::{Map, Value, json};

use crate::exclude::{Exclusions, Rule};
use crate::types::{Counts, Outcome};

/// The format number [`render`] writes and [`parse`] accepts. A change of shape is a new number.
pub const FORMAT: u64 = 1;

/// A grove's own versioned settings record. Backup carries it and never interprets it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroveSettings(Value);

impl GroveSettings {
    pub fn new(value: Value) -> Self {
        Self(value)
    }
    pub fn json(&self) -> &Value {
        &self.0
    }
}

/// What a restore needs to rebuild one grove.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroveRecord {
    /// A single path component: a grove's home is `~/Groves/<name>`.
    pub name: Name,
    /// The image the grove is created from.
    pub image: String,
    pub settings: GroveSettings,
}

/// Source-file identity recorded beside a backup so the next run can verify
/// `(size, mtime, ctime, inode, mode)` before hard-linking (FH2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FileStamp {
    pub ctime: Option<u64>,
    pub inode: Option<u64>,
}

/// The manifest of one backup.
#[tauten::persisted]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    pub created: Mtime,
    /// The computer's name; also the folder under `Alder Backup/`.
    pub computer: Name,
    /// The Home that was copied, as it was on that computer.
    pub home: Path,
    pub groves: Vec<GroveRecord>,
    pub exclusions: Exclusions,
    pub outcome: Outcome,
    /// Optional per-file `(ctime, inode)` source stamps for sound hard-link deduplication (FH2).
    /// Absent in older v1 manifests and deserialized as empty.
    pub files: BTreeMap<Path, FileStamp>,
}

/// Why a manifest was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManifestError {
    NotJson,
    /// A `format` this version does not know; the number is the file's.
    UnknownFormat(u64),
    Missing(&'static str),
    Invalid(&'static str),
    /// A grove name that is not a single path component.
    BadGroveName(String),
}

impl fmt::Display for ManifestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ManifestError::NotJson => f.write_str("not a manifest: not JSON"),
            ManifestError::UnknownFormat(n) => write!(f, "manifest format {n} is not known"),
            ManifestError::Missing(k) => write!(f, "manifest has no `{k}`"),
            ManifestError::Invalid(k) => write!(f, "manifest `{k}` is not valid"),
            ManifestError::BadGroveName(n) => write!(f, "`{n}` is not a grove name"),
        }
    }
}

impl std::error::Error for ManifestError {}

pub(crate) fn counts_json(c: &Counts) -> Value {
    json!({ "files": c.files, "bytes": c.bytes.bytes() })
}

pub(crate) fn rule_json(rule: &Rule) -> Value {
    match rule {
        Rule::Caches => json!("caches"),
        Rule::Trash => json!("trash"),
        Rule::TaggedCacheFolders => json!("tagged-cache-folders"),
        Rule::NodeModules => json!("node-modules"),
        Rule::Containers => json!("containers"),
        Rule::FlatpakApps => json!("flatpak-apps"),
        Rule::Folder(p) => json!({ "folder": p.to_string() }),
    }
}

/// The manifest as text. Reading it back with [`parse`] gives the same manifest (HB8).
#[tauten::pure]
pub fn render(m: &Manifest) -> String {
    let groves: Vec<Value> = m
        .groves
        .iter()
        .map(|g| {
            json!({
                "name": g.name.as_str(),
                "image": g.image,
                "settings": g.settings.json(),
            })
        })
        .collect();
    let unreadable: Vec<String> = m.outcome.unreadable.iter().map(Path::to_string).collect();
    let mut root = Map::new();
    root.insert("format".to_owned(), json!(FORMAT));
    root.insert("created".to_owned(), json!(m.created.millis()));
    root.insert("computer".to_owned(), json!(m.computer.as_str()));
    root.insert("home".to_owned(), json!(m.home.to_string()));
    root.insert("groves".to_owned(), Value::Array(groves));
    root.insert(
        "exclusions".to_owned(),
        Value::Array(m.exclusions.rules().map(rule_json).collect()),
    );
    root.insert(
        "outcome".to_owned(),
        json!({
            "copied": counts_json(&m.outcome.copied),
            "unchanged": counts_json(&m.outcome.unchanged),
            "left_out": counts_json(&m.outcome.left_out),
            "unreadable": unreadable,
        }),
    );
    if !m.files.is_empty() {
        let mut files = Map::new();
        for (p, stamp) in &m.files {
            let mut entry = Map::new();
            if let Some(ctime) = stamp.ctime {
                entry.insert("ctime".to_owned(), json!(ctime));
            }
            if let Some(inode) = stamp.inode {
                entry.insert("inode".to_owned(), json!(inode));
            }
            files.insert(p.to_string(), Value::Object(entry));
        }
        root.insert("files".to_owned(), Value::Object(files));
    }
    serde_json::to_string_pretty(&Value::Object(root)).unwrap_or_default()
}

pub(crate) fn field<'a>(
    obj: &'a Map<String, Value>,
    key: &'static str,
) -> Result<&'a Value, ManifestError> {
    obj.get(key).ok_or(ManifestError::Missing(key))
}

pub(crate) fn text<'a>(
    obj: &'a Map<String, Value>,
    key: &'static str,
) -> Result<&'a str, ManifestError> {
    field(obj, key)?.as_str().ok_or(ManifestError::Invalid(key))
}

pub(crate) fn number(obj: &Map<String, Value>, key: &'static str) -> Result<u64, ManifestError> {
    field(obj, key)?.as_u64().ok_or(ManifestError::Invalid(key))
}

pub(crate) fn object<'a>(
    value: &'a Value,
    key: &'static str,
) -> Result<&'a Map<String, Value>, ManifestError> {
    value.as_object().ok_or(ManifestError::Invalid(key))
}

pub(crate) fn list<'a>(
    obj: &'a Map<String, Value>,
    key: &'static str,
) -> Result<&'a [Value], ManifestError> {
    field(obj, key)?
        .as_array()
        .map(Vec::as_slice)
        .ok_or(ManifestError::Invalid(key))
}

pub(crate) fn path(text: &str, key: &'static str) -> Result<Path, ManifestError> {
    Path::parse(text).ok().ok_or(ManifestError::Invalid(key))
}

pub(crate) fn counts(obj: &Map<String, Value>, key: &'static str) -> Result<Counts, ManifestError> {
    let c = object(field(obj, key)?, key)?;
    Ok(Counts {
        files: number(c, "files")?,
        bytes: Size::new(number(c, "bytes")?),
    })
}

pub(crate) fn rule(value: &Value) -> Result<Rule, ManifestError> {
    const BAD: ManifestError = ManifestError::Invalid("exclusions");
    if let Some(name) = value.as_str() {
        return match name {
            "caches" => Ok(Rule::Caches),
            "trash" => Ok(Rule::Trash),
            "tagged-cache-folders" => Ok(Rule::TaggedCacheFolders),
            "node-modules" => Ok(Rule::NodeModules),
            "containers" => Ok(Rule::Containers),
            "flatpak-apps" => Ok(Rule::FlatpakApps),
            _ => Err(BAD),
        };
    }
    let folder = value
        .as_object()
        .and_then(|o| o.get("folder"))
        .and_then(Value::as_str)
        .ok_or(BAD)?;
    Ok(Rule::Folder(path(folder, "exclusions")?))
}

fn grove(value: &Value) -> Result<GroveRecord, ManifestError> {
    let g = object(value, "groves")?;
    let raw = text(g, "name")?;
    let name = Name::new(raw)
        .ok()
        .ok_or_else(|| ManifestError::BadGroveName(raw.to_owned()))?;
    Ok(GroveRecord {
        name,
        image: text(g, "image")?.to_owned(),
        settings: GroveSettings(field(g, "settings")?.clone()),
    })
}

/// Reads a manifest. Total: arbitrary bytes give an error, never a panic. A `format` it does not
/// know is refused with that number; a grove name that is not a single path component is refused.
pub fn parse(bytes: &[u8]) -> Result<Manifest, ManifestError> {
    let value: Value = serde_json::from_slice(bytes)
        .ok()
        .ok_or(ManifestError::NotJson)?;
    let root = value.as_object().ok_or(ManifestError::NotJson)?;
    let format = field(root, "format")?
        .as_u64()
        .ok_or(ManifestError::Invalid("format"))?;
    if format != FORMAT {
        return Err(ManifestError::UnknownFormat(format));
    }
    let outcome = object(field(root, "outcome")?, "outcome")?;
    let mut unreadable = Vec::new();
    for item in list(outcome, "unreadable")? {
        let p = item.as_str().ok_or(ManifestError::Invalid("unreadable"))?;
        unreadable.push(path(p, "unreadable")?);
    }
    let mut groves = Vec::new();
    for item in list(root, "groves")? {
        groves.push(grove(item)?);
    }
    let mut rules = Vec::new();
    for item in list(root, "exclusions")? {
        rules.push(rule(item)?);
    }
    let mut files = BTreeMap::new();
    if let Some(raw_files) = root.get("files") {
        let map = object(raw_files, "files")?;
        for (k, v) in map {
            let file_path = path(k, "files")?;
            let entry = object(v, "files")?;
            let ctime = match entry.get("ctime") {
                None | Some(Value::Null) => None,
                Some(v) => Some(v.as_u64().ok_or(ManifestError::Invalid("files"))?),
            };
            let inode = match entry.get("inode") {
                None | Some(Value::Null) => None,
                Some(v) => Some(v.as_u64().ok_or(ManifestError::Invalid("files"))?),
            };
            files.insert(file_path, FileStamp { ctime, inode });
        }
    }
    Ok(Manifest {
        created: Mtime::new(number(root, "created")?),
        computer: Name::new(text(root, "computer")?)
            .ok()
            .ok_or(ManifestError::Invalid("computer"))?,
        home: path(text(root, "home")?, "home")?,
        groves,
        exclusions: Exclusions::from_rules(rules),
        outcome: Outcome {
            copied: counts(outcome, "copied")?,
            unchanged: counts(outcome, "unchanged")?,
            left_out: counts(outcome, "left_out")?,
            unreadable,
        },
        files,
    })
}
