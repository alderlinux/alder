//! Column headers choose the sort. The model, not a GTK sort model, orders the entries.
use alder_fileops::EntryKind;
use alder_files_model::{
    EntryView, Sort, SortField,
    project::{Change, Mark},
};
use libadwaita::{gtk, prelude::*};

fn name(entry: &EntryView, size: i32) -> gtk::Widget {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    if entry.kind == EntryKind::Folder {
        let icon = crate::grid::art(entry, size, false);
        icon.set_valign(gtk::Align::Center);
        row.append(&icon);
    } else {
        row.append(&crate::file_art::row(entry.key.name.as_str()));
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

fn find_label(widget: &gtk::Widget) -> Option<gtk::Label> {
    if let Some(label) = widget.downcast_ref::<gtk::Label>() {
        return Some(label.clone());
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(found) = find_label(&current) {
            return Some(found);
        }
        child = current.next_sibling();
    }
    None
}

/// Aligns GTK `ColumnView` column header titles with their cell columns (`0.0` left, `0.5` centre,
/// `1.0` right) so numeric and badge columns line up cleanly under their headings.
pub fn align_column_headers(list: &gtk::ColumnView, alignments: &[f32]) {
    let Some(header) = list.first_child() else {
        return;
    };
    let titles = std::iter::successors(header.first_child(), |w| w.next_sibling());
    for (title, &align) in titles.zip(alignments) {
        if let Some(label) = find_label(&title) {
            label.set_xalign(align);
        }
    }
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
    let mut alignments = Vec::with_capacity(4);
    for (field, id, title, align, factory) in [
        (
            SortField::Name,
            "sort.name",
            "NAME",
            0.0,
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
            1.0,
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
            1.0,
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
        alignments.push(align);
        if show_git && field == SortField::Name {
            let badges = crate::listing::factory(|entry| {
                let badge = crate::project_row::badge(entry.git);
                badge.add_css_class("files-git-cell");
                badge.upcast()
            });
            list.append_column(&gtk::ColumnViewColumn::new(Some("GIT"), Some(badges)));
            alignments.push(0.5);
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
    align_column_headers(&list, &alignments);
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
