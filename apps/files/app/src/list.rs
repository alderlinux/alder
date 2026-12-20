//! Column headers choose the sort. The model, not a GTK sort model, orders the entries.
use alder_fileops::EntryKind;
use alder_files_model::{
    EntryView, Sort, SortField,
    project::{Change, Mark},
};
use libadwaita::{gio, gtk, prelude::*};

fn name(entry: &EntryView, size: i32) -> gtk::Widget {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    if entry.kind == EntryKind::Folder {
        row.append(&crate::grid::art(entry, size, false));
    } else {
        let (mime, _) = gio::content_type_guess(Some(entry.key.name.as_str()), None);
        let icon = if gio::content_type_is_unknown(&mime) {
            gtk::Image::from_icon_name("file-text-symbolic")
        } else {
            gtk::Image::from_gicon(&gio::content_type_get_symbolic_icon(&mime))
        };
        icon.add_css_class("files-entry-icon");
        icon.set_valign(gtk::Align::Center);
        row.append(&icon);
    }
    let label = gtk::Label::new(Some(entry.key.name.as_str()));
    label.add_css_class("files-entry-name");
    label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    row.append(&label);
    crate::project_row::dim(&row, entry.git);
    if let Some(mark @ (Mark::Inside(_) | Mark::File(Change::Ignored))) = entry.git {
        let note = gtk::Label::new(Some(&mark.description()));
        note.add_css_class("files-note");
        note.set_ellipsize(gtk::pango::EllipsizeMode::End);
        row.append(&note);
    }
    row.update_property(&[gtk::accessible::Property::Label(entry.label.as_str())]);
    row.upcast()
}

fn detail(value: &str, git: Option<Mark>) -> gtk::Widget {
    let label = gtk::Label::new(Some(value));
    label.add_css_class("files-detail");
    crate::project_row::dim(&label, git);
    label.set_xalign(1.0);
    label.upcast()
}

pub fn list(
    selection: &gtk::SingleSelection,
    sort: Sort,
    show_git: bool,
    size: i32,
    menu: Option<crate::grove_row::FolderMenu>,
    dnd: Option<crate::dnd::Hooks>,
    on_sort: impl Fn(&str) + 'static,
) -> Result<gtk::ColumnView, String> {
    let list = gtk::ColumnView::new(Some(selection.clone()));
    list.add_css_class("files-list");
    for (field, id, title, factory) in [
        (
            SortField::Name,
            "sort.name",
            "NAME",
            crate::listing::factory(move |e| {
                let row = name(e, size);
                crate::grove_row::bind(&row, e, menu.as_ref());
                crate::dnd::bind(&row, e, dnd.as_ref());
                row
            }),
        ),
        (
            SortField::Size,
            "sort.size",
            "SIZE",
            crate::listing::factory(|e| {
                detail(
                    &e.secondary.map(|s| s.to_string()).unwrap_or_default(),
                    e.git,
                )
            }),
        ),
        (
            SortField::Modified,
            "sort.modified",
            "MODIFIED",
            crate::listing::factory(|e| detail(&e.modified.to_string(), e.git)),
        ),
    ] {
        let column = gtk::ColumnViewColumn::new(Some(title), Some(factory));
        column.set_id(Some(id));
        column.set_expand(field == SortField::Name);
        // GTK requires a sorter to expose an interactive header and direction
        // indicator. Leave the comparison chain empty: FL3 supplies the order.
        column.set_sorter(Some(&gtk::MultiSorter::new()));
        list.append_column(&column);
        if show_git && field == SortField::Name {
            let badges =
                crate::listing::factory(|entry| crate::project_row::badge(entry.git).upcast());
            list.append_column(&gtk::ColumnViewColumn::new(Some("GIT"), Some(badges)));
        }
        if field == sort.field {
            let direction = if sort.descending {
                gtk::SortType::Descending
            } else {
                gtk::SortType::Ascending
            };
            list.sort_by_column(Some(&column), direction);
        }
    }
    let sorter = list
        .sorter()
        .and_downcast::<gtk::ColumnViewSorter>()
        .ok_or("missing column sorter")?;
    sorter.connect_changed(move |sorter, _| {
        if let Some(id) = sorter.primary_sort_column().and_then(|col| col.id()) {
            on_sort(&id);
        }
    });
    Ok(list)
}
