//! The kit's widgets: each is a plain GTK widget built from an `alder-view` value by a function
//! `f(view)`. It keeps no state it cannot rebuild, decides nothing, and reaches the world through
//! nothing but the callbacks it is given. Colours, radii, sizes and gaps come from the generated
//! stylesheet (`alder-theme-bridges`); a widget names a CSS class, never a value.

mod button;
mod chart;
mod chips;
mod dialog;
mod frame;
mod header;
mod icons;
mod meter;
mod notice;
mod open;
mod palette;
mod sidebar;
mod tab_bar;
mod usage;

pub use button::{button, set_button};
pub use chart::{area, core_grid, sparkline, stacked_area};
pub use chips::{MonogramSize, chip, monogram, status_pill};
pub use dialog::{JobLine, JobsPopover, confirm, conflict, progress_ring, set_progress_ring};
pub use frame::{WindowAction, app_window};
pub use header::{header, header_with_tabs, window_buttons};
pub use icons::{app_icon, icon, register_dev_icons};
pub use meter::{meter, segmented_meter};
pub use notice::{banner, empty_state, toast, toast_for};
pub use open::{open_in, open_in_bar, project_open_in_bar};
pub use palette::{keycap, keycaps, palette};
pub use sidebar::{sidebar, sidebar_with_menu};
pub use tab_bar::{TabBarCallbacks, tab_bar};
pub use usage::usage_row;

use std::sync::OnceLock;

use alder_tokens::Tokens;
use alder_view::Label;
use gtk4 as gtk;
use gtk4::prelude::*;

/// Gives a widget the name assistive technology reads.
pub(crate) fn name(widget: &impl IsA<gtk::Accessible>, label: &Label) {
    widget.update_property(&[gtk::accessible::Property::Label(label.as_str())]);
}

/// A metric of the app frame from `tokens.json` (`app.*`), in whole logical pixels. The widgets
/// take every size and gap from here or from the stylesheet, never from a number of their own.
pub(crate) fn metric(name: &str) -> i32 {
    static TOKENS: OnceLock<Option<Tokens>> = OnceLock::new();
    let tokens = TOKENS.get_or_init(|| Tokens::load().ok());
    tokens
        .as_ref()
        .and_then(|t| t.app(name))
        .map_or(0, |v| v.round() as i32)
}

/// Like [`metric`], for a token that is not a whole number (a stroke width, an opacity).
pub(crate) fn metric_f(name: &str) -> f32 {
    static TOKENS: OnceLock<Option<Tokens>> = OnceLock::new();
    let tokens = TOKENS.get_or_init(|| Tokens::load().ok());
    tokens.as_ref().and_then(|t| t.app(name)).unwrap_or(0.0)
}
