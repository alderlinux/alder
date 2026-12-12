use alder_view::{Chip, Dye, Monogram, Text, Tone};
use gtk4 as gtk;
use gtk4::prelude::*;

use super::{icon, metric};

fn dye_class(dye: Dye) -> &'static str {
    match dye {
        Dye::Ochre => "ochre",
        Dye::Fen => "fen",
        Dye::Slate => "slate",
        Dye::Clay => "clay",
        Dye::Moss => "moss",
        Dye::Heather => "heather",
    }
}

fn tone_class(tone: Tone) -> &'static str {
    match tone {
        Tone::Neutral => "neutral",
        Tone::Ok => "ok",
        Tone::Warn => "warn",
        Tone::Danger => "danger",
        Tone::Info => "info",
        Tone::Accent => "accent",
    }
}

/// The lettered tile in a grove's dye. A grove dye appears only here and in [`chip`]. `small` is
/// the size a chip carries.
pub fn monogram(letter: Monogram, dye: Dye, small: bool) -> gtk::Widget {
    let tile = gtk::Label::new(Some(&letter.letter().to_string()));
    tile.add_css_class("alder-mono");
    tile.add_css_class(dye_class(dye));
    tile.set_valign(gtk::Align::Center);
    if small {
        tile.add_css_class("small");
    }
    tile.upcast()
}

/// A status pill: a dot and words, both in the colour role.
pub fn status_pill(tone: Tone, text: &Text) -> gtk::Widget {
    let pill = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    pill.add_css_class("alder-pill");
    pill.add_css_class(tone_class(tone));
    pill.set_halign(gtk::Align::Start);
    pill.set_valign(gtk::Align::Center);
    let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    dot.add_css_class("alder-pdot");
    dot.set_valign(gtk::Align::Center);
    pill.append(&dot);
    pill.append(&gtk::Label::new(Some(text.as_str())));
    pill.upcast()
}

/// A small inline label from its view: the grove chip, a tag, or a status pill.
pub fn chip(view: &Chip) -> gtk::Widget {
    match view {
        Chip::Grove {
            monogram: letter,
            dye,
            name,
        } => {
            let chip = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            chip.add_css_class("alder-chip");
            chip.set_halign(gtk::Align::Start);
            chip.set_valign(gtk::Align::Center);
            chip.append(&monogram(*letter, *dye, true));
            chip.append(&gtk::Label::new(Some(name.as_str())));
            chip.upcast()
        }
        Chip::Tag { icon: glyph, text } => {
            let tag = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            tag.add_css_class("alder-tag");
            tag.set_halign(gtk::Align::Start);
            tag.set_valign(gtk::Align::Center);
            if let Some(g) = glyph {
                let image = icon(g);
                image.set_pixel_size(metric("icon-sm") - 2);
                tag.append(&image);
            }
            tag.append(&gtk::Label::new(Some(text.as_str())));
            tag.upcast()
        }
        Chip::Pill { tone, text } => status_pill(*tone, text),
    }
}
