//! ATX headings in a single Markdown buffer. No inline parsing or project state.
use alder_view::{Label, Lead, Row, RowId, Section, Sidebar, Text, Trailing, ViewError};
use std::num::NonZeroU32;

/// Number of opening hashes, from one through six.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeadingLevel(u8);

impl HeadingLevel {
    pub fn get(self) -> u8 {
        self.0
    }
}

/// A heading's one-based line is both its navigation target and its identity in this snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heading {
    pub line: NonZeroU32,
    pub level: HeadingLevel,
    pub title: Text,
}

fn atx(text: &str, line: NonZeroU32) -> Option<Heading> {
    let rest = text.trim_start_matches('#');
    let depth = text.len().checked_sub(rest.len())?;
    if !(1..=6).contains(&depth) || !(rest.is_empty() || rest.starts_with([' ', '\t'])) {
        return None;
    }
    let body = rest.trim_end_matches([' ', '\t']);
    let before_hashes = body.trim_end_matches('#');
    let title = if before_hashes.ends_with([' ', '\t']) {
        before_hashes
    } else {
        body
    };
    Some(Heading {
        line,
        level: HeadingLevel(u8::try_from(depth).ok()?),
        title: Text::new(title.trim_matches([' ', '\t'])),
    })
}

/// Top-level ATX headings, in source order. An unterminated fence covers the rest of the file.
pub fn outline(text: &str) -> Vec<Heading> {
    // Match GtkTextBuffer's paragraph boundaries, including CRLF as one break.
    let mut after_cr = false;
    let lines = text
        .split_inclusive(['\r', '\n', '\u{2029}'])
        .filter(|line| {
            let continuation = after_cr && *line == "\n";
            after_cr = line.ends_with('\r');
            !continuation
        });
    let mut headings = Vec::new();
    let mut fence = None;
    for (number, line) in (1..=u32::MAX).zip(lines) {
        let line = line.trim_end_matches(['\r', '\n', '\u{2029}']);
        if line.starts_with("    ") {
            continue;
        }
        let content = line.trim_start_matches(' ');
        if let Some(marker @ ('`' | '~')) = content.chars().next() {
            let tail = content.trim_start_matches(marker);
            let width = content.len().saturating_sub(tail.len());
            if let Some((opening, minimum)) = fence {
                if marker == opening
                    && width >= minimum
                    && tail.trim_matches([' ', '\t']).is_empty()
                {
                    fence = None;
                }
            } else if width >= 3 && (marker != '`' || !tail.contains('`')) {
                fence = Some((marker, width));
            }
        } else if fence.is_none()
            && let Some(heading) = NonZeroU32::new(number).and_then(|n| atx(content, n))
        {
            headings.push(heading);
        }
    }
    headings
}

/// The last heading at or above the caret; the preamble belongs to no heading.
pub fn current_heading(headings: &[Heading], line: NonZeroU32) -> Option<&Heading> {
    let end = headings.partition_point(|h| h.line <= line);
    headings.get(end.checked_sub(1)?)
}

/// Presentation of a snapshot. Words are whitespace-separated source tokens, including markup.
pub struct Outline {
    pub headings: Vec<Heading>,
    pub caption: Text,
    pub footer: Text,
    pub sidebar: Sidebar,
}

impl Outline {
    pub fn from_markdown(text: &str) -> Result<Self, ViewError> {
        let headings = outline(text);
        let count = headings.len();
        let words = text.split_whitespace().count();
        let minutes = words.div_ceil(200);
        let rows = headings
            .iter()
            .map(|h| {
                let level = h.level.get();
                let title = h.title.as_str();
                Ok(Row {
                    id: RowId::new(h.line.to_string())?,
                    lead: Lead::None,
                    title: h.title.clone(),
                    subtitle: None,
                    trailing: Trailing::None,
                    label: Label::new(format!("Heading level {level}, {title}, line {}", h.line))?,
                    enabled: true,
                })
            })
            .collect::<Result<_, ViewError>>()?;
        Ok(Self {
            headings,
            caption: Text::new(format!(
                "{count} heading{}",
                if count == 1 { "" } else { "s" }
            )),
            footer: Text::new(format!(
                "{words} word{} · {minutes} min read",
                if words == 1 { "" } else { "s" }
            )),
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
    use proptest::prelude::*;

    #[test]
    fn atx_indentation_separators_closing_hashes_and_unicode() {
        let text = "   # Hóla 世界 ###  \r\n    ## indented\r\n\t# code\n###no\n####### seven\n######\tC#\t##\r# ###\u{2029}##\n# \\###\n# x##\n##\u{a0}no";
        assert_eq!(
            outline(text)
                .iter()
                .map(|h| (h.line.get(), h.level.get(), h.title.as_str()))
                .collect::<Vec<_>>(),
            [
                (1, 1, "Hóla 世界"),
                (6, 6, "C#"),
                (7, 1, ""),
                (8, 2, ""),
                (9, 1, "\\###"),
                (10, 1, "x##")
            ]
        );
    }

    #[test]
    fn only_matching_fences_close_and_unclosed_fences_hide_the_rest() {
        let text = "   ````rust\r\n# a\r\n~~~\n# b\n```\n# c\n```` trailing\n# d\n    ````\n# e\n  ````` \t\n# Visible\n```invalid`\n# Also visible\n~~~`ok`\n# hidden\n```\n# still hidden";
        assert_eq!(
            outline(text)
                .iter()
                .map(|h| h.title.as_str())
                .collect::<Vec<_>>(),
            ["Visible", "Also visible"]
        );
    }

    #[test]
    fn lisbon_has_five_headings_and_the_caret_is_in_days() {
        let view = Outline::from_markdown(crate::fixtures::LISBON_TEXT).unwrap();
        assert_eq!(view.caption.as_str(), "5 headings");
        assert_eq!(view.footer.as_str(), "169 words · 1 min read");
        assert_eq!(
            view.headings
                .iter()
                .map(|h| h.line.get())
                .collect::<Vec<_>>(),
            [1, 6, 11, 17, 23]
        );
        for (line, title) in [
            (17, "Days"),
            (20, "Days"),
            (22, "Days"),
            (23, "Food to try"),
        ] {
            assert_eq!(
                current_heading(&view.headings, NonZeroU32::new(line).unwrap())
                    .unwrap()
                    .title
                    .as_str(),
                title
            );
        }
        assert!(current_heading(&outline("preamble\n# first"), NonZeroU32::MIN).is_none());
        assert_eq!(
            Outline::from_markdown("#").unwrap().caption.as_str(),
            "1 heading"
        );
        for (text, footer) in [
            (String::new(), "0 words · 0 min read"),
            ("å".into(), "1 word · 1 min read"),
            ("x ".repeat(200), "200 words · 1 min read"),
            ("x ".repeat(201), "201 words · 2 min read"),
        ] {
            assert_eq!(
                Outline::from_markdown(&text).unwrap().footer.as_str(),
                footer
            );
        }
    }

    proptest! {
        #[test]
        fn outline_is_ordered_and_current_is_last_at_or_before_caret(text in any::<String>(), line in 1u32..100) {
            let headings = outline(&text);
            prop_assert!(headings.iter().zip(headings.iter().skip(1)).all(|(a,b)| a.line < b.line));
            prop_assert!(headings.iter().all(|h| (1..=6).contains(&h.level.get())));
            let caret = NonZeroU32::new(line).unwrap();
            prop_assert_eq!(current_heading(&headings, caret), headings.iter().rev().find(|h| h.line <= caret));
        }

        #[test]
        fn fenced_headings_are_not_listed(tilde in any::<bool>(), width in 3usize..15, indent in 0usize..4, level in 1usize..7, title in "[a-zA-Z]{1,10}", caret in 1u32..10) {
            let marker = if tilde { "~" } else { "`" };
            let fence = marker.repeat(width);
            let pad = " ".repeat(indent);
            let row = format!("{pad}{} {title}", "#".repeat(level));
            let short = marker.repeat(width - 1);
            let text = format!("{row}\n{pad}{fence}info\n{row}\n{short}\n{row}\n{pad}{fence}{marker}\n{row}");
            let headings = outline(&text);
            prop_assert_eq!(headings.iter().map(|h|h.line.get()).collect::<Vec<_>>(), vec![1,7]);
            let current = current_heading(&headings, NonZeroU32::new(caret).unwrap());
            prop_assert_eq!(current.map(|h| h.line.get()), Some(if caret < 7 { 1 } else { 7 }));
            prop_assert!(headings.iter().all(|h| h.title.as_str() == title && usize::from(h.level.get()) == level));
        }
    }
}
