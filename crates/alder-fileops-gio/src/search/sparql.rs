//! The questions asked of LocalSearch and how its answers are read: pure functions over text,
//! checked against answers recorded from LocalSearch 3.12 (`tests/fixtures`).
//!
//! The index is asked over the session bus at `org.freedesktop.LocalSearch3`, object
//! `/org/freedesktop/Tracker3/Endpoint`, interface `org.freedesktop.Tracker3.Endpoint`, method
//! `Serialize(s query, h fd, i flags, i format, a{sv})` with flags `0` and format `2` (JSON-LD):
//! a `CONSTRUCT` of each file's `nie:url`, which is read as plain JSON. (`Query` writes a binary
//! stream of its own; it is not read.)

use alder_fileops::Path;
use alder_fileops::search::LookIn;
use gio::prelude::*;

use super::index::{Ask, IndexError};

/// Escapes `text` for a SPARQL string literal.
pub(crate) fn literal(text: &str) -> String {
    let mut out = String::with_capacity(text.len().saturating_add(2));
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The words of `text` as an FTS5 query that cannot carry an operator: letters and digits only,
/// the words AND, OR, NOT and NEAR made lower case, a `*` after the last. `None` if no word is
/// left.
pub(crate) fn fts_words(text: &str) -> Option<String> {
    let words: Vec<String> = text
        .split_whitespace()
        .map(|w| {
            w.chars()
                .filter(|c| c.is_alphanumeric())
                .collect::<String>()
        })
        .filter(|w| !w.is_empty())
        .map(|w| {
            if matches!(w.as_str(), "AND" | "OR" | "NOT" | "NEAR") {
                w.to_lowercase()
            } else {
                w
            }
        })
        .collect();
    let (last, rest) = words.split_last()?;
    let mut out = rest.join(" ");
    if !out.is_empty() {
        out.push(' ');
    }
    out.push_str(last);
    out.push('*');
    Some(out)
}

fn under_prefix(under: &Path) -> String {
    let uri = gio::File::for_path(under.to_string()).uri().to_string();
    if uri.ends_with('/') {
        uri
    } else {
        format!("{uri}/")
    }
}

/// The `CONSTRUCT` for what `ask` wants: files and folders (the index types both as
/// `nfo:FileDataObject`) under the folder whose name contains the text, or whose content matches
/// it, or both.
pub(crate) fn query(ask: &Ask) -> String {
    let prefix = literal(&under_prefix(&ask.under));
    let limit = ask.limit.saturating_mul(2).saturating_add(10);
    let by_name = format!(
        "{{ ?f nfo:fileName ?n . FILTER(CONTAINS(LCASE(?n), LCASE({}))) }}",
        literal(&ask.text)
    );
    let by_content = fts_words(&ask.text).map(|w| format!("{{ ?f fts:match {} }}", literal(&w)));
    let body = match (ask.look_in, by_content) {
        (LookIn::Names, _) => by_name,
        (LookIn::Contents, Some(c)) => c,
        (LookIn::Both, Some(c)) => format!("{by_name} UNION {c}"),
        (LookIn::Contents | LookIn::Both, None) => by_name,
    };
    format!(
        "CONSTRUCT {{ ?f nie:url ?u }} WHERE {{ ?f a nfo:FileDataObject ; nie:url ?u . \
         FILTER(STRSTARTS(?u, {prefix})) {body} }} LIMIT {limit}"
    )
}

/// The files in a JSON-LD answer to [`query`], as paths. An entry that is not a `file:` URI is
/// left out.
pub(crate) fn parse_answer(text: &str) -> Result<Vec<Path>, IndexError> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| IndexError::Unreadable(e.to_string()))?;
    let graph = match value.get("@graph") {
        Some(serde_json::Value::Array(items)) => items.clone(),
        Some(item @ serde_json::Value::Object(_)) => vec![item.clone()],
        Some(_) => return Err(IndexError::Unreadable("@graph is not a list".to_owned())),
        None => Vec::new(),
    };
    let mut out = Vec::new();
    for item in &graph {
        let Some(uri) = item
            .get("@id")
            .and_then(serde_json::Value::as_str)
            .filter(|u| u.starts_with("file://"))
        else {
            continue;
        };
        let Some(path) = gio::File::for_uri(uri).path() else {
            continue;
        };
        if let Ok(path) = Path::parse(&path.to_string_lossy()) {
            out.push(path);
        }
    }
    Ok(out)
}

/// The folders the settings key names: `$HOME`, `&DESKTOP` and the other user directories, and
/// absolute paths. Anything else is left out.
pub(crate) fn expand_folder(
    entry: &str,
    home: &str,
    special: &dyn Fn(&str) -> Option<String>,
) -> Option<Path> {
    let text = if entry == "$HOME" {
        home.to_owned()
    } else if let Some(rest) = entry.strip_prefix("$HOME/") {
        format!("{home}/{rest}")
    } else if let Some(name) = entry.strip_prefix('&') {
        special(name)?
    } else if entry.starts_with('/') {
        entry.to_owned()
    } else {
        return None;
    };
    Path::parse(text.trim_end_matches('/'))
        .ok()
        .filter(|p| !p.is_root())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(text: &str, look_in: LookIn) -> Ask {
        Ask {
            text: text.to_owned(),
            under: Path::parse("/home/me/My Docs").expect("path"),
            look_in,
            limit: 20,
        }
    }

    #[test]
    fn a_string_cannot_end_its_literal() {
        assert_eq!(literal("a\"b\\c\nd"), "\"a\\\"b\\\\c\\nd\"");
        let q = query(&ask("x\" } DROP", LookIn::Names));
        assert!(q.contains("LCASE(\"x\\\" } DROP\")"), "{q}");
    }

    #[test]
    fn words_carry_no_operator() {
        assert_eq!(fts_words("Budget  2027").as_deref(), Some("Budget 2027*"));
        assert_eq!(fts_words("a OR b\" NOT").as_deref(), Some("a or b not*"));
        assert_eq!(fts_words("--- \"\"").as_deref(), None);
        assert_eq!(fts_words("x* y").as_deref(), Some("x y*"));
    }

    #[test]
    fn the_questions() {
        let names = query(&ask("budget", LookIn::Names));
        assert!(
            names.contains("STRSTARTS(?u, \"file:///home/me/My%20Docs/\")"),
            "{names}"
        );
        assert!(names.contains("nfo:fileName"), "{names}");
        assert!(!names.contains("fts:match"), "{names}");
        let both = query(&ask("budget", LookIn::Both));
        assert!(
            both.contains("UNION") && both.contains("fts:match \"budget*\""),
            "{both}"
        );
        let content_of_symbols = query(&ask("--", LookIn::Contents));
        assert!(
            !content_of_symbols.contains("fts:match"),
            "falls back to names: {content_of_symbols}"
        );
        assert!(
            names.ends_with("LIMIT 50 }") || names.contains("LIMIT 50"),
            "{names}"
        );
    }

    #[test]
    fn a_recorded_answer_is_read() {
        let text = include_str!("../../tests/fixtures/names-answer.jsonld");
        let paths = parse_answer(text).expect("answer");
        assert_eq!(
            paths,
            [Path::parse("/var/h/Documents/Budget-2027.txt").expect("p")]
        );
        assert_eq!(parse_answer("{\"@graph\": []}"), Ok(Vec::new()));
        assert_eq!(parse_answer("{}"), Ok(Vec::new()));
        let one = "{\"@graph\": {\"@id\": \"file:///a/b%20c\"}}";
        assert_eq!(
            parse_answer(one),
            Ok(vec![Path::parse("/a/b c").expect("p")])
        );
        let other = "{\"@graph\": [{\"@id\": \"urn:x\"}, {\"@id\": \"file:///ok\"}]}";
        assert_eq!(
            parse_answer(other),
            Ok(vec![Path::parse("/ok").expect("p")])
        );
        assert!(matches!(
            parse_answer("not json"),
            Err(IndexError::Unreadable(_))
        ));
        assert!(matches!(
            parse_answer("{\"@graph\": 3}"),
            Err(IndexError::Unreadable(_))
        ));
    }

    #[test]
    fn folders_of_the_settings() {
        let special = |n: &str| (n == "DOCUMENTS").then(|| "/home/me/Documents".to_owned());
        let at = |e: &str| expand_folder(e, "/home/me", &special).map(|p| p.to_string());
        assert_eq!(at("$HOME").as_deref(), Some("/home/me"));
        assert_eq!(at("$HOME/Work/").as_deref(), Some("/home/me/Work"));
        assert_eq!(at("&DOCUMENTS").as_deref(), Some("/home/me/Documents"));
        assert_eq!(at("&MUSIC"), None);
        assert_eq!(at("/data/x").as_deref(), Some("/data/x"));
        assert_eq!(at("/"), None);
        assert_eq!(at("relative"), None);
    }
}
