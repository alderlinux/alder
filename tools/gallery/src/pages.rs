//! The page registry. A kit issue adds its widgets by writing a function with the signature of
//! [`Build`] in a module of its own and appending one line to [`PAGES`]. Nothing else in the
//! gallery changes.

use alder_tokens::{Palette, Tokens};
use alder_ui::{Scheme, rgba};
use gtk4 as gtk;
use gtk4::prelude::*;

/// What a page needs to draw itself.
pub struct Context<'a> {
    pub tokens: &'a Tokens,
    pub scheme: Scheme,
}

pub type Build = fn(&Context) -> gtk::Widget;

pub struct Page {
    /// The name `--page` takes.
    pub name: &'static str,
    pub build: Build,
}

/// Every page, in the order the gallery shows them when no `--page` is given.
pub const PAGES: &[Page] = &[
    Page {
        name: "palette",
        build: palette,
    },
    Page {
        name: "type",
        build: type_scale,
    },
    Page {
        name: "frame-files",
        build: crate::frame::files,
    },
    Page {
        name: "frame-monitor",
        build: crate::frame::monitor,
    },
    Page {
        name: "meters",
        build: crate::usage::meters,
    },
    Page {
        name: "usage-rows",
        build: crate::usage::usage_rows,
    },
    Page {
        name: "usage-table",
        build: crate::usage::usage_table,
    },
    Page {
        name: "command-palette",
        build: crate::palette::results,
    },
    Page {
        name: "command-palette-empty",
        build: crate::palette::none,
    },
    Page {
        name: "charts",
        build: crate::charts::lines,
    },
    Page {
        name: "core-grid",
        build: crate::charts::cores,
    },
    Page {
        name: "dialogs",
        build: crate::dialogs::dialogs,
    },
    Page {
        name: "jobs",
        build: crate::dialogs::jobs,
    },
    Page {
        name: "open-in",
        build: crate::open::menus,
    },
    Page {
        name: "open-with",
        build: crate::open::dialog,
    },
    Page {
        name: "chips",
        build: crate::small::chips,
    },
    Page {
        name: "notices",
        build: crate::small::notices,
    },
];

fn column() -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 8);
    b.set_margin_top(16);
    b.set_margin_bottom(16);
    b.set_margin_start(16);
    b.set_margin_end(16);
    b
}

fn heading(text: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.set_xalign(0.0);
    l.add_css_class("title");
    l
}

fn palette(cx: &Context) -> gtk::Widget {
    let pal: &Palette = match cx.scheme {
        Scheme::Light => &cx.tokens.light,
        Scheme::Dark => &cx.tokens.dark,
    };
    let mut names: Vec<&str> = pal.names().collect();
    names.sort_unstable();
    let root = column();
    root.append(&heading("Palette"));
    let grid = gtk::FlowBox::new();
    grid.set_selection_mode(gtk::SelectionMode::None);
    grid.set_min_children_per_line(4);
    grid.set_max_children_per_line(8);
    grid.set_homogeneous(true);
    let provider = gtk::CssProvider::new();
    let mut css = String::new();
    for (i, name) in names.iter().enumerate() {
        css += &format!(".swatch-{i} {{ background: {}; }}\n", rgba(pal.get(name)));
        let cell = gtk::Box::new(gtk::Orientation::Vertical, 2);
        let chip = gtk::Box::new(gtk::Orientation::Vertical, 0);
        chip.set_size_request(96, 36);
        chip.add_css_class(&format!("swatch-{i}"));
        let label = gtk::Label::new(Some(name));
        label.set_xalign(0.0);
        label.add_css_class("caption");
        cell.append(&chip);
        cell.append(&label);
        grid.insert(&cell, -1);
    }
    provider.load_from_string(&css);
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
        );
    }
    root.append(&grid);
    root.upcast()
}

fn type_scale(cx: &Context) -> gtk::Widget {
    let mut sizes: Vec<(&str, f32)> = [
        "caption", "small", "body", "body-lg", "title", "heading", "display", "hero",
    ]
    .into_iter()
    .map(|n| (n, cx.tokens.type_size(n)))
    .collect();
    sizes.sort_by(|a, b| a.1.total_cmp(&b.1));
    let root = column();
    root.append(&heading("Type scale"));
    let provider = gtk::CssProvider::new();
    let mut css = String::new();
    for (name, px) in &sizes {
        css += &format!(".type-{name} {{ font-size: {px}px; }}\n");
        let l = gtk::Label::new(Some(&format!("{name} {px} px: Alder, quietly")));
        l.set_xalign(0.0);
        l.add_css_class(&format!("type-{name}"));
        root.append(&l);
    }
    provider.load_from_string(&css);
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
        );
    }
    root.upcast()
}
