//! The effective configuration of an area, and the diagnostics that come with reading it.

use std::collections::BTreeMap;

use crate::schema::{Key, Schema};
use crate::value::{Reason, Severity, Value};

/// Where a layer's text came from. Order is priority: `User` wins over `Admin` over `Image`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Source {
    /// `~/.config/alder`
    User,
    /// `/etc/alder`
    Admin,
    /// `/usr/share/alder/defaults`
    Image,
}

/// One layer's text. A layer that does not exist is simply not in the list.
#[derive(Clone, Copy, Debug)]
pub struct Layer<'a> {
    pub source: Source,
    pub text: &'a str,
}

/// Where a value in a [`Config`] came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Layer(Source),
    Default,
}

/// A problem or note about a layer's text.
#[derive(Clone, Debug, PartialEq)]
pub struct Diagnostic {
    pub source: Source,
    /// One-based; 1 when the position is not known.
    pub line: u32,
    pub column: u32,
    pub key: Option<String>,
    pub reason: Reason,
}

impl Diagnostic {
    pub fn severity(&self) -> Severity {
        self.reason.severity()
    }

    /// What is wrong, in a sentence a person can act on.
    pub fn message(&self) -> String {
        let key = self.key.as_deref().unwrap_or("");
        match &self.reason {
            Reason::Syntax(m) => m.clone(),
            Reason::WrongKind { expected } => format!("{key} must be {expected}"),
            Reason::OutOfRange { min, max } => format!("{key} must be between {min} and {max}"),
            Reason::UnknownValue { found, allowed } => {
                let shown: Vec<&str> = allowed.iter().take(12).map(String::as_str).collect();
                if key.is_empty() {
                    format!("\"{found}\" is not one of: {}", shown.join(", "))
                } else {
                    format!("{key}: \"{found}\" is not one of: {}", shown.join(", "))
                }
            }
            Reason::UnknownKey { nearest: Some(n) } => {
                format!("unknown key {key} (did you mean {n}?)")
            }
            Reason::UnknownKey { nearest: None } => format!("unknown key {key}"),
            Reason::EarlierName { current } => format!("{key} is an earlier name of {current}"),
        }
    }
}

/// The value of every key of a schema, and where each came from.
#[tauten::persisted]
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Config {
    pub(crate) values: BTreeMap<String, (Value, Origin)>,
}

impl Config {
    /// The value of `key`: the layered one, else the key's default. Total.
    pub fn value(&self, key: &Key) -> Value {
        self.values
            .get(key.path)
            .map_or_else(|| key.default_value(), |(v, _)| v.clone())
    }

    /// Where `key`'s value came from.
    pub fn origin(&self, key: &Key) -> Origin {
        self.values
            .get(key.path)
            .map_or(Origin::Default, |(_, o)| *o)
    }

    /// The boolean at `key` (the key's default if it holds something else).
    pub fn bool(&self, key: &Key) -> bool {
        match self.value(key) {
            Value::Bool(b) => b,
            Value::Int(_) | Value::Num(_) | Value::Text(_) | Value::List(_) | Value::Table(_) => {
                false
            }
        }
    }

    pub fn int(&self, key: &Key) -> i64 {
        match self.value(key) {
            Value::Int(i) => i,
            Value::Bool(_) | Value::Num(_) | Value::Text(_) | Value::List(_) | Value::Table(_) => 0,
        }
    }

    pub fn num(&self, key: &Key) -> f64 {
        match self.value(key) {
            Value::Num(n) => n,
            Value::Bool(_) | Value::Int(_) | Value::Text(_) | Value::List(_) | Value::Table(_) => {
                0.0
            }
        }
    }

    pub fn text(&self, key: &Key) -> String {
        match self.value(key) {
            Value::Text(t) => t,
            Value::Bool(_) | Value::Int(_) | Value::Num(_) | Value::List(_) | Value::Table(_) => {
                String::new()
            }
        }
    }

    pub fn list(&self, key: &Key) -> Vec<Value> {
        match self.value(key) {
            Value::List(l) => l,
            Value::Bool(_) | Value::Int(_) | Value::Num(_) | Value::Text(_) | Value::Table(_) => {
                Vec::new()
            }
        }
    }

    pub fn table(&self, key: &Key) -> BTreeMap<String, Value> {
        match self.value(key) {
            Value::Table(t) => t,
            Value::Bool(_) | Value::Int(_) | Value::Num(_) | Value::Text(_) | Value::List(_) => {
                BTreeMap::new()
            }
        }
    }

    /// The paths of the keys whose value differs from `other`'s.
    pub fn changed_from(&self, other: &Config, schema: &Schema) -> Vec<String> {
        schema
            .keys
            .iter()
            .filter(|k| self.value(k) != other.value(k))
            .map(|k| k.path.to_owned())
            .collect()
    }
}
