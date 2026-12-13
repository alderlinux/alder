//! KDE's shared `kdeglobals`, as the Settings portal serves it to sandboxed KDE apps.
//!
//! A KDE app outside the sandbox hears `org.kde.kconfig.notify` on the session bus when
//! `kdeglobals` changes. Inside a Flatpak the bus proxy drops that broadcast, so KDE Frameworks
//! reads and watches the file through the Settings portal instead, in one namespace per group:
//! `org.kde.kdeglobals.<Group>`, each key's value the raw text of its entry (`49,46,43` for a
//! colour). This module is the pure half: parse the file into groups and say what changed between
//! two readings. Reading the file and emitting the signals belong to the service.

use std::collections::BTreeMap;

/// Every namespace of the file starts with this; the rest is the group's name.
pub const NAMESPACE_PREFIX: &str = "org.kde.kdeglobals.";

/// Groups by name, each a map from key to the entry's raw text.
pub type Groups = BTreeMap<String, BTreeMap<String, String>>;

/// One changed or new entry: group, key, new value.
pub type Change = (String, String, String);

/// The portal namespace of a group.
pub fn namespace(group: &str) -> String {
    format!("{NAMESPACE_PREFIX}{group}")
}

/// The group a namespace names, or `None` for any other namespace.
pub fn group_of(namespace: &str) -> Option<&str> {
    namespace.strip_prefix(NAMESPACE_PREFIX)
}

/// Read the file's text. Total: a line that is not a header or an entry is skipped. A sub-group
/// header (`[A][B]`) is skipped with its entries, because the portal has no namespace for it.
pub fn parse(text: &str) -> Groups {
    let mut groups = Groups::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix('[') {
            current = rest
                .strip_suffix(']')
                .filter(|name| !name.contains("]["))
                .map(str::to_owned);
            if let Some(name) = &current {
                groups.entry(name.clone()).or_default();
            }
        } else if let (Some(group), Some((key, value))) = (&current, trimmed.split_once('=')) {
            let key = key.trim_end();
            if !key.is_empty() && !key.starts_with('#') && !key.starts_with(';') {
                groups
                    .entry(group.clone())
                    .or_default()
                    .insert(key.to_owned(), value.trim_start().to_owned());
            }
        }
    }
    groups
}

/// The entries of `after` that are new or differ from `before`, in group and key order. An entry
/// that disappeared is not reported: the portal has no signal for a removed key, and a reader
/// falls back to its default.
pub fn changes(before: &Groups, after: &Groups) -> Vec<Change> {
    let mut out = Vec::new();
    for (group, keys) in after {
        for (key, value) in keys {
            let old = before.get(group).and_then(|g| g.get(key));
            if old != Some(value) {
                out.push((group.clone(), key.clone(), value.clone()));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn render(groups: &Groups) -> String {
        let mut out = String::new();
        for (group, keys) in groups {
            out.push_str(&format!("[{group}]\n"));
            for (key, value) in keys {
                out.push_str(&format!("{key}={value}\n"));
            }
            out.push('\n');
        }
        out
    }

    fn groups() -> impl Strategy<Value = Groups> {
        proptest::collection::btree_map(
            "[A-Za-z][A-Za-z0-9:]{0,10}",
            proptest::collection::btree_map(
                "[A-Za-z][A-Za-z0-9]{0,10}",
                "[0-9A-Za-z,.]{0,12}",
                0..5,
            ),
            0..5,
        )
    }

    proptest! {
        #[test]
        fn parse_never_panics_on_any_text(text in ".{0,300}") {
            let groups = parse(&text);
            prop_assert!(groups.len() <= text.len());
        }

        #[test]
        fn parse_reads_back_what_was_rendered(g in groups()) {
            prop_assert_eq!(parse(&render(&g)), g);
        }

        #[test]
        fn nothing_changed_between_a_reading_and_itself(g in groups()) {
            prop_assert!(changes(&g, &g).is_empty());
        }

        #[test]
        fn applying_the_changes_to_before_gives_after_for_every_kept_key(a in groups(), b in groups()) {
            let mut merged = a.clone();
            for (group, key, value) in changes(&a, &b) {
                merged.entry(group).or_default().insert(key, value);
            }
            for (group, keys) in &b {
                for (key, value) in keys {
                    prop_assert_eq!(merged.get(group).and_then(|g| g.get(key)), Some(value));
                }
            }
        }
    }

    #[test]
    fn a_namespace_names_its_group_and_no_other() {
        assert_eq!(group_of(&namespace("Colors:Window")), Some("Colors:Window"));
        assert_eq!(group_of("org.freedesktop.appearance"), None);
    }

    #[test]
    fn sub_groups_and_stray_lines_are_skipped() {
        let g =
            parse("orphan=1\n[A][B]\nk=v\n[Colors:View]\nBackgroundNormal=1,2,3\n# c\nnoequals\n");
        assert_eq!(g.len(), 1);
        assert_eq!(g["Colors:View"]["BackgroundNormal"], "1,2,3");
    }
}
