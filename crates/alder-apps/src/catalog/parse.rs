use alder_domain::AppId;

use super::entry::{Action, AppEntry, GroveName, IconName, Origin};
use super::mime::MimeType;

/// Reads a desktop entry (the text of a `.desktop` file) as [`AppEntry`] `id`.
///
/// Total: any text returns, and nothing panics. `None` when the text is not an app Alder can
/// list: no `[Desktop Entry]` group, a `Type` other than `Application`, no `Name`, an `id` that is
/// not an app id, or an `X-Groves-Grove` that is not a [`GroveName`] (a grove's app must never
/// pass as a host app, so it is left out rather than misplaced).
///
/// What it reads: `Name`, `GenericName`, `Keywords`, `Icon`, `Categories`, `MimeType` (an entry
/// that is not a valid type is skipped, the rest kept), `NoDisplay`, `Hidden`, `Actions` with each
/// `[Desktop Action x]` group's `Name`, `X-Flatpak` and `X-Groves-Grove`. Localised keys
/// (`Name[de]`) are ignored: the text is the untranslated one, and the adapter localises.
/// `OnlyShowIn` and `NotShowIn` are not read. A second group of the same name, and the keys of an
/// unknown group, are ignored; the first occurrence of a key wins.
pub fn parse_entry(id: &str, text: &str) -> Option<AppEntry> {
    let id = AppId::parse(id)?;
    let mut main: Vec<(&str, &str)> = Vec::new();
    let mut actions: Vec<(&str, Vec<(&str, &str)>)> = Vec::new();
    let mut in_main = false;
    let mut seen_main = false;
    let mut current: Option<usize> = None;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(group) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            in_main = false;
            current = None;
            if group == "Desktop Entry" && !seen_main {
                in_main = true;
                seen_main = true;
            } else if let Some(name) = group.strip_prefix("Desktop Action ")
                && !actions.iter().any(|(n, _)| *n == name)
            {
                actions.push((name, Vec::new()));
                current = actions.len().checked_sub(1);
            }
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim_start());
        if key.contains('[') {
            continue;
        }
        if in_main {
            main.push((key, value));
        } else if let Some(fields) = current.and_then(|i| actions.get_mut(i)) {
            fields.1.push((key, value));
        }
    }
    let get = |k: &str| main.iter().find(|(key, _)| *key == k).map(|(_, v)| *v);
    if !seen_main || get("Type") != Some("Application") {
        return None;
    }
    let name = unescape(get("Name")?);
    if name.is_empty() {
        return None;
    }
    let origin = match get("X-Groves-Grove") {
        Some(g) => Origin::Grove(GroveName::parse(g.trim())?),
        None if get("X-Flatpak").is_some() => Origin::Flatpak,
        None => Origin::Host,
    };
    let list = |k: &str| get(k).map(split_list).unwrap_or_default();
    let flag = |k: &str| get(k).is_some_and(|v| v.trim() == "true");
    let listed: Vec<Action> = list("Actions")
        .into_iter()
        .filter_map(|aid| {
            let fields = &actions.iter().find(|(n, _)| *n == aid)?.1;
            let (_, n) = fields.iter().find(|(k, _)| *k == "Name")?;
            Some(Action {
                id: aid,
                name: unescape(n),
            })
        })
        .collect();
    Some(AppEntry {
        id,
        name,
        generic_name: get("GenericName").map(unescape).filter(|s| !s.is_empty()),
        keywords: list("Keywords"),
        icon: get("Icon").and_then(IconName::new),
        categories: list("Categories"),
        mime_types: list("MimeType")
            .iter()
            .filter_map(|m| MimeType::parse(m.trim()).ok())
            .collect(),
        actions: listed,
        shown: !(flag("NoDisplay") || flag("Hidden")),
        origin,
    })
}

/// A string value with the escapes the specification defines: `\s`, `\n`, `\t`, `\r`, `\\`.
/// Anything else after a backslash is kept as written.
fn unescape(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let mut chars = v.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some(';') => out.push(';'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// A list value: items separated by `;`, `\;` inside an item, empty items dropped.
fn split_list(v: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut item = String::new();
    let mut chars = v.chars();
    while let Some(c) = chars.next() {
        match c {
            ';' => {
                items.push(core::mem::take(&mut item));
            }
            '\\' => match chars.next() {
                Some(';') => item.push(';'),
                Some(other) => {
                    item.push('\\');
                    item.push(other);
                }
                None => item.push('\\'),
            },
            other => item.push(other),
        }
    }
    items.push(item);
    items
        .iter()
        .map(|i| unescape(i.trim()))
        .filter(|i| !i.is_empty())
        .collect()
}
