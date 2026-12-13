//! Shared parser boundary for a single snapshot. No trees cross back to GTK.
use std::{borrow::Cow, num::NonZeroU32};
use tree_sitter::{Language, Node, Parser, Point};

/// Match GtkTextBuffer's paragraph boundaries, counting CRLF once.
pub fn paragraphs(text: &str) -> Cow<'_, str> {
    if text.contains(['\r', '\u{2029}']) {
        Cow::Owned(text.replace("\r\n", "\n").replace(['\r', '\u{2029}'], "\n"))
    } else {
        Cow::Borrowed(text)
    }
}

pub fn line(point: Point) -> Option<NonZeroU32> {
    NonZeroU32::new(u32::try_from(point.row).ok()?.checked_add(1)?)
}

/// Preorder without recursion, skipping subtrees when the visitor returns false.
pub fn walk(source: &str, language: Language, mut visit: impl FnMut(Node<'_>) -> bool) {
    let mut parser = Parser::new();
    if parser.set_language(&language).is_err() {
        return;
    }
    let Some(tree) = parser.parse(source, None) else {
        return;
    };
    let mut cursor = tree.walk();
    loop {
        if visit(cursor.node()) && cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return;
            }
        }
    }
}
