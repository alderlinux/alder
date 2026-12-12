use std::collections::BTreeSet;

use crate::{Chip, Label, Lead, Meter, Permille, RowId, Text, Tint, ViewError};

/// How loud a figure is (`.c.lo` and `.c.hi` in Monitor's rows): quiet when it is nothing worth
/// reading, strong when it is the reason the row is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// Dimmed.
    Low,
    /// The usual weight.
    Normal,
    /// Stronger.
    High,
}

/// One column's value in a row: the figure, a line under it, and an optional thin meter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Figure {
    /// The value ("412 MB"). The caller formats it.
    pub text: Text,
    /// A second line ("of 8 GB").
    pub sub: Option<Text>,
    /// How loud.
    pub level: Level,
    /// The meter under it.
    pub meter: Option<Meter>,
}

/// One segment of a [`SegmentedMeter`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    /// This segment's share of the whole bar.
    pub share: Permille,
    /// Its colour.
    pub tint: Tint,
}

/// The memory card's bar: segments laid end to end, the rest left as the trough.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SegmentedMeter {
    /// The segments, left to right. Their shares must not add to more than 1000.
    pub segments: Vec<Segment>,
    /// What it measures, with the values ("Memory: 4.1 GB apps, 2 GB cache, 1.9 GB free"). Required.
    pub label: Label,
}

impl SegmentedMeter {
    /// Refuses segments that add to more than the whole bar with [`ViewError::OutOfRange`].
    pub fn new(segments: Vec<Segment>, label: Label) -> Result<Self, ViewError> {
        let total: u32 = segments.iter().map(|s| u32::from(s.share.get())).sum();
        if total > 1000 {
            return Err(ViewError::OutOfRange);
        }
        Ok(Self { segments, label })
    }
}

/// A row of a usage list: what it is, and a figure for each column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UsageRow {
    /// Identifies the row in the app's model (a process, an app, a grove).
    pub id: RowId,
    /// The icon or monogram before the title.
    pub lead: Lead,
    /// The name.
    pub title: Text,
    /// A chip after the title (the grove a process runs in).
    pub chip: Option<Chip>,
    /// The line under the title.
    pub detail: Option<Text>,
    /// One figure per column of the table, in column order.
    pub figures: Vec<Figure>,
    /// The row's name for assistive technology ("Firefox, 412 MB memory, 3 percent processor"). Required.
    pub label: Label,
}

/// A column header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Column {
    /// The header ("Memory"); shown in small capitals.
    pub title: Text,
    /// Whether pressing it asks for a sort.
    pub sortable: bool,
    /// The header button's name ("Sort by memory"). Required.
    pub label: Label,
}

/// The column the rows are in order of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sort {
    /// Index into [`Table::columns`].
    pub column: usize,
    /// Largest first.
    pub descending: bool,
}

/// A top-level row and the rows under it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableRow {
    /// The row.
    pub row: UsageRow,
    /// Its child rows (an app's processes).
    pub children: Vec<UsageRow>,
    /// Whether the children are showing.
    pub expanded: bool,
}

/// A table of usage rows. The app puts the rows in order and says which are open; the widget
/// reports presses and decides nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    /// The table's name ("Processes"). Required.
    pub label: Label,
    /// The headers.
    pub columns: Vec<Column>,
    /// The rows, in the order to show them.
    pub rows: Vec<TableRow>,
    /// What they are in order of, for the header's arrow.
    pub sort: Option<Sort>,
    /// The row the app has selected, drawn in the accent. The app owns which; the widget owns how it looks.
    pub selected: Option<RowId>,
}

impl Table {
    /// Refuses a repeated row id with [`ViewError::DuplicateRow`], a row whose figures are not one
    /// per column with [`ViewError::ColumnMismatch`], and a sort on a column that is not there
    /// with [`ViewError::UnknownSelection`].
    pub fn new(
        label: Label,
        columns: Vec<Column>,
        rows: Vec<TableRow>,
        sort: Option<Sort>,
    ) -> Result<Self, ViewError> {
        let mut seen = BTreeSet::new();
        for row in rows
            .iter()
            .flat_map(|r| std::iter::once(&r.row).chain(r.children.iter()))
        {
            if !seen.insert(&row.id) {
                return Err(ViewError::DuplicateRow);
            }
            if row.figures.len() != columns.len() {
                return Err(ViewError::ColumnMismatch);
            }
        }
        if sort.is_some_and(|s| s.column >= columns.len()) {
            return Err(ViewError::UnknownSelection);
        }
        Ok(Self {
            label,
            columns,
            rows,
            sort,
            selected: None,
        })
    }

    /// Selects a row, top-level or child. Refuses an id that is not a row with
    /// [`ViewError::UnknownSelection`].
    pub fn with_selected(mut self, id: RowId) -> Result<Self, ViewError> {
        let known = self
            .rows
            .iter()
            .flat_map(|r| std::iter::once(&r.row).chain(r.children.iter()))
            .any(|r| r.id == id);
        if !known {
            return Err(ViewError::UnknownSelection);
        }
        self.selected = Some(id);
        Ok(self)
    }
}
