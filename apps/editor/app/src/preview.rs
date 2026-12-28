//! Inert native widgets. Text goes to labels as plain UTF-8; only editor-owned Pango
//! attributes carry style. No destination, markup parser or image loader is involved.
use alder_editor_model::preview::{self, Block, Element, Marker, Span, Spans};
use alder_tokens::{Rgba, Tokens};
use libadwaita::{
    gtk::{
        self,
        Orientation::{Horizontal, Vertical},
        pango,
    },
    prelude::*,
};
use std::{cell::Cell, collections::BTreeMap, num::NonZeroU32};

pub struct Preview {
    pub root: gtk::ScrolledWindow,
    pub toggle: gtk::ToggleButton,
    suspended: Cell<bool>,
    tokens: Tokens,
}

impl Preview {
    pub fn new(tokens: &Tokens) -> Self {
        let toggle = gtk::ToggleButton::builder()
            .active(true)
            .sensitive(false)
            .has_frame(false)
            .valign(gtk::Align::Center)
            .focus_on_click(false)
            .child(&crate::chrome::image("columns-2"))
            .tooltip_text("Markdown preview")
            .build();
        toggle.add_css_class("alder-tool");
        toggle.update_property(&[gtk::accessible::Property::Label("Markdown preview")]);
        let root = gtk::ScrolledWindow::builder()
            .visible(false)
            .vexpand(true)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .build();
        root.add_css_class("editor-preview");
        root.update_property(&[gtk::accessible::Property::Label(
            "Read-only Markdown preview",
        )]);
        Self {
            root,
            toggle,
            suspended: Cell::default(),
            tokens: tokens.clone(),
        }
    }

    pub fn suspend(&self, suspended: bool) {
        self.suspended.set(suspended);
        self.root
            .set_visible(!suspended && self.toggle.is_sensitive() && self.toggle.is_active());
    }

    pub fn available(&self, markdown: bool) {
        self.toggle.set_sensitive(markdown);
        let visible = markdown && self.toggle.is_active();
        self.root.set_visible(visible && !self.suspended.get());
        if visible {
            self.toggle.add_css_class("on");
        } else {
            self.toggle.remove_css_class("on");
            self.root.set_child(gtk::Widget::NONE);
        }
    }

    pub fn install(&self, blocks: Vec<Block>) -> Page {
        let dark = self.root.settings().is_gtk_application_prefer_dark_theme();
        let style = Style {
            link: self.tokens.syntax.palette(dark).get("type"),
            code: if dark {
                &self.tokens.dark
            } else {
                &self.tokens.light
            }
            .get("fill-2"),
            mono: self.tokens.font("mono").unwrap_or("monospace"),
            indent: self.tokens.space("4").unwrap_or(16.0).round() as i32,
        };
        let paper = gtk::Box::new(Vertical, 0);
        paper.add_css_class("preview-paper");
        if dark {
            paper.add_css_class("dark");
        }
        let mut markers = BTreeMap::new();
        for block in &blocks {
            let section = gtk::Box::new(Horizontal, 0);
            section.add_css_class("preview-section");
            let marker = gtk::Box::new(Vertical, 0);
            marker.set_valign(gtk::Align::Start);
            marker.add_css_class("preview-marker");
            section.append(&marker);
            markers.insert(*block.lines.start(), marker);
            let body = gtk::Box::new(Vertical, 0);
            body.set_hexpand(true);
            section.append(&body);
            if let Some(heading) = &block.heading {
                let title = style.text(&heading.spans);
                title.add_css_class(if heading.title {
                    "preview-title"
                } else {
                    "preview-heading"
                });
                title.set_accessible_role(gtk::AccessibleRole::Heading);
                body.append(&title);
            }
            for element in &block.body {
                body.append(&style.element(element));
            }
            paper.append(&section);
        }
        self.root.set_child(Some(&paper));
        Page {
            blocks,
            markers,
            selected: Cell::default(),
        }
    }
}

pub struct Page {
    blocks: Vec<Block>,
    markers: BTreeMap<NonZeroU32, gtk::Box>,
    selected: Cell<Option<NonZeroU32>>,
}

impl Page {
    pub fn follow(&self, line: NonZeroU32) {
        let current = preview::current(&self.blocks, line);
        let previous = self.selected.replace(current);
        if previous != current {
            if let Some(old) = previous.and_then(|key| self.markers.get(&key)) {
                old.remove_css_class("on");
            }
            if let Some(new) = current.and_then(|key| self.markers.get(&key)) {
                new.add_css_class("on");
            }
        }
    }
}

struct Style<'a> {
    link: Rgba,
    code: Rgba,
    mono: &'a str,
    indent: i32,
}

fn label(text: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(pango::WrapMode::WordChar)
        .build()
}

// Pango colour channels are 16-bit; tokens are 8-bit.
fn channel(c: u8) -> u16 {
    u16::from_be_bytes([c, c])
}

impl Style<'_> {
    fn text(&self, spans: &[Span]) -> gtk::Label {
        let mut text = String::new();
        let attrs = pango::AttrList::new();
        for span in spans {
            let start = text.len();
            text.push_str(&span.text);
            let add = |mut attr: pango::Attribute| {
                attr.set_start_index(u32::try_from(start).unwrap_or(u32::MAX));
                attr.set_end_index(u32::try_from(text.len()).unwrap_or(u32::MAX));
                attrs.insert(attr);
            };
            if span.strong {
                add(pango::AttrInt::new_weight(pango::Weight::Bold).into());
            }
            if span.emphasis {
                add(pango::AttrInt::new_style(pango::Style::Italic).into());
            }
            if span.link {
                add(pango::AttrInt::new_underline(pango::Underline::Single).into());
                let c = self.link;
                add(
                    pango::AttrColor::new_foreground(channel(c.r), channel(c.g), channel(c.b))
                        .into(),
                );
            }
            if span.code {
                add(pango::AttrString::new_family(self.mono).into());
                let c = self.code;
                add(
                    pango::AttrColor::new_background(channel(c.r), channel(c.g), channel(c.b))
                        .into(),
                );
                add(pango::AttrInt::new_background_alpha(channel(c.a)).into());
            }
        }
        let result = label(&text);
        result.set_attributes(Some(&attrs));
        if spans.iter().any(|s| s.link) {
            result.set_tooltip_text(Some("Links are shown as text in the preview"));
        }
        result
    }

    fn element(&self, element: &Element) -> gtk::Widget {
        match element {
            Element::Paragraph(spans) => {
                let text = self.text(spans);
                text.add_css_class("preview-paragraph");
                text.upcast()
            }
            Element::Literal(raw) => label(raw).upcast(),
            Element::Quote(spans) => {
                let quote = self.text(spans);
                quote.add_css_class("preview-quote");
                quote.upcast()
            }
            Element::Item {
                marker,
                depth,
                spans,
            } => {
                let row = gtk::Box::new(Horizontal, 0);
                row.add_css_class("preview-item");
                if *depth > 0 {
                    row.set_margin_start(i32::from((*depth).min(8)) * self.indent);
                }
                let text = self.text(spans);
                match marker {
                    Marker::Task(done) => {
                        let check = gtk::CheckButton::builder()
                            .active(*done)
                            .sensitive(false)
                            .focusable(false)
                            .valign(gtk::Align::Center)
                            .tooltip_text("Read-only task")
                            .build();
                        check
                            .update_property(&[gtk::accessible::Property::Label("Read-only task")]);
                        row.append(&check);
                        if *done {
                            text.add_css_class("preview-done");
                        }
                    }
                    Marker::Bullet => row.append(&gtk::Label::new(Some("•"))),
                    Marker::Number(n) => row.append(&gtk::Label::new(Some(&format!("{n}.")))),
                }
                row.append(&text);
                row.upcast()
            }
            Element::CodeBlock { language, code } => {
                let block = gtk::Box::new(Vertical, 0);
                block.add_css_class("preview-code");
                if let Some(lang) = language {
                    let header = gtk::Label::builder().label(lang).xalign(0.0).build();
                    header.add_css_class("preview-code-lang");
                    block.append(&header);
                }
                let body = gtk::Label::builder().label(code).xalign(0.0).build();
                body.add_css_class("preview-code-body");
                let scroll = gtk::ScrolledWindow::builder()
                    .vscrollbar_policy(gtk::PolicyType::Never)
                    .propagate_natural_height(true)
                    .child(&body)
                    .build();
                block.append(&scroll);
                block.upcast()
            }
            Element::Rule => {
                let rule = gtk::Separator::new(Horizontal);
                rule.add_css_class("preview-rule");
                rule.upcast()
            }
            Element::Image { alt, src } => {
                let card = gtk::Box::new(Horizontal, 0);
                card.add_css_class("preview-image");
                card.set_tooltip_text(Some("Images are shown as placeholders in the preview"));
                let glyph = crate::chrome::image("image");
                glyph.set_valign(gtk::Align::Center);
                card.append(&glyph);
                let meta = gtk::Box::new(Vertical, 0);
                meta.set_hexpand(true);
                let title = label(if alt.is_empty() { "Image" } else { alt });
                title.add_css_class("preview-image-alt");
                meta.append(&title);
                if !src.is_empty() {
                    let source = gtk::Label::builder()
                        .label(src)
                        .xalign(0.0)
                        .ellipsize(pango::EllipsizeMode::Middle)
                        .build();
                    source.add_css_class("preview-image-src");
                    meta.append(&source);
                }
                card.append(&meta);
                card.upcast()
            }
            Element::Table(rows) => gtk::ScrolledWindow::builder()
                .vscrollbar_policy(gtk::PolicyType::Never)
                .propagate_natural_height(true)
                .child(&table(self, rows))
                .build()
                .upcast(),
        }
    }
}

fn table(style: &Style<'_>, rows: &[Vec<Spans>]) -> gtk::Grid {
    let grid = gtk::Grid::new();
    grid.add_css_class("preview-table");
    for (y, row) in (0..=i32::MAX).zip(rows) {
        for (x, spans) in (0..=i32::MAX).zip(row) {
            let cell = style.text(spans);
            cell.set_wrap(false);
            if y == 0 {
                cell.add_css_class("preview-column");
            }
            if usize::try_from(x).ok() == row.len().checked_sub(1) {
                cell.set_xalign(1.0);
                cell.add_css_class("preview-last");
            } else {
                cell.set_hexpand(true);
            }
            grid.attach(&cell, x, y, 1, 1);
        }
    }
    grid
}

#[cfg(test)]
mod tests {
    use super::*;
    use alder_editor_model::fixtures;

    #[test]
    #[ignore = "requires a disposable GTK display"]
    fn labels_are_literal_links_are_inert_and_tasks_are_read_only() {
        gtk::test_synced(|| {
            let preview = Preview::new(&Tokens::load().unwrap());
            let page = preview.install(preview::parse(fixtures::LISBON_TEXT));
            for (line, selected) in [(20, 17), (23, 23)] {
                page.follow(NonZeroU32::new(line).unwrap());
                let marked: Vec<_> = page
                    .markers
                    .iter()
                    .filter(|(_, m)| m.has_css_class("on"))
                    .map(|(n, _)| n.get())
                    .collect();
                assert_eq!(marked, [selected]);
            }
            let text = "<span foreground='red'>unsafe</span>\n\n[Inês &amp; me](file:///example)\n\n![alt](https://example.org/)\n\n- [x] done\n- [ ] later";
            let _page = preview.install(preview::parse(text));
            let mut widgets = vec![preview.root.clone().upcast::<gtk::Widget>()];
            let mut labels = Vec::new();
            let mut checks = Vec::new();
            while let Some(widget) = widgets.pop() {
                assert!(!widget.is::<gtk::LinkButton>() && !widget.is::<gtk::Picture>());
                if let Some(label) = widget.downcast_ref::<gtk::Label>() {
                    assert!(!label.uses_markup());
                    if label.text() == "Inês & me" {
                        assert!(label.tooltip_text().is_some());
                    }
                    labels.push(label.text().to_string());
                }
                if let Some(check) = widget.downcast_ref::<gtk::CheckButton>() {
                    assert!(!check.is_sensitive() && !check.is_focusable());
                    checks.push(check.is_active());
                }
                let mut child = widget.first_child();
                while let Some(w) = child {
                    child = w.next_sibling();
                    widgets.push(w);
                }
            }
            checks.sort();
            assert_eq!(checks, [false, true]);
            for expected in [
                "<span foreground='red'>unsafe</span>",
                "Inês & me",
                "alt",
                "https://example.org/",
            ] {
                assert!(labels.iter().any(|s| s == expected), "{labels:?}");
            }
        });
    }
}
