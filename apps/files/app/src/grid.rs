use alder_fileops::EntryKind;
use alder_files_model::{Contents, EntryView, Secondary, controls::COLUMNS};
use libadwaita::{gio, glib, gtk, prelude::*};

fn art(entry: &EntryView, size: i32) -> gtk::Overlay {
    let name = entry.key.name.as_str();
    let groves = matches!(
        entry.secondary,
        Some(Secondary::Folder(Contents::Groves(_)))
    );
    let image = match entry.kind {
        EntryKind::Folder => gtk::Image::from_icon_name(match name {
            _ if groves => "folder-symbolic",
            "Documents" => "folder-documents",
            "Downloads" => "folder-download",
            "Music" => "folder-music",
            "Pictures" => "folder-pictures",
            "Videos" => "folder-videos",
            _ => "folder",
        }),
        EntryKind::File | EntryKind::Link => {
            // Name-only content type lookup: never inspect the user's files in fixture mode.
            let (mime, _) = gio::content_type_guess(Some(name), None);
            gtk::Image::from_gicon(&gio::content_type_get_icon(&mime))
        }
    };
    image.set_pixel_size(size);
    let art = gtk::Overlay::new();
    art.set_halign(gtk::Align::Center);
    art.set_child(Some(&image));
    if let Some(Secondary::Folder(kind)) = entry.secondary {
        let emblem = match kind {
            Contents::Groves(_) => {
                image.add_css_class("files-groves");
                Some("boxes-symbolic")
            }
            Contents::Repositories(_) => Some("folder-git-2-symbolic"),
            Contents::Items(_) => None,
        };
        if let Some(icon) = emblem {
            let glyph = gtk::Image::from_icon_name(icon);
            glyph.add_css_class(if groves {
                "files-groves"
            } else {
                "files-repos"
            });
            glyph.set_halign(gtk::Align::Center);
            glyph.set_valign(gtk::Align::Center);
            art.add_overlay(&glyph);
        }
    }
    if entry.starred {
        let star = gtk::Image::from_icon_name("star-symbolic");
        star.add_css_class("files-star");
        star.set_halign(gtk::Align::Start);
        star.set_valign(gtk::Align::End);
        art.add_overlay(&star);
    }
    art
}

fn tile(entry: &EntryView, size: i32) -> gtk::Box {
    let tile = gtk::Box::new(gtk::Orientation::Vertical, 0);
    tile.add_css_class("files-tile");
    tile.update_property(&[gtk::accessible::Property::Label(entry.label.as_str())]);
    tile.append(&art(entry, size));
    let name = gtk::Label::new(Some(entry.key.name.as_str()));
    name.set_halign(gtk::Align::Center);
    name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    name.add_css_class("files-name");
    tile.append(&name);
    if let Some(detail) = entry.secondary {
        let meta = gtk::Label::new(Some(&detail.to_string()));
        meta.add_css_class("files-meta");
        tile.append(&meta);
    }
    tile
}

pub fn grid(entries: &[EntryView], size: i32) -> (gtk::GridView, gtk::SingleSelection) {
    let store = gio::ListStore::new::<glib::BoxedAnyObject>();
    for entry in entries {
        store.append(&glib::BoxedAnyObject::new(entry.clone()));
    }
    let selection = gtk::SingleSelection::builder()
        .autoselect(false)
        .can_unselect(true)
        .model(&store)
        .build();
    if let Some(pos) = entries
        .iter()
        .position(|e| e.selected)
        .and_then(|n| u32::try_from(n).ok())
    {
        selection.set_selected(pos);
    }
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_bind(move |_, obj| {
        let Some(item) = obj.downcast_ref::<gtk::ListItem>() else {
            tracing::error!("unexpected grid list item");
            return;
        };
        let Some(value) = item.item().and_downcast::<glib::BoxedAnyObject>() else {
            tracing::error!("missing grid entry");
            return;
        };
        match value.try_borrow::<EntryView>() {
            Ok(entry) => item.set_child(Some(&tile(&entry, size))),
            Err(error) => tracing::error!(%error, "cannot bind grid entry"),
        }
    });
    let grid = gtk::GridView::new(Some(selection.clone()), Some(factory));
    grid.add_css_class("files-grid");
    grid.set_max_columns(COLUMNS.into());
    grid.set_min_columns(COLUMNS.into());
    grid.update_property(&[gtk::accessible::Property::Label("Folder contents")]);
    (grid, selection)
}
