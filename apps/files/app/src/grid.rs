use alder_fileops::EntryKind;
use alder_files_model::{
    Contents, EntryView, Secondary,
    controls::{COLUMNS, grid_columns},
};
use libadwaita::{gio, gtk, prelude::*};

/// Character width cap for grid tile labels: wide enough for whole single-line folder names
/// ("Documents", "Downloads", "Templates") and clean two-line wrapping for longer file names
/// without letting one long name inflate every column in the grid.
const LABEL_MAX_CHARS: i32 = 14;

fn folder_icon(name: &str, secondary: Option<Secondary>) -> &'static str {
    match (name, secondary) {
        ("Groves", _) | (_, Some(Secondary::Folder(Contents::Groves(_)))) => "folder-groves",
        ("Projects", _)
        | (_, Some(Secondary::Folder(Contents::Repositories(_) | Contents::Projects))) => {
            "folder-projects"
        }
        ("Documents", _) => "folder-documents",
        ("Downloads", _) => "folder-download",
        ("Music", _) => "folder-music",
        ("Pictures", _) => "folder-pictures",
        ("Videos", _) => "folder-videos",
        _ => "folder",
    }
}

pub fn art(entry: &EntryView, size: i32, show_badge: bool) -> gtk::Overlay {
    let name = entry.key.name.as_str();
    let image = match entry.kind {
        EntryKind::Folder => {
            // Fall back to the ordinary folder on systems without the Alder theme.
            let image = gtk::Image::from_gicon(&gio::ThemedIcon::with_default_fallbacks(
                folder_icon(name, entry.secondary),
            ));
            image.set_pixel_size(size);
            image.upcast::<gtk::Widget>()
        }
        EntryKind::File | EntryKind::Link => crate::file_art::page(name, size),
    };
    let art = gtk::Overlay::new();
    art.set_halign(gtk::Align::Center);
    art.set_child(Some(&image));
    if entry.starred {
        let star = gtk::Image::from_icon_name("star-symbolic");
        star.add_css_class("files-star");
        star.set_halign(gtk::Align::Start);
        star.set_valign(gtk::Align::End);
        art.add_overlay(&star);
    }
    if show_badge && entry.git.and_then(|mark| mark.badge()).is_some() {
        let badge = crate::project_row::badge(entry.git);
        badge.set_halign(gtk::Align::End);
        badge.set_valign(gtk::Align::End);
        art.add_overlay(&badge);
    }
    art
}

fn tile(entry: &EntryView, size: i32) -> gtk::Box {
    let tile = gtk::Box::new(gtk::Orientation::Vertical, 0);
    tile.add_css_class("files-tile");
    tile.update_property(&[gtk::accessible::Property::Label(entry.label.as_str())]);
    crate::project_row::dim(&tile, entry.git);
    tile.append(&art(entry, size, true));
    let name = gtk::Label::new(Some(entry.key.name.as_str()));
    name.set_halign(gtk::Align::Center);
    name.set_justify(gtk::Justification::Center);
    name.set_wrap(true);
    name.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    name.set_lines(2);
    name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    name.set_max_width_chars(LABEL_MAX_CHARS);
    name.add_css_class("files-name");
    tile.append(&name);
    if let Some(detail) = entry.secondary {
        let meta = gtk::Label::new(Some(&detail.to_string()));
        meta.set_halign(gtk::Align::Center);
        meta.set_ellipsize(gtk::pango::EllipsizeMode::End);
        meta.set_max_width_chars(LABEL_MAX_CHARS);
        meta.add_css_class("files-meta");
        tile.append(&meta);
    }
    tile
}

/// Number of whole columns that fit inside `viewport_width` using `layout`.
pub fn columns_for_width(viewport_width: i32, layout: crate::style::GridLayout) -> u16 {
    if viewport_width <= 0 {
        return COLUMNS;
    }
    grid_columns(
        viewport_width,
        layout.column_width(),
        layout.grid_pad_h,
        COLUMNS,
    )
}

pub fn grid(
    selection: &gtk::SingleSelection,
    size: i32,
    menu: Option<crate::grove_row::FolderMenu>,
    dnd: Option<crate::dnd::Hooks>,
) -> gtk::GridView {
    let factory = crate::listing::factory(move |entry| {
        let widget = tile(entry, size);
        crate::grove_row::bind(&widget, entry, menu.as_ref());
        crate::dnd::bind(&widget, entry, dnd.as_ref());
        widget.upcast()
    });
    let grid = gtk::GridView::new(Some(selection.clone()), Some(factory));
    grid.add_css_class("files-grid");
    // Allow GTK to drop column count all the way down to 1 in narrow windows so the last column
    // is never cut off horizontally (#1507).
    grid.set_min_columns(1);
    grid.set_max_columns(COLUMNS.into());
    grid
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_folders_ask_for_the_drawn_icons() {
        let items = Some(Secondary::Folder(Contents::Items(0)));
        for (name, icon) in [
            ("Desktop", "folder"),
            ("Documents", "folder-documents"),
            ("Downloads", "folder-download"),
            ("Groves", "folder-groves"),
            ("Music", "folder-music"),
            ("Pictures", "folder-pictures"),
            ("Projects", "folder-projects"),
            ("Public", "folder"),
            ("Templates", "folder"),
            ("Videos", "folder-videos"),
            ("scratch", "folder"),
        ] {
            assert_eq!(folder_icon(name, items), icon, "{name}");
        }
        // ~/Groves gets folder-groves whether or not any grove exists yet (#1306).
        for secondary in [
            None,
            Some(Secondary::Folder(Contents::Items(0))),
            Some(Secondary::Folder(Contents::Groves(0))),
            Some(Secondary::Folder(Contents::Groves(4))),
        ] {
            assert_eq!(folder_icon("Groves", secondary), "folder-groves");
        }
        assert_eq!(
            folder_icon("CustomGroves", Some(Secondary::Folder(Contents::Groves(2)))),
            "folder-groves"
        );
        // ~/Projects gets folder-projects regardless of repository count or link metadata.
        for secondary in [
            None,
            Some(Secondary::Folder(Contents::Items(0))),
            Some(Secondary::Folder(Contents::Repositories(0))),
            Some(Secondary::Folder(Contents::Repositories(9))),
            Some(Secondary::Folder(Contents::Projects)),
        ] {
            assert_eq!(folder_icon("Projects", secondary), "folder-projects");
        }
        assert_eq!(
            folder_icon("Code", Some(Secondary::Folder(Contents::Projects))),
            "folder-projects"
        );
    }

    #[test]
    fn narrow_window_grid_layout_fits_whole_columns_without_clipping() -> Result<(), String> {
        let style = crate::style::Style::load()?;
        let layout = style.icons.layout;
        // 800px window minus ~228px sidebar leaves ~572px for the grid viewport.
        let at_800 = columns_for_width(572, layout);
        assert_eq!(at_800, 4);
        assert!(layout.grid_pad_h + i32::from(at_800) * layout.column_width() <= 572);
        // Default width reaches the full 6-column Home grid.
        assert_eq!(columns_for_width(1008, layout), COLUMNS);
        // Unallocated widget falls back cleanly to COLUMNS; tiny widths clamp to 1 whole column.
        assert_eq!(columns_for_width(0, layout), COLUMNS);
        assert_eq!(columns_for_width(140, layout), 1);
        Ok(())
    }
}
