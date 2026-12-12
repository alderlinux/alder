//! Layered resolution: the first valid value of each key, else its default. Total.

use std::collections::BTreeMap;

use toml_edit::{Document, Item};

use crate::config::{Config, Diagnostic, Layer, Origin, Source};
use crate::schema::{Key, Schema};
use crate::value::{Kind, Reason, Value};

/// One-based line and column of a byte offset in `text` (1, 1 if it is out of range).
pub fn line_col(text: &str, offset: usize) -> (u32, u32) {
    let Some(before) = text.get(..offset) else {
        return (1, 1);
    };
    let line = before.matches('\n').count().saturating_add(1);
    let column = before
        .rsplit('\n')
        .next()
        .map_or(0, |l| l.chars().count())
        .saturating_add(1);
    (clamp(line), clamp(column))
}

fn clamp(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// The syntax diagnostic of a text that is not TOML, or `None` if it parses.
pub fn syntax_problem(source: Source, text: &str) -> Option<Diagnostic> {
    let err = Document::parse(text).err()?;
    let (line, column) = err.span().map_or((1, 1), |s| line_col(text, s.start));
    Some(Diagnostic {
        source,
        line,
        column,
        key: None,
        reason: Reason::Syntax(err.message().to_owned()),
    })
}

/// A TOML item as a [`Value`]; `None` for what the contract has no value for (a date).
pub(crate) fn item_value(item: &Item) -> Option<Value> {
    match item {
        Item::None => None,
        Item::Value(v) => toml_value(v),
        Item::Table(t) => table_value(t),
        Item::ArrayOfTables(a) => a
            .iter()
            .map(|t| table_value(t))
            .collect::<Option<Vec<_>>>()
            .map(Value::List),
    }
}

fn toml_value(v: &toml_edit::Value) -> Option<Value> {
    match v {
        toml_edit::Value::String(s) => Some(Value::Text(s.value().clone())),
        toml_edit::Value::Integer(i) => Some(Value::Int(*i.value())),
        toml_edit::Value::Float(f) => Some(Value::Num(*f.value())),
        toml_edit::Value::Boolean(b) => Some(Value::Bool(*b.value())),
        toml_edit::Value::Datetime(_) => None,
        toml_edit::Value::Array(a) => a
            .iter()
            .map(toml_value)
            .collect::<Option<Vec<_>>>()
            .map(Value::List),
        toml_edit::Value::InlineTable(t) => table_value(t),
    }
}

fn table_value(t: &dyn toml_edit::TableLike) -> Option<Value> {
    t.iter()
        .map(|(k, v)| item_value(v).map(|v| (k.to_owned(), v)))
        .collect::<Option<BTreeMap<_, _>>>()
        .map(Value::Table)
}

/// The item at a dotted path.
pub(crate) fn lookup<'a>(root: &'a Item, path: &str) -> Option<&'a Item> {
    path.split('.')
        .try_fold(root, |item, seg| item.as_table_like()?.get(seg))
}

fn span_of(text: &str, item: &Item) -> (u32, u32) {
    item.span().map_or((1, 1), |s| line_col(text, s.start))
}

struct Parsed<'a> {
    source: Source,
    text: &'a str,
    doc: Document<&'a str>,
}

/// Resolves `schema` over `layers` (highest priority first); the schema's defaults sit
/// underneath. Never fails: a text that does not parse contributes nothing and a wrong value
/// contributes nothing for its key, each with a [`Diagnostic`].
pub fn resolve(schema: &Schema, layers: &[Layer<'_>]) -> (Config, Vec<Diagnostic>) {
    let mut diagnostics = Vec::new();
    let mut parsed = Vec::new();
    for layer in layers {
        match Document::parse(layer.text) {
            Ok(doc) => parsed.push(Parsed {
                source: layer.source,
                text: layer.text,
                doc,
            }),
            Err(_) => diagnostics.extend(syntax_problem(layer.source, layer.text)),
        }
    }
    let mut config = Config::default();
    for key in schema.keys {
        if let Some(entry) = resolve_key(key, &parsed, &mut diagnostics) {
            config.values.insert(key.path.to_owned(), entry);
        }
    }
    for p in &parsed {
        unknown_keys(schema, p, &mut diagnostics);
    }
    (config, diagnostics)
}

/// The item a layer has for `key`: under its path, else under an earlier name (with a note).
fn find<'a>(key: &Key, p: &'a Parsed<'_>, diagnostics: &mut Vec<Diagnostic>) -> Option<&'a Item> {
    let root = p.doc.as_item();
    if let Some(item) = lookup(root, key.path) {
        return Some(item);
    }
    let (name, item) = key
        .earlier
        .iter()
        .find_map(|n| lookup(root, n).map(|i| (*n, i)))?;
    let (line, column) = span_of(p.text, item);
    diagnostics.push(Diagnostic {
        source: p.source,
        line,
        column,
        key: Some(name.to_owned()),
        reason: Reason::EarlierName {
            current: key.path.to_owned(),
        },
    });
    Some(item)
}

/// A layer's valid value for `key`, or the diagnostic that says why it has none.
fn valid(
    key: &Key,
    p: &Parsed<'_>,
    item: &Item,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<Value> {
    let outcome = match item_value(item) {
        Some(v) => key.kind.coerce(&v),
        None => Err(Reason::WrongKind {
            expected: key.kind.describe(),
        }),
    };
    match outcome {
        Ok(v) => Some(v),
        Err(reason) => {
            let (line, column) = span_of(p.text, item);
            diagnostics.push(Diagnostic {
                source: p.source,
                line,
                column,
                key: Some(key.path.to_owned()),
                reason,
            });
            None
        }
    }
}

fn resolve_key(
    key: &Key,
    parsed: &[Parsed<'_>],
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<(Value, Origin)> {
    if matches!(key.kind, Kind::Table(_)) {
        // Key by key across layers: the lowest first, each higher one overlaying it.
        let mut merged: Option<(BTreeMap<String, Value>, Origin)> = None;
        for p in parsed.iter().rev() {
            let Some(item) = find(key, p, diagnostics) else {
                continue;
            };
            if let Some(Value::Table(t)) = valid(key, p, item, diagnostics) {
                let (map, origin) =
                    merged.get_or_insert_with(|| (BTreeMap::new(), Origin::Layer(p.source)));
                map.extend(t);
                *origin = Origin::Layer(p.source);
            }
        }
        return merged.map(|(m, o)| (Value::Table(m), o));
    }
    for p in parsed {
        let Some(item) = find(key, p, diagnostics) else {
            continue;
        };
        if let Some(v) = valid(key, p, item, diagnostics) {
            return Some((v, Origin::Layer(p.source)));
        }
    }
    None
}

/// The paths of every leaf (a value that is not a table) of a document.
fn leaves(item: &Item, prefix: &str, out: &mut Vec<(String, (usize, usize))>) {
    let Some(table) = item.as_table_like() else {
        return;
    };
    for (name, child) in table.iter() {
        let path = if prefix.is_empty() {
            name.to_owned()
        } else {
            format!("{prefix}.{name}")
        };
        if child.as_table_like().is_some() {
            leaves(child, &path, out);
        } else {
            let span = child.span().map_or((0, 0), |s| (s.start, s.end));
            out.push((path, span));
        }
    }
}

fn known(schema: &Schema, path: &str) -> bool {
    schema.keys.iter().any(|k| {
        let under = |name: &str| {
            path == name
                || (matches!(k.kind, Kind::Table(_))
                    && path.strip_prefix(name).is_some_and(|r| r.starts_with('.')))
        };
        under(k.path) || k.earlier.iter().any(|e| under(e))
    })
}

fn unknown_keys(schema: &Schema, p: &Parsed<'_>, diagnostics: &mut Vec<Diagnostic>) {
    let mut found = Vec::new();
    leaves(p.doc.as_item(), "", &mut found);
    for (path, (start, _)) in found {
        if known(schema, &path) {
            continue;
        }
        let (line, column) = line_col(p.text, start);
        diagnostics.push(Diagnostic {
            source: p.source,
            line,
            column,
            key: Some(path.clone()),
            reason: Reason::UnknownKey {
                nearest: nearest(schema, &path),
            },
        });
    }
}

/// The schema key closest to `path` by edit distance, if one is close enough to be a typo.
pub fn nearest(schema: &Schema, path: &str) -> Option<String> {
    let limit = path.chars().count().checked_div(3).unwrap_or(0).max(2);
    schema
        .keys
        .iter()
        .map(|k| (distance(k.path, path), k.path))
        .filter(|(d, _)| *d <= limit)
        .min()
        .map(|(_, p)| p.to_owned())
}

fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut diag = row.first().copied().unwrap_or(0);
        if let Some(first) = row.first_mut() {
            *first = i.saturating_add(1);
        }
        let mut left = i.saturating_add(1);
        for (j, cb) in b.iter().enumerate() {
            let up = row.get(j.saturating_add(1)).copied().unwrap_or(0);
            let cost = usize::from(ca != *cb);
            let here = diag
                .saturating_add(cost)
                .min(up.saturating_add(1))
                .min(left.saturating_add(1));
            if let Some(slot) = row.get_mut(j.saturating_add(1)) {
                *slot = here;
            }
            diag = up;
            left = here;
        }
    }
    row.last().copied().unwrap_or(0)
}
