//! What a configuration area is: its name, its keys, and what each key may hold.

use std::collections::BTreeMap;

use crate::value::{Kind, Value, default_accent};

/// A configuration area, such as `appearance` or `apps/terminal`. The name is also the path of
/// the area's file without `.toml`, under each of the three directories.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Area(&'static str);

impl Area {
    pub const fn new(name: &'static str) -> Area {
        Area(name)
    }

    pub const fn name(&self) -> &'static str {
        self.0
    }

    /// The file's path below a configuration directory: `appearance.toml`.
    pub fn file(&self) -> String {
        format!("{}.toml", self.0)
    }
}

/// A key's value when no layer gives one. Plain data, so a schema can be a `static`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fallback {
    Bool(bool),
    Int(i64),
    Num(f64),
    Text(&'static str),
    /// A list of words.
    Texts(&'static [&'static str]),
    /// The tokens' own default accent.
    Accent,
    /// An empty list or table.
    Empty,
}

/// One key of an area.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key {
    /// Dotted path inside the file: `fonts.interface` is `interface` in the `[fonts]` table.
    pub path: &'static str,
    pub kind: Kind,
    pub fallback: Fallback,
    /// One line, shown in the generated files and the reference page.
    pub description: &'static str,
    /// Names this key used to have, newest first. They are read when `path` is absent.
    pub earlier: &'static [&'static str],
}

impl Key {
    /// The key's default as a value (always of the key's kind, or an empty value if the
    /// schema's author gave a default that does not fit, which a test of the area catches).
    pub fn default_value(&self) -> Value {
        let v = match self.fallback {
            Fallback::Bool(b) => Value::Bool(b),
            Fallback::Int(i) => Value::Int(i),
            Fallback::Num(n) => Value::Num(n),
            Fallback::Text(t) => Value::text(t),
            Fallback::Texts(ts) => Value::List(ts.iter().map(|t| Value::text(t)).collect()),
            Fallback::Accent => Value::Text(default_accent()),
            Fallback::Empty => match self.kind {
                Kind::Table(_) => Value::Table(BTreeMap::new()),
                Kind::Bool
                | Kind::Int { .. }
                | Kind::Num { .. }
                | Kind::Text
                | Kind::OneOf(_)
                | Kind::Font
                | Kind::Accent
                | Kind::App
                | Kind::Chord
                | Kind::Path
                | Kind::Binding
                | Kind::List(_) => Value::List(Vec::new()),
            },
        };
        self.kind.coerce(&v).unwrap_or(v)
    }
}

/// An area and its keys.
#[derive(Clone, Copy, Debug)]
pub struct Schema {
    pub area: Area,
    pub keys: &'static [Key],
}

impl Schema {
    pub const fn new(area: Area, keys: &'static [Key]) -> Schema {
        Schema { area, keys }
    }

    pub fn key(&self, path: &str) -> Option<&'static Key> {
        self.keys.iter().find(|k| k.path == path)
    }

    /// The key a path names, counting earlier names too.
    pub fn key_named(&self, path: &str) -> Option<&'static Key> {
        self.keys
            .iter()
            .find(|k| k.path == path || k.earlier.contains(&path))
    }
}
