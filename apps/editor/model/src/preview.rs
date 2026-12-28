//! A display-only Markdown tree. Links carry their visible text, never a destination.
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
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
    Item {
        marker: Marker,
        depth: u8,
        spans: Spans,
    },
    CodeBlock {
        language: Option<String>,
        code: String,
    },
    Rule,
    Image {
        alt: String,
        src: String,
    },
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

fn code_block_lang(kind: &CodeBlockKind<'_>) -> Option<String> {
    match kind {
        CodeBlockKind::Fenced(info) => info
            .split_whitespace()
            .next()
            .filter(|lang| !lang.is_empty())
            .map(str::to_owned),
        CodeBlockKind::Indented => None,
    }
}

fn trim_code_newline(code: &mut String) {
    if code.ends_with('\n') {
        code.pop();
        if code.ends_with('\r') {
            code.pop();
        }
    }
}

fn image_span(alt: String, src: String, strong: bool, emphasis: bool, link: bool) -> Span {
    let label = if alt.is_empty() { src } else { alt };
    Span {
        text: if link { label } else { format!("[{label}]") },
        strong,
        emphasis,
        link,
        code: !link,
    }
}

/// Consume one balanced `Tag::CodeBlock` subtree. No recursion on user input.
fn read_code_block<'a>(
    events: &mut impl Iterator<Item = (Event<'a>, Range<usize>)>,
    kind: &CodeBlockKind<'_>,
) -> Element {
    let language = code_block_lang(kind);
    let mut code = String::new();
    let mut depth = 1usize;
    for (event, _) in events {
        if matches!(event, Event::Start(_)) {
            depth = depth.saturating_add(1);
        } else if matches!(event, Event::End(_)) {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                break;
            }
        }
        if let Event::Text(text) = event {
            code.push_str(&text);
        }
    }
    trim_code_newline(&mut code);
    Element::CodeBlock { language, code }
}

#[derive(Default)]
struct Content {
    spans: Spans,
    standalone_image: Option<(String, String)>,
    table: Vec<Vec<Spans>>,
}

impl Content {
    fn flush_image_into_spans(&mut self) {
        if let Some((alt, src)) = self.standalone_image.take() {
            self.spans.push(image_span(alt, src, false, false, false));
        }
    }

    fn into_spans(mut self) -> Spans {
        if self.spans.is_empty()
            && let Some((alt, src)) = self.standalone_image.take()
        {
            let text = if alt.is_empty() { src } else { alt };
            return vec![Span {
                text,
                strong: false,
                emphasis: false,
                link: false,
                code: false,
            }];
        }
        self.flush_image_into_spans();
        self.spans
    }

    // Consume one balanced subtree, even when falling back. No recursion on user input.
    fn read<'a>(events: &mut impl Iterator<Item = (Event<'a>, Range<usize>)>) -> Option<Self> {
        let mut content = Self::default();
        let mut depth = 1usize;
        let mut strong = 0usize;
        let mut emphasis = 0usize;
        let mut link = 0usize;
        let mut in_image: Option<(String, String)> = None;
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
            if let Some((alt, _)) = &mut in_image {
                match event {
                    Event::Text(text) | Event::Code(text) => alt.push_str(&text),
                    Event::SoftBreak => alt.push(' '),
                    Event::HardBreak => alt.push('\n'),
                    Event::Start(Tag::Strong | Tag::Emphasis)
                    | Event::End(TagEnd::Strong | TagEnd::Emphasis) => {}
                    Event::End(TagEnd::Image) => {
                        if let Some((alt, src)) = in_image.take() {
                            if content.spans.is_empty()
                                && content.standalone_image.is_none()
                                && content.table.is_empty()
                                && link == 0
                            {
                                content.standalone_image = Some((alt, src));
                            } else {
                                content.flush_image_into_spans();
                                content.spans.push(image_span(
                                    alt,
                                    src,
                                    strong != 0,
                                    emphasis != 0,
                                    link != 0,
                                ));
                            }
                        }
                    }
                    _ => {
                        in_image = None;
                        supported = false;
                    }
                }
                continue;
            }
            let code = matches!(event, Event::Code(_));
            let text = match event {
                Event::Text(text) | Event::Code(text) => text.into_string(),
                Event::SoftBreak => " ".into(),
                Event::HardBreak => "\n".into(),
                Event::Start(Tag::Paragraph)
                    if !content.spans.is_empty() || content.standalone_image.is_some() =>
                {
                    "\n\n".into()
                }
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
                Event::Start(Tag::Link { .. }) => {
                    link = link.saturating_add(1);
                    continue;
                }
                Event::End(TagEnd::Link) => {
                    link = link.saturating_sub(1);
                    continue;
                }
                Event::Start(Tag::Image { dest_url, .. }) => {
                    in_image = Some((String::new(), dest_url.into_string()));
                    continue;
                }
                Event::Start(Tag::TableHead | Tag::TableRow) => {
                    content.table.push(Vec::new());
                    continue;
                }
                Event::End(TagEnd::TableCell) => {
                    content.flush_image_into_spans();
                    if let Some(row) = content.table.last_mut() {
                        row.push(std::mem::take(&mut content.spans));
                    }
                    continue;
                }
                Event::Start(_)
                | Event::End(_)
                | Event::TaskListMarker(_)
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
            content.flush_image_into_spans();
            content.spans.push(Span {
                text,
                strong: strong != 0,
                emphasis: emphasis != 0,
                link: link != 0,
                code,
            });
        }
        supported.then_some(content)
    }
}

struct ActiveItem {
    depth: u8,
    ordinal: Option<u64>,
    task: Option<bool>,
    spans: Spans,
    emitted: bool,
}

impl ActiveItem {
    fn marker(&self) -> Marker {
        match (self.task, self.ordinal) {
            (Some(done), _) => Marker::Task(done),
            (_, Some(n)) => Marker::Number(n),
            _ => Marker::Bullet,
        }
    }
}

fn flush_item(items: &mut [ActiveItem], out: &mut Vec<Element>) {
    if let Some(item) = items.last_mut()
        && !item.emitted
    {
        item.emitted = true;
        out.push(Element::Item {
            marker: item.marker(),
            depth: item.depth,
            spans: std::mem::take(&mut item.spans),
        });
    }
}

/// Consume one balanced top-level `Tag::Item` subtree, including nested lists, code blocks,
/// horizontal rules, and inline images. Purely iterative: no recursion on user input.
fn read_item<'a>(
    events: &mut impl Iterator<Item = (Event<'a>, Range<usize>)>,
    initial_ordinal: Option<u64>,
) -> Option<Vec<Element>> {
    let mut out = Vec::new();
    let mut list_ordinals: Vec<Option<u64>> = Vec::new();
    let mut items = vec![ActiveItem {
        depth: 0,
        ordinal: initial_ordinal,
        task: None,
        spans: Vec::new(),
        emitted: false,
    }];
    let mut depth = 1usize;
    let mut strong = 0usize;
    let mut emphasis = 0usize;
    let mut link = 0usize;
    let mut in_image: Option<(String, String)> = None;
    let mut in_code: Option<(Option<String>, String)> = None;
    let mut supported = true;

    for (event, _) in events {
        if matches!(event, Event::Start(_)) {
            depth = depth.saturating_add(1);
        } else if matches!(event, Event::End(_)) {
            depth = depth.saturating_sub(1);
        }

        if !supported {
            if depth == 0 {
                break;
            }
            continue;
        }

        if let Some((_, code)) = &mut in_code {
            match event {
                Event::Text(text) => code.push_str(&text),
                Event::End(TagEnd::CodeBlock) => {
                    if let Some((language, mut code)) = in_code.take() {
                        trim_code_newline(&mut code);
                        out.push(Element::CodeBlock { language, code });
                    }
                }
                _ => {}
            }
            if depth == 0 {
                break;
            }
            continue;
        }

        if let Some((alt, _)) = &mut in_image {
            match event {
                Event::Text(text) | Event::Code(text) => alt.push_str(&text),
                Event::SoftBreak => alt.push(' '),
                Event::HardBreak => alt.push('\n'),
                Event::Start(Tag::Strong | Tag::Emphasis)
                | Event::End(TagEnd::Strong | TagEnd::Emphasis) => {}
                Event::End(TagEnd::Image) => {
                    if let Some((alt, src)) = in_image.take()
                        && let Some(item) = items.last_mut()
                    {
                        item.spans.push(image_span(
                            alt,
                            src,
                            strong != 0,
                            emphasis != 0,
                            link != 0,
                        ));
                    }
                }
                _ => {
                    in_image = None;
                    supported = false;
                }
            }
            if depth == 0 {
                break;
            }
            continue;
        }

        match event {
            Event::Start(Tag::List(start)) => {
                flush_item(&mut items, &mut out);
                list_ordinals.push(start);
            }
            Event::End(TagEnd::List(_)) => {
                list_ordinals.pop();
            }
            Event::Start(Tag::Item) => {
                let item_depth = u8::try_from(list_ordinals.len()).unwrap_or(u8::MAX);
                let ordinal = list_ordinals.last_mut().and_then(|slot| {
                    let current = *slot;
                    *slot = current.map(|n| n.saturating_add(1));
                    current
                });
                items.push(ActiveItem {
                    depth: item_depth,
                    ordinal,
                    task: None,
                    spans: Vec::new(),
                    emitted: false,
                });
            }
            Event::End(TagEnd::Item) => {
                if let Some(item) = items.pop() {
                    if !item.emitted {
                        out.push(Element::Item {
                            marker: item.marker(),
                            depth: item.depth,
                            spans: item.spans,
                        });
                    } else if !item.spans.is_empty() {
                        out.push(Element::Paragraph(item.spans));
                    }
                }
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                flush_item(&mut items, &mut out);
                in_code = Some((code_block_lang(&kind), String::new()));
            }
            Event::Rule => {
                flush_item(&mut items, &mut out);
                out.push(Element::Rule);
            }
            Event::Start(Tag::Image { dest_url, .. }) => {
                in_image = Some((String::new(), dest_url.into_string()));
            }
            Event::Start(Tag::Paragraph) => {
                if let Some(item) = items.last_mut()
                    && !item.spans.is_empty()
                {
                    item.spans.push(Span {
                        text: "\n\n".into(),
                        strong: false,
                        emphasis: false,
                        link: false,
                        code: false,
                    });
                }
            }
            Event::End(TagEnd::Paragraph) => {}
            Event::Start(Tag::Strong) => strong = strong.saturating_add(1),
            Event::End(TagEnd::Strong) => strong = strong.saturating_sub(1),
            Event::Start(Tag::Emphasis) => emphasis = emphasis.saturating_add(1),
            Event::End(TagEnd::Emphasis) => emphasis = emphasis.saturating_sub(1),
            Event::Start(Tag::Link { .. }) => link = link.saturating_add(1),
            Event::End(TagEnd::Link) => link = link.saturating_sub(1),
            Event::TaskListMarker(checked) => {
                if let Some(item) = items.last_mut() {
                    item.task = Some(checked);
                }
            }
            Event::Text(text) => {
                if let Some(item) = items.last_mut() {
                    item.spans.push(Span {
                        text: text.into_string(),
                        strong: strong != 0,
                        emphasis: emphasis != 0,
                        link: link != 0,
                        code: false,
                    });
                }
            }
            Event::Code(text) => {
                if let Some(item) = items.last_mut() {
                    item.spans.push(Span {
                        text: text.into_string(),
                        strong: strong != 0,
                        emphasis: emphasis != 0,
                        link: link != 0,
                        code: true,
                    });
                }
            }
            Event::SoftBreak | Event::HardBreak => {
                let text = if matches!(event, Event::SoftBreak) {
                    " "
                } else {
                    "\n"
                };
                if let Some(item) = items.last_mut() {
                    item.spans.push(Span {
                        text: text.into(),
                        strong: strong != 0,
                        emphasis: emphasis != 0,
                        link: link != 0,
                        code: false,
                    });
                }
            }
            Event::Start(_)
            | Event::End(_)
            | Event::InlineMath(_)
            | Event::DisplayMath(_)
            | Event::Html(_)
            | Event::InlineHtml(_)
            | Event::FootnoteReference(_) => {
                supported = false;
            }
        }

        if depth == 0 {
            break;
        }
    }

    supported.then_some(out)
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
        let elements = match event {
            Event::Rule => vec![Element::Rule],
            Event::Start(Tag::CodeBlock(kind)) => vec![read_code_block(&mut events, &kind)],
            Event::Start(Tag::Item) => {
                let ordinal = number;
                number = number.map(|n| n.saturating_add(1));
                read_item(&mut events, ordinal)
                    .unwrap_or_else(|| vec![Element::Literal(raw.to_owned())])
            }
            Event::Start(Tag::Heading { level, .. }) => match Content::read(&mut events) {
                Some(content) => {
                    if let Some(previous) = blocks.last_mut().filter(|b| b.heading.is_some()) {
                        previous.lines = *previous.lines.start()
                            ..=NonZeroU32::new(first.get().saturating_sub(1))
                                .unwrap_or(NonZeroU32::MIN);
                    }
                    blocks.push(Block {
                        lines: first..=line(source.len()),
                        heading: Some(Heading {
                            title: level == HeadingLevel::H1,
                            spans: content.into_spans(),
                        }),
                        body: Vec::new(),
                    });
                    continue;
                }
                None => vec![Element::Literal(raw.to_owned())],
            },
            Event::Start(Tag::Paragraph) => match Content::read(&mut events) {
                Some(content) => {
                    if content.spans.is_empty()
                        && let Some((alt, src)) = content.standalone_image
                    {
                        vec![Element::Image { alt, src }]
                    } else {
                        vec![Element::Paragraph(content.into_spans())]
                    }
                }
                None => vec![Element::Literal(raw.to_owned())],
            },
            Event::Start(Tag::Table(_)) => match Content::read(&mut events) {
                Some(content) => vec![Element::Table(content.table)],
                None => vec![Element::Literal(raw.to_owned())],
            },
            Event::Start(Tag::BlockQuote(_)) => match Content::read(&mut events) {
                Some(content) => vec![Element::Quote(content.into_spans())],
                None => vec![Element::Literal(raw.to_owned())],
            },
            Event::Start(_) => {
                let _ = Content::read(&mut events);
                vec![Element::Literal(raw.to_owned())]
            }
            _ => vec![Element::Literal(raw.to_owned())],
        };
        if let Some(section) = blocks.last_mut().filter(|b| b.heading.is_some()) {
            section.body.extend(elements);
        } else {
            blocks.push(Block {
                lines: first..=last,
                heading: None,
                body: elements,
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
            Element::Item {
                marker: Marker::Bullet,
                depth: 0,
                ..
            }
        ));
        assert!(
            matches!(&blocks[2].body[0], Element::Paragraph(s) if s.iter().any(|span| span.link && span.text == "The listing"))
        );
        assert_eq!(blocks[3].heading.as_ref().unwrap().spans[0].text, "Days");
        assert!(matches!(
            &blocks[3].body[0],
            Element::Item {
                marker: Marker::Task(true),
                depth: 0,
                ..
            }
        ));
        assert!(matches!(
            &blocks[3].body[2],
            Element::Item {
                marker: Marker::Task(false),
                depth: 0,
                ..
            }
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
    fn fenced_and_indented_code_blocks_parse_cleanly() {
        let blocks = parse("```rust no_run\nfn main() {\n    let n = 1 + 2;\n}\n```");
        assert_eq!(
            blocks[0].body,
            [Element::CodeBlock {
                language: Some("rust".into()),
                code: "fn main() {\n    let n = 1 + 2;\n}".into(),
            }]
        );
        let plain = parse("```\n# Not a heading\n```");
        assert_eq!(plain.len(), 1);
        assert!(plain[0].heading.is_none());
        assert_eq!(
            plain[0].body,
            [Element::CodeBlock {
                language: None,
                code: "# Not a heading".into(),
            }]
        );
        let tilde = parse("~~~python\nx = 1\n~~~");
        assert_eq!(
            tilde[0].body,
            [Element::CodeBlock {
                language: Some("python".into()),
                code: "x = 1".into(),
            }]
        );
        let indented = parse("    let x = 42;\n");
        assert_eq!(
            indented[0].body,
            [Element::CodeBlock {
                language: None,
                code: "let x = 42;".into(),
            }]
        );
    }

    #[test]
    fn nested_lists_preserve_depth_markers_and_formatting() {
        let md = "- parent\n  - child **bold**\n    1. first\n    2. second\n  - [x] done\n  - [ ] todo\n- sibling";
        let blocks = parse(md);
        assert_eq!(blocks.len(), 2);
        let summary: Vec<_> = blocks
            .iter()
            .flat_map(|b| &b.body)
            .map(|el| match el {
                Element::Item {
                    marker,
                    depth,
                    spans,
                } => (
                    match marker {
                        Marker::Bullet => "bullet".to_owned(),
                        Marker::Number(n) => format!("{n}."),
                        Marker::Task(done) => format!("task:{done}"),
                    },
                    *depth,
                    spans.iter().map(|s| s.text.as_str()).collect::<String>(),
                ),
                other => panic!("unexpected element: {other:?}"),
            })
            .collect();
        assert_eq!(
            summary,
            [
                ("bullet".into(), 0, "parent".into()),
                ("bullet".into(), 1, "child bold".into()),
                ("1.".into(), 2, "first".into()),
                ("2.".into(), 2, "second".into()),
                ("task:true".into(), 1, "done".into()),
                ("task:false".into(), 1, "todo".into()),
                ("bullet".into(), 0, "sibling".into()),
            ]
        );
        // Inline strong formatting survived inside the nested child item.
        assert!(matches!(
            &blocks[0].body[1],
            Element::Item { spans, .. } if spans.iter().any(|s| s.strong && s.text == "bold")
        ));
    }

    #[test]
    fn nested_list_with_code_block_does_not_bail_to_literal() {
        let md = "- step one\n\n  ```sh\n  echo hi\n  ```\n";
        let blocks = parse(md);
        assert_eq!(blocks.len(), 1);
        assert!(matches!(
            &blocks[0].body[0],
            Element::Item {
                marker: Marker::Bullet,
                depth: 0,
                ..
            }
        ));
        assert_eq!(
            blocks[0].body[1],
            Element::CodeBlock {
                language: Some("sh".into()),
                code: "echo hi".into(),
            }
        );
    }

    #[test]
    fn horizontal_rules_parse_as_rule_elements() {
        for rule in ["---", "***", "___"] {
            assert_eq!(parse(rule)[0].body, [Element::Rule], "{rule}");
        }
        let doc = parse("# Title\n\nIntro\n\n---\n\nAfter");
        assert_eq!(doc.len(), 1);
        assert!(matches!(doc[0].body[0], Element::Paragraph(_)));
        assert_eq!(doc[0].body[1], Element::Rule);
        assert!(matches!(doc[0].body[2], Element::Paragraph(_)));
    }

    #[test]
    fn images_parse_standalone_and_inline_without_bailing_to_literal() {
        let standalone = parse("![Architecture](diagram.svg)");
        assert_eq!(
            standalone[0].body,
            [Element::Image {
                alt: "Architecture".into(),
                src: "diagram.svg".into(),
            }]
        );
        let empty_alt = parse("![](https://example.org/pic.png)");
        assert_eq!(
            empty_alt[0].body,
            [Element::Image {
                alt: String::new(),
                src: "https://example.org/pic.png".into(),
            }]
        );
        let inline = parse("See ![badge](status.svg) here");
        assert!(matches!(
            &inline[0].body[0],
            Element::Paragraph(spans)
                if spans.iter().map(|s| s.text.as_str()).collect::<String>() == "See [badge] here"
        ));
        let linked = parse("[![logo](logo.png)](https://example.org/)");
        assert!(matches!(
            &linked[0].body[0],
            Element::Paragraph(spans) if spans.len() == 1 && spans[0].link && spans[0].text == "logo"
        ));
    }

    #[test]
    fn raw_html_and_reference_definitions_stay_literal_and_link_targets_are_not_retained() {
        for text in [
            "[target]: example",
            "<script>alert(1)</script>",
            "<b>not markup</b>",
        ] {
            assert_eq!(parse(text)[0].body, [Element::Literal(text.into())]);
        }
        let blocks = parse("[**text**](file:///example)");
        assert!(
            matches!(&blocks[0].body[0], Element::Paragraph(spans) if spans[0].strong && spans[0].link && spans[0].text == "text")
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
