//! Navigation shared by keys, places and the path bar. Command availability comes from
//! the current browser, never from whether a particular button happened to be drawn.
use std::collections::BTreeMap;

use alder_command::{Chord, Command, CommandError, CommandId, CommandTable, Context, Keymap};
use alder_fileops::{DeviceId, Name, Path};
use alder_view::{
    Action, ActionId, Crumb, Header, HeaderForm, IconName, Label, RowId, Sidebar, Text, Tool,
    Trailing, ViewError,
};

use crate::jobs::Make;
use crate::{BrowserView, Event, Places, Sort, SortField, State, ViewMode};

/// The id of the Trash's row in the sidebar.
pub const TRASH_ROW: &str = "trash";

/// The number of columns in the Home grid in `15-files-home`.
pub const COLUMNS: u16 = 6;

/// How many whole grid columns fit inside `available_width` logical pixels without clipping the
/// last column. Always at least `1` and at most `max_columns.max(1)`.
#[must_use]
pub fn grid_columns(
    available_width: i32,
    column_width: i32,
    horizontal_padding: i32,
    max_columns: u16,
) -> u16 {
    let cap = max_columns.max(1);
    if column_width <= 0 {
        return 1;
    }
    let inner = available_width.saturating_sub(horizontal_padding.max(0));
    if inner <= 0 {
        return 1;
    }
    let fit = u16::try_from(inner / column_width).unwrap_or(cap);
    fit.clamp(1, cap)
}

/// The command that bookmarks the folder in view, or takes its bookmark away.
pub const BOOKMARK_TOGGLE: &str = "bookmark.toggle";

/// The frame, with the last sidebar section pinned below the scrolling places.
pub struct Controls {
    /// Header actions, including the navigation buttons and the clickable path.
    pub header: Header,
    /// Scrollable sections with the original selection.
    pub places: Sidebar,
    /// The Trash section.
    pub foot: Sidebar,
    /// Every available shortcut, checked for ambiguity.
    pub keys: Keymap,
    app: Context,
    listing: Context,
    targets: BTreeMap<CommandId, Path>,
}

fn paths(places: &Places) -> Result<BTreeMap<CommandId, Path>, CommandError> {
    let mut paths = BTreeMap::new();
    if let Some(home) = &places.home {
        paths.insert(CommandId::new("place.home")?, home.clone());
        for folder in ["Projects", "Downloads", "Pictures"] {
            let name = Name::new(folder)
                .map_err(|e| CommandError::Shape(format!("invalid place: {e}")))?;
            paths.insert(
                CommandId::new(format!("place.{}", folder.to_ascii_lowercase()))?,
                home.join(&name),
            );
        }
    }
    for g in places.groves.iter().flatten() {
        paths.insert(
            CommandId::new(format!("place.g-{}", g.info.name))?,
            g.home.clone(),
        );
    }
    for (index, b) in places.bookmarks.iter().enumerate() {
        paths.insert(CommandId::new(format!("place.bm-{index}"))?, b.path.clone());
    }
    for v in &places.volumes {
        paths.insert(
            CommandId::new(format!("place.volume-{}", v.id.get()))?,
            v.mount.clone(),
        );
    }
    // The computer's own row does not lead to the mount point of its volume.
    if let Some((v, target)) = places.computer() {
        paths.insert(
            CommandId::new(format!("place.volume-{}", v.id.get()))?,
            target,
        );
    }
    Ok(paths)
}

fn path_bar(view: &BrowserView) -> Result<(Vec<Path>, HeaderForm), ViewError> {
    let segments = view.location.segments();
    let ancestors = std::iter::successors(Some(view.path.clone()), Path::parent);
    // System has no realm prefix. Keep the absolute path including its root.
    let mut paths: Vec<_> = if segments.is_empty() {
        ancestors.collect()
    } else {
        ancestors.take(segments.len()).collect()
    };
    paths.reverse();
    let mut crumbs = Vec::new();
    for (index, path) in paths.iter().enumerate() {
        let name = segments
            .get(index)
            .map_or_else(|| path.name().map_or("/", Name::as_str), String::as_str);
        let icon = if index == 0
            && matches!(view.location, groves_core::location::Location::Home { .. })
        {
            Some(IconName::new("house")?)
        } else {
            None
        };
        crumbs.push(Crumb {
            icon,
            text: Text::new(name),
            label: Label::new(format!("Go to {name}"))?,
        });
    }
    Ok((paths, HeaderForm::Path(crumbs)))
}

impl Controls {
    /// Build the controls for this listing. Features outside folder navigation are
    /// drawn disabled, not wired to commands that claim to do work.
    ///
    /// # Errors
    /// Refuses malformed view names, selections or ambiguous commands.
    pub fn new(state: &State, view: &BrowserView) -> Result<Self, CommandError> {
        let app = Context::new("app")?;
        let single_column = matches!(
            view.presentation,
            crate::Presentation::List | crate::Presentation::NarrowRows
        );
        let listing = Context::new(if single_column { "list" } else { "grid" })?;
        let mut commands = Vec::new();
        for (id, name, key) in [
            ("left", "Select left", "Left"),
            ("right", "Select right", "Right"),
            ("above", "Select above", "Up"),
            ("below", "Select below", "Down"),
            ("open", "Open selection", "Enter"),
            ("tab.folder", "Open folder in new tab", "Ctrl+Enter"),
        ] {
            if single_column && matches!(id, "left" | "right") {
                continue;
            }
            commands.push(
                Command::new(CommandId::new(id)?, name, listing.clone())?
                    .with_chord(Chord::parse(key)?),
            );
        }
        // File operations (#402). Whether they apply depends on the selection, which changes
        // without the controls being rebuilt, so `intent` asks the live selection and these
        // are always listed.
        for (id, title, key) in [
            ("copy", "Copy", "Ctrl+C"),
            ("cut", "Cut", "Ctrl+X"),
            ("paste", "Paste", "Ctrl+V"),
            ("rename", "Rename", "F2"),
            ("trash", "Move to Trash", "Delete"),
            ("delete", "Delete permanently", "Shift+Delete"),
        ] {
            // Paste works in an empty folder too, where nothing in the listing can have focus.
            let context = if id == "paste" { &app } else { &listing };
            commands.push(
                Command::new(CommandId::new(id)?, title, context.clone())?
                    .with_chord(Chord::parse(key)?),
            );
        }
        // New folder and New document (#789): on offer unless this folder refused a write.
        for (make, key) in [(Make::Folder, Some("Ctrl+Shift+N")), (Make::Document, None)] {
            let mut command =
                Command::new(CommandId::new(make.command())?, make.title(), app.clone())?;
            if let Some(key) = key {
                command = command.with_chord(Chord::parse(key)?);
            }
            commands.push(if state.can_make_here() {
                command
            } else {
                command.disabled()
            });
        }
        // Bookmark this folder, or remove its bookmark (Ctrl+D, as GNOME Files has it). The window
        // does it: the file is GTK's, not the model's.
        commands.push(
            Command::new(
                CommandId::new(BOOKMARK_TOGGLE)?,
                "Add to Bookmarks",
                app.clone(),
            )?
            .with_chord(Chord::parse("Ctrl+D")?),
        );
        if single_column {
            let sort_ctx = if view.presentation == crate::Presentation::NarrowRows {
                app.clone()
            } else {
                listing.clone()
            };
            for (id, title) in [
                ("sort.name", "Sort by name"),
                ("sort.size", "Sort by size"),
                ("sort.modified", "Sort by modification time"),
            ] {
                commands.push(Command::new(CommandId::new(id)?, title, sort_ctx.clone())?);
            }
        }
        for (id, title, chord) in [
            ("tab.close", "Close tab", "Ctrl+W"),
            ("tab.next", "Next tab", "Ctrl+PageDown"),
            ("tab.previous", "Previous tab", "Ctrl+PageUp"),
        ] {
            commands.push(
                Command::new(CommandId::new(id)?, title, app.clone())?
                    .with_chord(Chord::parse(chord)?),
            );
        }
        let up = Command::new(CommandId::new("up")?, "Parent folder", app.clone())?
            .with_chord(Chord::parse("Backspace")?);
        commands.push(if view.can_go_up { up } else { up.disabled() });
        let mut tool = |id: &str,
                        name: &str,
                        icon: &str,
                        key: Option<&str>,
                        enabled,
                        active|
         -> Result<Tool, CommandError> {
            let mut command = Command::new(CommandId::new(id)?, name, app.clone())?;
            if let Some(key) = key {
                command = command.with_chord(Chord::parse(key)?);
            }
            commands.push(if enabled { command } else { command.disabled() });
            let mut action = Action::new(ActionId::new(id)?, Text::new(name), Label::new(name)?)
                .with_icon(IconName::new(icon)?);
            action.enabled = enabled;
            Ok(Tool { action, active })
        };
        let (crumbs, form) = path_bar(view)?;
        let new_tab = tool("tab.new", "New tab", "plus", Some("Ctrl+T"), true, false)?;
        let mut header = Header {
            form,
            leading: vec![
                tool(
                    "back",
                    "Back",
                    "chevron-left",
                    Some("Alt+Left"),
                    view.can_go_back,
                    false,
                )?,
                tool(
                    "forward",
                    "Forward",
                    "chevron-right",
                    Some("Alt+Right"),
                    view.can_go_forward,
                    false,
                )?,
            ],
            trailing: vec![
                tool("search", "Search", "search", None, false, false)?,
                tool(
                    "grid",
                    "Grid view",
                    "layout-grid",
                    None,
                    true,
                    view.mode == ViewMode::Grid,
                )?,
                tool(
                    "list",
                    "List view",
                    "list",
                    None,
                    true,
                    view.mode == ViewMode::List,
                )?,
                tool("details", "Details pane", "panel-right", None, false, false)?,
                tool("menu", "Main menu", "menu", None, false, false)?,
            ],
        };
        if view.tabs.len() == 1 {
            header.trailing.insert(0, new_tab);
        }
        let mut targets = paths(&state.places)?;
        for (index, path) in crumbs.into_iter().enumerate() {
            let id = CommandId::new(format!("path.{index}"))?;
            commands.push(Command::new(
                id.clone(),
                format!("Go to {path}"),
                app.clone(),
            )?);
            targets.insert(id, path);
        }
        let mut sections = view.sidebar.sections().to_vec();
        for row in sections.iter_mut().flat_map(|s| &mut s.rows) {
            let id = CommandId::new(format!("place.{}", row.id.as_str()))?;
            // The Trash is a page of its own, not a folder: the window opens it (#785).
            // A device row is dimmed by its own state.
            let device = row.id.as_str().starts_with(crate::devices::ROW);
            if !device {
                row.enabled = targets.contains_key(&id) || row.id.as_str() == TRASH_ROW;
            }
            let command = Command::new(id, row.title.as_str(), app.clone())?;
            commands.push(if row.enabled {
                command
            } else {
                command.disabled()
            });
            if let Trailing::Action(action) = &mut row.trailing {
                // Only a device of the Devices port can be ejected from here.
                action.enabled = device;
                let command = Command::new(
                    CommandId::new(action.id.as_str())?,
                    action.label.as_str(),
                    app.clone(),
                )?;
                commands.push(if device { command } else { command.disabled() });
            }
        }
        let trash = sections.pop().ok_or(ViewError::UnknownSelection)?;
        let foot = Sidebar::new(Label::new("Trash")?, None, vec![trash], None)?;
        let places = Sidebar::new(
            view.sidebar.label().clone(),
            view.sidebar.brand().cloned(),
            sections,
            view.sidebar.selected().cloned(),
        )?;
        let keys = Keymap::new(CommandTable::new("dev.alderlinux.Files", commands)?, [])?;
        Ok(Self {
            header,
            places,
            foot,
            keys,
            app,
            listing,
            targets,
        })
    }

    /// Resolve listing keys only when the listing has focus; Tab and buttons keep GTK semantics.
    pub fn resolve(&self, chord: &Chord, in_listing: bool) -> Option<&CommandId> {
        if in_listing {
            self.keys
                .resolve(&[self.listing.clone(), self.app.clone()], chord)
        } else {
            self.keys.resolve(std::slice::from_ref(&self.app), chord)
        }
    }

    /// Whether this sidebar row opens the Trash page rather than a folder.
    pub fn is_trash(id: &RowId) -> bool {
        id.as_str() == TRASH_ROW
    }

    /// The same frame while the Trash page is showing: the path is "Trash", the Trash row is the
    /// selected place and no folder is.
    ///
    /// # Errors
    /// Only a malformed label, which the fixed text here never has.
    pub fn showing_trash(mut self) -> Result<Self, ViewError> {
        self.header.form = HeaderForm::Path(vec![Crumb {
            icon: Some(IconName::new("trash-2")?),
            text: Text::new("Trash"),
            label: Label::new("Trash")?,
        }]);
        // The Trash is one list: the mode switch does not apply, and the list is what is drawn.
        for tool in &mut self.header.trailing {
            match tool.action.id.as_str() {
                "grid" | "list" => {
                    tool.active = tool.action.id.as_str() == "list";
                    tool.action.enabled = false;
                }
                _ => (),
            }
        }
        let row = RowId::new(TRASH_ROW)?;
        self.places = Sidebar::new(
            self.places.label().clone(),
            self.places.brand().cloned(),
            self.places.sections().to_vec(),
            None,
        )?;
        self.foot = Sidebar::new(
            self.foot.label().clone(),
            None,
            self.foot.sections().to_vec(),
            Some(row),
        )?;
        Ok(self)
    }

    /// A sidebar button's location, if it has one in this browser.
    pub fn place(&self, id: &RowId) -> Option<Event> {
        if let Some(device) = id.as_str().strip_prefix(crate::devices::ROW) {
            return device
                .parse()
                .ok()
                .map(|n| Event::DeviceClicked(DeviceId::new(n)));
        }
        let command = CommandId::new(format!("place.{}", id.as_str())).ok()?;
        self.targets.get(&command).cloned().map(Event::GoTo)
    }

    /// The device a row's eject button (or its command) asks to eject.
    pub fn eject(&self, action: &ActionId) -> Option<DeviceId> {
        let command = CommandId::new(action.as_str()).ok()?;
        if !self.keys.table().get(&command)?.enabled() {
            return None;
        }
        let device = action.as_str().strip_prefix(crate::devices::EJECT)?;
        device.parse().ok().map(DeviceId::new)
    }

    /// A step in the header's path.
    pub fn crumb(&self, index: usize) -> Option<Event> {
        let command = CommandId::new(format!("path.{index}")).ok()?;
        self.targets.get(&command).cloned().map(Event::GoTo)
    }

    /// The file operation a command asks for, on the live selection. `None` if it is not one, or
    /// is disabled (nothing selected; Rename with several).
    pub fn intent(&self, state: &State, id: &CommandId) -> Option<crate::jobs::Intent> {
        use crate::jobs::Intent;
        if !self.keys.table().get(id)?.enabled() {
            return None;
        }
        let here = state.current()?;
        let paths = || -> Vec<Path> {
            state
                .selection()
                .iter()
                .map(|key| here.join(&key.name))
                .collect()
        };
        let selected = paths();
        match id.as_str() {
            "paste" => Some(Intent::Paste),
            other if Make::of_command(other).is_some() => Make::of_command(other).map(Intent::New),
            _ if selected.is_empty() => None,
            "copy" => Some(Intent::Copy(selected)),
            "cut" => Some(Intent::Cut(selected)),
            "rename" => match selected.as_slice() {
                [one] => Some(Intent::Rename(one.clone())),
                _ => None,
            },
            "trash" => Some(Intent::Trash(selected)),
            "delete" => Some(Intent::Delete(selected)),
            _ => None,
        }
    }

    /// Resolve the action against the live selection, not a position captured at bind time.
    pub fn event(&self, state: &State, id: &CommandId) -> Option<Event> {
        self.event_in_columns(state, id, COLUMNS)
    }

    /// Resolve the action against the live selection using the grid's current column count
    /// (which shrinks from [`COLUMNS`] down to `1` in narrower windows).
    pub fn event_in_columns(
        &self,
        state: &State,
        id: &CommandId,
        grid_columns: u16,
    ) -> Option<Event> {
        if !self.keys.table().get(id)?.enabled() {
            return None;
        }
        let current = state.selection().first();
        let sort_by = |field| {
            Event::SortChanged(Sort {
                field,
                descending: state.tab.sort.field == field && !state.tab.sort.descending,
                ..state.tab.sort
            })
        };
        match id.as_str() {
            "tab.new" => Some(Event::NewTab(
                state.places.home.as_ref().or(state.current())?.clone(),
            )),
            "tab.close" => Some(Event::CloseTab(state.active_tab())),
            "tab.next" => state.neighbour(true).map(Event::FocusTab),
            "tab.previous" => state.neighbour(false).map(Event::FocusTab),
            "tab.folder" => {
                let key = current?;
                let item = state.entries().get(state.position(key)?)?;
                let folder = state.current()?.join(&key.name);
                (item.entry.kind == crate::EntryKind::Folder).then_some(Event::NewTab(folder))
            }
            "back" => Some(Event::Back),
            "forward" => Some(Event::Forward),
            "up" => Some(Event::Up),
            "grid" => Some(Event::ViewChanged(ViewMode::Grid)),
            "list" => Some(Event::ViewChanged(ViewMode::List)),
            "sort.name" => Some(sort_by(SortField::Name)),
            "sort.size" => Some(sort_by(SortField::Size)),
            "sort.modified" => Some(sort_by(SortField::Modified)),
            "open" => Some(Event::Activate(current?.clone())),
            direction @ ("left" | "right" | "above" | "below") => {
                let entries = state.entries();
                let pos = current.and_then(|key| state.position(key));
                let columns = usize::from(state.presentation().columns(grid_columns));
                let next = match (pos, direction) {
                    (None, _) => 0,
                    (Some(i), "left") => i.checked_sub(1)?,
                    (Some(i), "right") => i.checked_add(1)?,
                    (Some(i), "above") => i.checked_sub(columns)?,
                    (Some(i), _) => i.checked_add(columns)?,
                };
                Some(Event::Select(vec![entries.get(next)?.key()]))
            }
            _ => self.targets.get(id).cloned().map(Event::GoTo),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_columns_shows_whole_columns_from_narrowest_width_up() {
        // Matches token metrics: tile_min 112 + child_pad_h 16 = 128, grid_pad_h = 40.
        let col = 128;
        let pad = 40;
        // Narrowest widths never produce 0 columns.
        assert_eq!(grid_columns(0, col, pad, COLUMNS), 1);
        assert_eq!(grid_columns(100, col, pad, COLUMNS), 1);
        assert_eq!(grid_columns(167, col, pad, COLUMNS), 1);
        assert_eq!(grid_columns(168, col, pad, COLUMNS), 1);
        // ~600px window (~372px content pane): 2 whole columns (40 + 2*128 = 296 <= 372).
        assert_eq!(grid_columns(372, col, pad, COLUMNS), 2);
        // ~800px window (~572px content pane): 4 whole columns (40 + 4*128 = 552 <= 572).
        assert_eq!(grid_columns(572, col, pad, COLUMNS), 4);
        // Default 1236px window (1008px content pane): capped at COLUMNS (6).
        assert_eq!(grid_columns(1008, col, pad, COLUMNS), COLUMNS);
        // Wide monitor stays capped at COLUMNS.
        assert_eq!(grid_columns(2400, col, pad, COLUMNS), COLUMNS);
        // For every width wide enough for at least one column, the returned columns fit without
        // clipping.
        for width in (pad + col)..=2000 {
            let cols = grid_columns(width, col, pad, COLUMNS);
            assert!((1..=COLUMNS).contains(&cols));
            assert!(
                pad + i32::from(cols) * col <= width,
                "width={width} cols={cols} overflowed"
            );
        }
    }

    #[test]
    fn event_in_columns_moves_vertically_by_the_visible_column_count()
    -> Result<(), Box<dyn std::error::Error>> {
        let (state, _) = crate::fixtures::home()?;
        let crate::WindowView::Browser(view) = crate::view(&state)? else {
            return Err("expected browser view".into());
        };
        let controls = Controls::new(&state, &view)?;
        let first = state.entries()[0].key();
        let state = crate::step(state, Event::Select(vec![first])).0;
        let below = CommandId::new("below")?;
        let next = controls.event_in_columns(&state, &below, 4);
        assert_eq!(next, Some(Event::Select(vec![state.entries()[4].key()])));
        Ok(())
    }
}
