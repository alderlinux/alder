use std::collections::BTreeSet;

use crate::{Action, AppIconName, Dye, IconName, Label, Monogram, RowId, Text, Tone, ViewError};

/// What stands before a row's title.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lead {
    /// Nothing.
    None,
    /// A symbolic icon.
    Icon(IconName),
    /// An application's icon, by the name of its icon.
    App(IconName),
    /// A grove's monogram tile.
    Grove(Monogram, Dye),
}

/// What stands after a row's title.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trailing {
    /// Nothing.
    None,
    /// A short text ("212 GB free").
    Text(Text),
    /// A count badge (downloads waiting, items in Trash).
    Count(u32),
    /// A status dot in a colour role (a grove's state).
    Dot(Tone),
    /// A spinner: something is happening to this row.
    Busy,
    /// A small button (eject).
    Action(Action),
}

/// One row of a sidebar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// Identifies the row within its sidebar.
    pub id: RowId,
    /// Before the title.
    pub lead: Lead,
    /// The title.
    pub title: Text,
    /// A second line, if the row has one.
    pub subtitle: Option<Text>,
    /// After the title.
    pub trailing: Trailing,
    /// The name assistive technology reads. Required.
    pub label: Label,
    /// A disabled row is drawn dimmed and cannot be selected.
    pub enabled: bool,
}

/// A group of rows under an optional small heading ("Groves", "Devices").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    /// The heading.
    pub heading: Option<Text>,
    /// The rows, top to bottom.
    pub rows: Vec<Row>,
}

/// The app's name and icon at the top of its sidebar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Brand {
    /// The app's own tile.
    pub app: AppIconName,
    /// The app's name.
    pub title: Text,
}

/// An app's navigation column.
///
/// Built through [`Sidebar::new`], which checks that row ids are unique and that the
/// selected row exists, so a drawn sidebar never highlights nothing by accident.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sidebar {
    label: Label,
    brand: Option<Brand>,
    sections: Vec<Section>,
    selected: Option<RowId>,
}

impl Sidebar {
    /// `label` names the navigation landmark ("Places"). Refuses a repeated row id with
    /// [`ViewError::DuplicateRow`] and a `selected` that is not a row with
    /// [`ViewError::UnknownSelection`]. `None` selects nothing (a search results page).
    pub fn new(
        label: Label,
        brand: Option<Brand>,
        sections: Vec<Section>,
        selected: Option<RowId>,
    ) -> Result<Self, ViewError> {
        let mut seen = BTreeSet::new();
        for row in sections.iter().flat_map(|s| s.rows.iter()) {
            if !seen.insert(&row.id) {
                return Err(ViewError::DuplicateRow);
            }
        }
        if selected.as_ref().is_some_and(|id| !seen.contains(id)) {
            return Err(ViewError::UnknownSelection);
        }
        Ok(Self {
            label,
            brand,
            sections,
            selected,
        })
    }

    /// The landmark's name.
    pub fn label(&self) -> &Label {
        &self.label
    }

    /// The app's name and icon, if shown.
    pub fn brand(&self) -> Option<&Brand> {
        self.brand.as_ref()
    }

    /// The sections, top to bottom.
    pub fn sections(&self) -> &[Section] {
        &self.sections
    }

    /// The selected row's id.
    pub fn selected(&self) -> Option<&RowId> {
        self.selected.as_ref()
    }
}
