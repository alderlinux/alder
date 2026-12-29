//! Shared binding for grid, list, and narrow two-line presentations of a single listing.
use alder_files_model::{EntryView, Presentation, ScrollAnchor, State, controls::COLUMNS};
use libadwaita::{gio, glib, gtk, prelude::*};

pub fn selection(entries: &[EntryView]) -> gtk::SingleSelection {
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
    selection
}

pub fn factory(make: impl Fn(&EntryView) -> gtk::Widget + 'static) -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_bind(move |_, obj| {
        let Some(item) = obj.downcast_ref::<gtk::ListItem>() else {
            tracing::error!("unexpected list item");
            return;
        };
        let Some(value) = item.item().and_downcast::<glib::BoxedAnyObject>() else {
            tracing::error!("missing listing entry");
            return;
        };
        match value.try_borrow::<EntryView>() {
            Ok(entry) => item.set_child(Some(&make(&entry))),
            Err(error) => tracing::error!(%error, "cannot bind listing entry"),
        }
    });
    factory
}

#[derive(Clone)]
pub enum Listing {
    Grid(gtk::GridView),
    List(gtk::ColumnView),
    Narrow(gtk::ListView),
}

impl Listing {
    pub fn widget(&self) -> &gtk::Widget {
        match self {
            Self::Grid(grid) => grid.upcast_ref(),
            Self::List(list) => list.upcast_ref(),
            Self::Narrow(list) => list.upcast_ref(),
        }
    }

    pub fn focused(&self) -> bool {
        match self {
            Self::Grid(grid) => grid.has_focus() || grid.focus_child().is_some(),
            // Do not steal Enter from a column header.
            Self::List(list) => list
                .focus_child()
                .is_some_and(|child| child.is::<gtk::ListView>()),
            Self::Narrow(list) => list.has_focus() || list.focus_child().is_some(),
        }
    }

    pub fn focus_item(&self, pos: u32) {
        match self {
            Self::Grid(grid) => grid.scroll_to(pos, gtk::ListScrollFlags::FOCUS, None),
            Self::List(list) => list.scroll_to(pos, None, gtk::ListScrollFlags::FOCUS, None),
            Self::Narrow(list) => list.scroll_to(pos, gtk::ListScrollFlags::FOCUS, None),
        }
    }

    pub fn columns(&self, layout: crate::style::GridLayout) -> u16 {
        match self {
            Self::Grid(grid) => crate::grid::columns_for_width(grid.width(), layout),
            Self::List(_) | Self::Narrow(_) => 1,
        }
    }
}

// Both presentations use uniform rows. Keep the first visible item and the
// fraction of that row above the viewport, not the selection or a pixel offset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    first: f64,
    fraction: f64,
}

impl Anchor {
    pub fn remember(self, state: &State) -> Option<ScrollAnchor> {
        Some(ScrollAnchor {
            entry: state.entries().get(self.first as usize)?.key(),
            fraction: alder_view::Permille::new(
                (self.fraction * f64::from(alder_view::Permille::FULL.get())).round() as u16,
            )
            .ok()?,
        })
    }

    pub fn resume(state: &State) -> Option<Self> {
        let anchor = state.scroll_anchor()?;
        Some(Self {
            first: f64::from(u32::try_from(state.position(&anchor.entry)?).ok()?),
            fraction: f64::from(anchor.fraction.get())
                / f64::from(alder_view::Permille::FULL.get()),
        })
    }
}

#[derive(Clone, Copy)]
pub struct Rows {
    count: u32,
    columns: u32,
}

impl Rows {
    pub fn new(presentation: Presentation, items: u32) -> Self {
        let columns = match presentation {
            Presentation::List | Presentation::NarrowRows => 1,
            Presentation::Grid => u32::from(COLUMNS),
        };
        Self {
            count: items.div_ceil(columns),
            columns,
        }
    }

    fn offset(self, anchor: Anchor, height: f64, page: f64) -> f64 {
        let row = (anchor.first / f64::from(self.columns)).floor() + anchor.fraction;
        (row * height / f64::from(self.count.max(1))).min((height - page).max(0.0))
    }

    fn capture(
        self,
        value: f64,
        height: f64,
        page: f64,
        previous: Option<Anchor>,
    ) -> Option<Anchor> {
        // A list item can land mid-grid-row or be clamped at the end. Preserve
        // the exact original position on a round trip if the user hasn't moved.
        if page <= 0.0 {
            return previous;
        }
        if let Some(anchor) = previous
            && (self.offset(anchor, height, page) - value).abs() <= 0.5
        {
            return Some(anchor);
        }
        if height <= page || self.count == 0 {
            return None;
        }
        let row = value * f64::from(self.count) / height;
        Some(Anchor {
            first: row.floor() * f64::from(self.columns),
            fraction: row.fract(),
        })
    }

    pub fn anchor(self, adj: &gtk::Adjustment, previous: Option<Anchor>) -> Option<Anchor> {
        self.capture(adj.value(), adj.upper(), adj.page_size(), previous)
    }

    pub fn restore(self, scroll: &gtk::ScrolledWindow, anchor: Anchor) {
        // GTK knows the new row height only after allocating the new view.
        scroll.add_tick_callback(move |scroll, _| {
            let adj = scroll.vadjustment();
            if adj.page_size() <= 0.0 {
                return glib::ControlFlow::Continue;
            }
            adj.set_value(self.offset(anchor, adj.upper(), adj.page_size()));
            glib::ControlFlow::Break
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_partial_list_row_round_trips_even_in_the_middle_of_a_grid_row() -> Result<(), &'static str>
    {
        let list = Rows::new(Presentation::List, 1_206);
        let grid = Rows::new(Presentation::Grid, 1_206);
        // The first visible item, 607, is the second tile in row 101.
        let anchor = list
            .capture(6_075.0, 12_060.0, 200.0, None)
            .ok_or("no anchor")?;
        assert_eq!(
            anchor,
            Anchor {
                first: 607.0,
                fraction: 0.5
            }
        );
        let top = grid.offset(anchor, 6_030.0, 200.0);
        assert_eq!(top, 3_045.0);
        let back = grid
            .capture(top, 6_030.0, 200.0, Some(anchor))
            .ok_or("no return anchor")?;
        assert_eq!(list.offset(back, 12_060.0, 200.0), 6_075.0);
        let moved = grid
            .capture(top + 30.0, 6_030.0, 200.0, Some(anchor))
            .ok_or("no new anchor")?;
        assert_eq!(list.offset(moved, 12_060.0, 200.0), 6_125.0);
        Ok(())
    }

    #[test]
    fn a_short_or_clamped_grid_keeps_the_prior_list_position() -> Result<(), &'static str> {
        let list = Rows::new(Presentation::List, 14);
        let grid = Rows::new(Presentation::Grid, 14);
        let anchor = list.capture(100.0, 140.0, 40.0, None).ok_or("no anchor")?;
        assert_eq!(grid.offset(anchor, 90.0, 80.0), 10.0);
        assert_eq!(grid.capture(10.0, 90.0, 80.0, Some(anchor)), Some(anchor));
        assert_eq!(grid.offset(anchor, 90.0, 100.0), 0.0);
        assert_eq!(grid.capture(0.0, 100.0, 100.0, Some(anchor)), Some(anchor));
        assert_eq!(grid.capture(0.0, 100.0, 100.0, None), None);
        assert_eq!(
            Rows::new(Presentation::List, 0).capture(0.0, 0.0, 0.0, None),
            None
        );
        // Narrow rows share single-column scroll anchor round-tripping with Grid.
        let narrow = Rows::new(Presentation::NarrowRows, 1_206);
        let from_narrow = narrow
            .capture(6_075.0, 12_060.0, 200.0, None)
            .ok_or("no narrow anchor")?;
        let grid_wide = Rows::new(Presentation::Grid, 1_206);
        let wide_top = grid_wide.offset(from_narrow, 6_030.0, 200.0);
        let returned = grid_wide
            .capture(wide_top, 6_030.0, 200.0, Some(from_narrow))
            .ok_or("no return narrow anchor")?;
        assert_eq!(narrow.offset(returned, 12_060.0, 200.0), 6_075.0);
        Ok(())
    }
}
