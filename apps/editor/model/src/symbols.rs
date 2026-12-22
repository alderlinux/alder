//! A declaration and its source range, not a language server or a project index.
use crate::{Caret, Language, Outline, syntax};
use alder_view::{Label, Lead, Row, RowId, Section, Sidebar, Text, Trailing, ViewError};
use std::{num::NonZeroU32, ops::Range};
use tree_sitter::{Node, Point};

#[derive(Debug, PartialEq, Eq)]
pub struct Symbol {
    pub kind: &'static str,
    pub name: Text,
    pub range: Range<Caret>,
    pub nested: bool,
}

fn position(source: &str, byte: usize, point: Point) -> Option<Caret> {
    // Tree-sitter columns are bytes; GTK's are Unicode scalar offsets.
    let prefix = source.get(byte.checked_sub(point.column)?..byte)?;
    Some(Caret {
        line: syntax::line(point)?,
        column: NonZeroU32::new(u32::try_from(prefix.chars().count()).ok()?.checked_add(1)?)?,
    })
}

fn test_attribute(mut node: Node<'_>, source: &str) -> bool {
    while let Some(prev) = node.prev_named_sibling() {
        if prev.kind() != "attribute_item" {
            break;
        }
        if prev
            .named_child(0)
            .and_then(|attr| attr.named_child(0))
            .and_then(|id| source.get(id.byte_range()))
            == Some("test")
        {
            return true;
        }
        node = prev;
    }
    false
}

fn declaration<'a>(node: Node<'a>, source: &str) -> Option<(&'static str, Node<'a>)> {
    let kind = match node.kind() {
        "struct_item" => "struct",
        "enum_item" => "enum",
        "impl_item" => return Some(("impl", node.child_by_field_name("type")?)),
        "trait_item" => "trait",
        "mod_item" => "mod",
        "function_item" if test_attribute(node, source) => "test",
        "function_item" | "function_signature_item" => "fn",
        "table" => return Some(("[]", node.named_child(0)?)),
        "table_array_element" => return Some(("[[]]", node.named_child(0)?)),
        "pair" => return Some(("key", node.named_child(0)?)),
        _ => return None,
    };
    Some((kind, node.child_by_field_name("name")?))
}

fn symbol(node: Node<'_>, source: &str) -> Option<Symbol> {
    let (kind, name) = declaration(node, source)?;
    let name = source.get(name.byte_range())?.trim();
    if name.is_empty() || name.contains('\n') {
        return None;
    }
    let start = position(source, node.start_byte(), node.start_position())?;
    let end = position(source, node.end_byte(), node.end_position())?;
    Some(Symbol {
        kind,
        name: Text::new(name),
        range: start..end,
        nested: node
            .parent()
            .is_some_and(|p| !matches!(p.kind(), "source_file" | "document")),
    })
}

pub fn symbols(text: &str, language: Language) -> Vec<Symbol> {
    let grammar = match language {
        Language::Rust => tree_sitter_rust::LANGUAGE.into(),
        Language::Toml => tree_sitter_toml_ng::LANGUAGE.into(),
        Language::Markdown | Language::Shell | Language::Plain => return Vec::new(),
    };
    let source = syntax::paragraphs(text);
    let mut found = Vec::new();
    syntax::walk(&source, grammar, |node| {
        if let Some(item) = symbol(node, &source) {
            found.push(item);
        }
        // An inline TOML table is a value, not a new outline section.
        !matches!(node.kind(), "pair" | "inline_table")
    });
    found
}

impl Outline {
    pub(crate) fn from_code(
        text: &str,
        language: Language,
        name: Text,
        footer: Text,
    ) -> Result<Self, ViewError> {
        let symbols = symbols(text, language);
        let rows = symbols
            .iter()
            .map(|s| {
                let Caret { line, column } = s.range.start;
                Ok(Row {
                    id: RowId::new(format!("{line}:{column}"))?,
                    lead: Lead::None,
                    title: s.name.clone(),
                    subtitle: None,
                    trailing: Trailing::Text(Text::new(line.to_string())),
                    label: Label::new(format!("{} {}, line {line}", s.kind, s.name.as_str()))?,
                    enabled: true,
                })
            })
            .collect::<Result<_, ViewError>>()?;
        Ok(Self {
            headings: Vec::new(),
            symbols,
            caption: name,
            words: text.split_whitespace().count(),
            footer,
            sidebar: Sidebar::new(
                Label::new("Outline")?,
                None,
                vec![Section {
                    heading: None,
                    rows,
                }],
                None,
            )?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;
    use proptest::prelude::*;

    #[test]
    fn rust_code_has_the_mockup_declarations_and_selects_apply() {
        let outline = Outline::from_code(
            fixtures::RUST_CODE_TEXT,
            Language::Rust,
            Text::new("model.rs"),
            Text::new(""),
        )
        .unwrap();
        let items: Vec<_> = outline
            .symbols
            .iter()
            .map(|s| (s.kind, s.name.as_str(), s.range.start.line.get(), s.nested))
            .collect();
        assert_eq!(
            items,
            [
                ("struct", "BarModel", 6, false),
                ("impl", "BarModel", 12, false),
                ("fn", "apply", 15, true),
                ("fn", "from_snapshot", 36, true),
                ("fn", "visible", 52, true),
                ("fn", "group_by_app", 67, true),
                ("enum", "Slot", 88, false),
                ("mod", "tests", 104, false),
                ("test", "focus_survives_resync", 109, true),
                ("test", "stale_handle_after_reset", 121, true),
            ]
        );
        let at = |n| Caret {
            line: NonZeroU32::new(n).unwrap(),
            column: NonZeroU32::MIN,
        };
        assert_eq!(outline.current(at(27)).unwrap().line.get(), 15);
        assert_eq!(outline.current(at(35)).unwrap().line.get(), 12);
        assert_eq!(outline.current(at(11)), None);
    }

    #[test]
    fn nested_toml_keys_and_same_line_unicode_rust_have_distinct_targets() {
        let items = symbols(
            "title = 't'\r\n[package.metadata]\rname = { a = 1 }\u{2029}[[bin]]\npath = 'src/main.rs'",
            Language::Toml,
        );
        assert_eq!(
            items
                .iter()
                .map(|s| (s.kind, s.name.as_str(), s.range.start.line.get(), s.nested))
                .collect::<Vec<_>>(),
            [
                ("key", "title", 1, false),
                ("[]", "package.metadata", 2, false),
                ("key", "name", 3, true),
                ("[[]]", "bin", 4, false),
                ("key", "path", 5, true)
            ]
        );
        let config = Outline::from_code(
            "[package]\nkey = 1",
            Language::Toml,
            Text::new("Cargo.toml"),
            Text::new(""),
        )
        .unwrap();
        let end = config.symbols[1].range.end;
        assert_eq!(config.current(end), Some(config.symbols[1].range.start));
        let code = "// fn ghost() {}\nfn café() {} fn next() {}";
        let items = symbols(code, Language::Rust);
        assert_eq!(items.len(), 2);
        assert_eq!(items[1].range.start.column.get(), 14);
    }

    proptest! {
        #[test]
        fn symbol_ranges_are_ordered_and_point_into_the_snapshot(names in prop::collection::vec("[a-z]{1,10}", 1..10), rust in any::<bool>()) {
            let text = names.iter().map(|name| if rust { format!("fn f_{name}() {{}}\n") } else { format!("[a.{name}]\n") }).collect::<String>();
            let items = symbols(&text, if rust { Language::Rust } else { Language::Toml });
            prop_assert_eq!(items.len(), names.len());
            for (line, item) in (1u32..).zip(items) {
                prop_assert_eq!(item.range.start.line.get(),line);
                prop_assert!(item.range.start < item.range.end);
                prop_assert!(text.lines().nth(line as usize - 1).unwrap().contains(item.name.as_str()));
            }
        }
    }
}
