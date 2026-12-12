//! Changing one key of a file's text and nothing else.

use toml_edit::{DocumentMut, Item, TableLike};

use crate::resolve::{item_value, line_col, lookup};
use crate::schema::Key;
use crate::value::{Reason, Value};

/// Why an edit was refused. Nothing is produced in any of these cases.
#[derive(Clone, Debug, PartialEq)]
pub enum EditError {
    /// The schema would not accept the value.
    Rejected(Reason),
    /// The text is not TOML (so there is nothing to edit in place).
    Syntax {
        line: u32,
        column: u32,
        message: String,
    },
    /// A part of the key's path holds a value that is not a table.
    NotATable(String),
    /// The edit did not read back as written; the text was left alone.
    Unreadable,
}

fn to_toml(v: &Value) -> toml_edit::Value {
    match v {
        Value::Bool(b) => toml_edit::Value::from(*b),
        Value::Int(i) => toml_edit::Value::from(*i),
        Value::Num(n) => toml_edit::Value::from(*n),
        Value::Text(t) => toml_edit::Value::from(t.as_str()),
        Value::List(items) => toml_edit::Value::Array(items.iter().map(to_toml).collect()),
        Value::Table(map) => {
            let mut t = toml_edit::InlineTable::new();
            for (k, v) in map {
                t.insert(k, to_toml(v));
            }
            toml_edit::Value::InlineTable(t)
        }
    }
}

/// A value as TOML text (an inline form): `"dark"`, `3`, `["a", "b"]`, `{ x = 1 }`.
pub fn render(value: &Value) -> String {
    to_toml(value).to_string().trim().to_owned()
}

fn parse(text: &str) -> Result<DocumentMut, EditError> {
    text.parse::<DocumentMut>().map_err(|e| {
        let (line, column) = e.span().map_or((1, 1), |s| line_col(text, s.start));
        EditError::Syntax {
            line,
            column,
            message: e.message().to_owned(),
        }
    })
}

/// The table that holds `path`'s last segment, creating the tables on the way.
fn parent_mut<'a>(
    root: &'a mut Item,
    segments: &[&str],
    create: bool,
) -> Result<Option<&'a mut dyn TableLike>, EditError> {
    let mut cur: &mut dyn TableLike = root
        .as_table_like_mut()
        .ok_or_else(|| EditError::NotATable(String::new()))?;
    for seg in segments {
        if cur.get(seg).is_none() {
            if !create {
                return Ok(None);
            }
            let mut t = toml_edit::Table::new();
            t.set_implicit(true);
            cur.insert(seg, Item::Table(t));
        }
        cur = cur
            .get_mut(seg)
            .and_then(Item::as_table_like_mut)
            .ok_or_else(|| EditError::NotATable((*seg).to_owned()))?;
    }
    Ok(Some(cur))
}

fn split(path: &str) -> (Vec<&str>, &str) {
    let mut segs: Vec<&str> = path.split('.').collect();
    let last = segs.pop().unwrap_or(path);
    (segs, last)
}

fn present_value(doc: &DocumentMut, key: &Key, path: &str) -> Option<Value> {
    let item = lookup(doc.as_item(), path)?;
    key.kind.coerce(&item_value(item)?).ok()
}

/// `text` with `key` set to `value`: it parses, reads back `value`, and is byte-identical to
/// `text` outside the edited item (comments, order, spacing and unknown keys stay). Setting a
/// key to the value it already has returns `text` unchanged. A key found under an earlier name
/// is written under its current name, with its comments, and the earlier name is removed.
///
/// # Errors
///
/// [`EditError`]; nothing is produced then.
pub fn edit(text: &str, key: &Key, value: Value) -> Result<String, EditError> {
    let value = key.kind.coerce(&value).map_err(EditError::Rejected)?;
    let mut doc = parse(text)?;
    let has_earlier = key
        .earlier
        .iter()
        .any(|n| lookup(doc.as_item(), n).is_some());
    if !has_earlier && present_value(&doc, key, key.path).as_ref() == Some(&value) {
        return Ok(text.to_owned());
    }
    let (segments, last) = split(key.path);
    let mut new = to_toml(&value);
    // A key that moves from an earlier name takes its comments with it.
    let carried = (lookup(doc.as_item(), key.path).is_none())
        .then(|| key.earlier.iter().find_map(|n| decor_of(&mut doc, n)))
        .flatten();
    if let Some((_, value_decor)) = &carried {
        *new.decor_mut() = value_decor.clone();
    }
    let Some(parent) = parent_mut(doc.as_item_mut(), &segments, true)? else {
        return Err(EditError::Unreadable);
    };
    match parent.get_mut(last) {
        Some(item) => {
            if let Item::Value(old) = item {
                *new.decor_mut() = old.decor().clone();
            }
            *item = Item::Value(new);
        }
        None => {
            parent.insert(last, Item::Value(new));
            if let (Some((key_decor, _)), Some(mut k)) = (carried, parent.key_mut(last)) {
                *k.leaf_decor_mut() = key_decor;
            }
        }
    }
    for name in key.earlier {
        remove_path(&mut doc, name);
    }
    let out = doc.to_string();
    let read_back = parse(&out)
        .ok()
        .and_then(|d| present_value(&d, key, key.path));
    if read_back.as_ref() == Some(&value) {
        Ok(out)
    } else {
        Err(EditError::Unreadable)
    }
}

/// The comments around the item at `path`: its key's and its value's.
fn decor_of(doc: &mut DocumentMut, path: &str) -> Option<(toml_edit::Decor, toml_edit::Decor)> {
    let (segments, last) = split(path);
    let parent = parent_mut(doc.as_item_mut(), &segments, false).ok()??;
    let (key, item) = parent.get_key_value(last)?;
    let value_decor = item.as_value().map(|v| v.decor().clone())?;
    Some((key.leaf_decor().clone(), value_decor))
}

fn remove_path(doc: &mut DocumentMut, path: &str) -> bool {
    let (segments, last) = split(path);
    match parent_mut(doc.as_item_mut(), &segments, false) {
        Ok(Some(parent)) => parent.remove(last).is_some(),
        _ => false,
    }
}

/// `text` without `key` (and without its earlier names), changing nothing else. Returns `text`
/// unchanged when the key is not there.
///
/// # Errors
///
/// [`EditError::Syntax`] when `text` is not TOML.
pub fn unset(text: &str, key: &Key) -> Result<String, EditError> {
    let mut doc = parse(text)?;
    let mut any = remove_path(&mut doc, key.path);
    for name in key.earlier {
        any |= remove_path(&mut doc, name);
    }
    Ok(if any {
        doc.to_string()
    } else {
        text.to_owned()
    })
}
