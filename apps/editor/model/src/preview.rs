//! A display-only Markdown tree. Links carry their visible text, never a destination.
use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::{
    num::NonZeroU32,
    ops::{Range, RangeInclusive},
};

/// A heading and all its contents through the line before the next heading.
/// Before the first heading each standalone element has its own block.
#[derive(Debug, PartialEq, Eq)]
pub struct Block {
    pub lines: RangeInclusive<NonZeroU32>,
    pub heading: Option<Heading>,
    pub body: Vec<Element>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Heading {
    pub title: bool,
    pub spans: Spans,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Element {
    Paragraph(Spans),
    Item(Marker, Spans),
    Table(Vec<Vec<Spans>>),
    Quote(Spans),
    Literal(String),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Marker {
    Bullet,
    Number(u64),
    Task(bool),
}

pub type Spans = Vec<Span>;

#[derive(Debug, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub strong: bool,
    pub emphasis: bool,
    pub link: bool,
    pub code: bool,
}

/// The marker's source line, or none for whitespace between preamble blocks.
pub fn current(blocks: &[Block], line: NonZeroU32) -> Option<NonZeroU32> {
    let end = blocks.partition_point(|block| *block.lines.start() <= line);
    let block = blocks.get(end.checked_sub(1)?)?;
    block.lines.contains(&line).then_some(*block.lines.start())
}

#[derive(Default)]
struct Content {
    spans: Spans,
    task: Option<bool>,
    table: Vec<Vec<Spans>>,
}

impl Content {
    // Consume one balanced subtree, even when falling back. No recursion on user input.
    fn read<'a>(events: &mut impl Iterator<Item = (Event<'a>, Range<usize>)>) -> Option<Self> {
        let mut content = Self::default();
        let mut depth = 1usize;
        let mut strong = 0usize;
        let mut emphasis = 0usize;
        let mut link = false;
        let mut supported = true;
        for (event, _) in events {
            if matches!(event, Event::Start(_)) {
                depth = depth.saturating_add(1);
            } else if matches!(event, Event::End(_)) {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    break;
                }
            }
            if !supported {
                continue;
            }
            let code = matches!(event, Event::Code(_));
            let text = match event {
                Event::Text(text) | Event::Code(text) => text.into_string(),
                Event::SoftBreak => " ".into(),
                Event::HardBreak => "\n".into(),
                Event::Start(Tag::Paragraph) if !content.spans.is_empty() => "\n\n".into(),
                Event::Start(Tag::Paragraph | Tag::TableCell)
                | Event::End(TagEnd::Paragraph | TagEnd::TableHead | TagEnd::TableRow) => continue,
                Event::Start(Tag::Strong) => {
                    strong = strong.saturating_add(1);
                    continue;
                }
                Event::End(TagEnd::Strong) => {
                    strong = strong.saturating_sub(1);
                    continue;
                }
                Event::Start(Tag::Emphasis) => {
                    emphasis = emphasis.saturating_add(1);
                    continue;
                }
                Event::End(TagEnd::Emphasis) => {
                    emphasis = emphasis.saturating_sub(1);
                    continue;
                }
                Event::Start(Tag::Link { .. }) | Event::End(TagEnd::Link) => {
                    link = matches!(event, Event::Start(_));
                    continue;
                }
                Event::TaskListMarker(checked) => {
                    content.task = Some(checked);
                    continue;
                }
                Event::Start(Tag::TableHead | Tag::TableRow) => {
                    content.table.push(Vec::new());
                    continue;
                }
                Event::End(TagEnd::TableCell) => {
                    if let Some(row) = content.table.last_mut() {
                        row.push(std::mem::take(&mut content.spans));
                    }
                    continue;
                }
                Event::Start(_)
                | Event::End(_)
                | Event::InlineMath(_)
                | Event::DisplayMath(_)
                | Event::Html(_)
                | Event::InlineHtml(_)
                | Event::FootnoteReference(_)
                | Event::Rule => {
                    supported = false;
                    continue;
                }
            };
            content.spans.push(Span {
                text,
                strong: strong != 0,
                emphasis: emphasis != 0,
                link,
                code,
            });
        }
        supported.then_some(content)
    }
}

/// Parse one source snapshot with parser byte offsets mapped to GTK's one-based lines.
pub fn parse(source: &str) -> Vec<Block> {
    let breaks: Vec<_> = source
        .match_indices(['\r', '\n', '\u{2029}'])
        .filter(|(offset, s)| {
            *s != "\r"
                || !source
                    .get(*offset..)
                    .is_some_and(|tail| tail.starts_with("\r\n"))
        })
        .map(|(offset, _)| offset)
        .collect();
    let line = |offset| {
        NonZeroU32::MIN.saturating_add(
            u32::try_from(breaks.partition_point(|b| *b < offset)).unwrap_or(u32::MAX),
        )
    };
    let mut events = Parser::new_ext(source, Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS)
        .into_offset_iter();
    let mut blocks: Vec<Block> = Vec::new();
    let mut number = None;
    while let Some((event, range)) = events.next() {
        if let Event::Start(Tag::List(start)) = event {
            number = start;
            continue;
        }
        if let Event::End(TagEnd::List(_)) = event {
            number = None;
            continue;
        }
        let raw = source
            .get(range.clone())
            .unwrap_or_default()
            .trim_end_matches(['\r', '\n']);
        let first = line(range.start);
        let last = line(range.start.saturating_add(raw.len()));
        let content = if matches!(event, Event::Start(_)) {
            Content::read(&mut events)
        } else {
            None
        };
        let ordinal = number;
        if matches!(event, Event::Start(Tag::Item)) {
            number = number.map(|n| n.saturating_add(1));
        }
        let element = match (event, content) {
            (Event::Start(Tag::Heading { level, .. }), Some(content)) => {
                if let Some(previous) = blocks.last_mut().filter(|b| b.heading.is_some()) {
                    previous.lines = *previous.lines.start()
                        ..=NonZeroU32::new(first.get().saturating_sub(1))
                            .unwrap_or(NonZeroU32::MIN);
                }
                blocks.push(Block {
                    lines: first..=line(source.len()),
                    heading: Some(Heading {
                        title: level == HeadingLevel::H1,
                        spans: content.spans,
                    }),
                    body: Vec::new(),
                });
                continue;
            }
            (Event::Start(Tag::Paragraph), Some(content)) => Element::Paragraph(content.spans),
            (Event::Start(Tag::Item), Some(content)) => {
                let marker = match (content.task, ordinal) {
                    (Some(done), _) => Marker::Task(done),
                    (_, Some(n)) => Marker::Number(n),
                    _ => Marker::Bullet,
                };
                Element::Item(marker, content.spans)
            }
            (Event::Start(Tag::Table(_)), Some(content)) => Element::Table(content.table),
            (Event::Start(Tag::BlockQuote(_)), Some(content)) => Element::Quote(content.spans),
            _ => Element::Literal(raw.to_owned()),
        };
        if let Some(section) = blocks.last_mut().filter(|b| b.heading.is_some()) {
            section.body.push(element);
        } else {
            blocks.push(Block {
                lines: first..=last,
                heading: None,
                body: vec![element],
            });
        }
    }
    // Reference definitions alone produce no parser events; do not show a blank page.
    if blocks.is_empty() && !source.trim().is_empty() {
        blocks.push(Block {
            lines: NonZeroU32::MIN..=line(source.len()),
            heading: None,
            body: vec![Element::Literal(source.to_owned())],
        });
    }
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn marker(blocks: &[Block], n: u32) -> Option<u32> {
        current(blocks, NonZeroU32::new(n).unwrap()).map(NonZeroU32::get)
    }

    #[test]
    fn lisbon_preview_and_section_boundaries() {
        let blocks = parse(crate::fixtures::LISBON_TEXT);
        assert_eq!(blocks.len(), 5);
        let title = blocks[0].heading.as_ref().unwrap();
        assert!(title.title);
        assert_eq!(title.spans[0].text, "Lisbon in March");
        assert!(
            matches!(&blocks[0].body[0], Element::Paragraph(s) if s.iter().any(|span| span.strong && span.text == "13–16 March"))
        );
        assert!(matches!(
            &blocks[1].body[0],
            Element::Item(Marker::Bullet, _)
        ));
        assert!(
            matches!(&blocks[2].body[0], Element::Paragraph(s) if s.iter().any(|span| span.link && span.text == "The listing"))
        );
        assert_eq!(blocks[3].heading.as_ref().unwrap().spans[0].text, "Days");
        assert!(matches!(
            &blocks[3].body[0],
            Element::Item(Marker::Task(true), _)
        ));
        assert!(matches!(
            &blocks[3].body[2],
            Element::Item(Marker::Task(false), _)
        ));
        let Element::Table(rows) = &blocks[4].body[0] else {
            panic!("missing table")
        };
        assert_eq!(rows.len(), 4);
        assert!(rows.iter().all(|r| r.len() == 3));
        assert!(rows[1][1][0].code);
        assert_eq!(rows[1][1][0].text, "pastéis de nata");
        assert!(matches!(blocks[4].body[1], Element::Quote(_)));
        for (line, start) in [(17, 17), (20, 17), (22, 17), (23, 23), (30, 23)] {
            assert_eq!(marker(&blocks, line), Some(start));
        }
    }

    #[test]
    fn headingless_blocks_and_preamble_keep_their_source_spans() {
        let blocks = parse("Inês\r\nsecond\r\n\r\n- a\r\n- b\r\n\r\n## H\ntext");
        for (line, start) in [
            (1, Some(1)),
            (2, Some(1)),
            (3, None),
            (4, Some(4)),
            (5, Some(5)),
            (6, None),
            (7, Some(7)),
            (8, Some(7)),
        ] {
            assert_eq!(marker(&blocks, line), start);
        }
        assert_eq!(marker(&parse("first\n\nsecond"), 3), Some(3));
        assert!(parse("").is_empty());
    }

    #[test]
    fn unsupported_blocks_are_literal_and_link_targets_are_not_retained() {
        for text in [
            "[target]: example",
            "<script>alert(1)</script>",
            "<b>not markup</b>",
            "![alt](https://example.org/image)",
            "```\n# Not a heading\n```",
            "---",
            "- parent\n  - child",
        ] {
            assert_eq!(parse(text)[0].body, [Element::Literal(text.into())]);
        }
        let blocks = parse("[**text**](file:///example)");
        assert!(
            matches!(&blocks[0].body[0],Element::Paragraph(spans) if spans[0].strong && spans[0].link && spans[0].text == "text")
        );
    }

    proptest! {
        #[test]
        fn preview_spans_are_disjoint_and_track_the_caret(source in any::<String>(), line in 1u32..50) {
            let blocks = parse(&source);
            prop_assert!(blocks.iter().all(|b| !b.lines.is_empty()));
            prop_assert!(blocks.iter().zip(blocks.iter().skip(1)).all(|(a,b)| a.lines.end() < b.lines.start()));
            let expected = blocks.iter().find(|b| b.lines.contains(&NonZeroU32::new(line).unwrap())).map(|b| b.lines.start().get());
            prop_assert_eq!(marker(&blocks, line),expected);
        }
    }
}
