//! Drag and drop inside one Files window (#402): drag the selection onto a folder to move it,
//! with Ctrl held to copy it. The payload is the dragged paths, one per line, and never leaves
//! the process. A drop is a request like any other, so it meets the same conflict question.
use std::rc::Rc;

use alder_fileops::Path;
use alder_files_model::{EntryKey, EntryView};
use libadwaita::{
    gtk::{self, gdk, glib},
    prelude::*,
};

type Dragged = Rc<dyn Fn(&EntryKey) -> Vec<Path>>;
type Dropped = Rc<dyn Fn(Vec<Path>, &EntryKey, bool)>;

/// What the window offers the tiles.
#[derive(Clone)]
pub struct Hooks {
    /// The paths a drag that starts on this entry carries: the whole selection if the entry is
    /// part of it, else the entry alone.
    pub dragged: Dragged,
    /// The folder a drop on this entry lands in, the paths and whether to copy.
    pub dropped: Dropped,
}

/// Makes `widget` draggable, and a drop target too when the entry is a folder.
pub fn bind(widget: &impl IsA<gtk::Widget>, entry: &EntryView, hooks: Option<&Hooks>) {
    let Some(hooks) = hooks.cloned() else { return };
    let key = entry.key.clone();
    let source = gtk::DragSource::new();
    source.set_actions(gdk::DragAction::MOVE | gdk::DragAction::COPY);
    let (dragged, from) = (hooks.dragged.clone(), key.clone());
    source.connect_prepare(move |_, _, _| {
        let lines = dragged(&from)
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n");
        (!lines.is_empty()).then(|| gdk::ContentProvider::for_value(&lines.to_value()))
    });
    widget.add_controller(source);
    if entry.kind != alder_fileops::EntryKind::Folder {
        return;
    }
    let target = gtk::DropTarget::new(
        glib::types::Type::STRING,
        gdk::DragAction::MOVE | gdk::DragAction::COPY,
    );
    target.connect_drop(move |target, value, _, _| {
        let Ok(text) = value.get::<String>() else {
            return false;
        };
        let paths: Vec<Path> = text.lines().filter_map(|l| Path::parse(l).ok()).collect();
        let copy = target
            .current_drop()
            .and_then(|d| d.drag())
            .is_some_and(|d| d.selected_action() == gdk::DragAction::COPY);
        if paths.is_empty() {
            return false;
        }
        (hooks.dropped)(paths, &key, copy);
        true
    });
    widget.add_controller(target);
}
