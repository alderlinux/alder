//! The kit's vocabulary as plain data.
//!
//! Every Alder app draws a sidebar, rows, a grove chip, empty states, toasts, banners,
//! dialogs, meters and charts. This crate describes each of them as a value. An app's
//! model produces the value, a test fixture can hold it, and `alder-ui` draws it
//! without knowing any domain. Nothing here draws, reads the world, or names a toolkit.
//!
//! # Rules every type follows
//!
//! - **Colour is never a value.** A view names a role ([`Tone`]), a grove dye ([`Dye`]) or a
//!   chart series slot ([`SeriesSlot`]), and `alder-ui` looks the colour up in the tokens.
//!   [`Tint`] is the three together, for a meter that may take any of them.
//! - **Anything focusable carries a [`Label`]**, the name assistive technology reads. A
//!   `Label` cannot be empty, so a view without one cannot be built.
//! - **Words are supplied, never assembled.** User-visible text is a [`Text`] the caller
//!   builds (with its own translation, plural and number rules). This crate never
//!   concatenates, formats or pluralises.
//! - **Ratios are [`Permille`]**, an integer from 0 to 1000, so a view is `Eq` and
//!   comparable in a test with no floating-point noise.
//! - **Enums are closed.** A consumer matches every variant; adding one is a compile error
//!   in each place that must learn of it.
//! - **A constructor that can refuse returns a [`ViewError`].** Types without a
//!   cross-field rule have public fields; types with one ([`Sidebar`], [`Confirm`],
//!   [`Conflict`]) are built through `new`.
//!
//! # Where each component comes from
//!
//! | Type | Mockup kit |
//! | --- | --- |
//! | [`Sidebar`], [`Section`], [`Row`], [`Brand`] | `.side`, `.row`, `h6` (Files, Monitor) |
//! | [`Header`], [`HeaderForm`], [`Crumb`] | `.head`, `.pathbar` |
//! | [`Chip`] | `gchip`, `.tag`, `.pill` |
//! | [`EmptyState`], [`Banner`], [`Toast`] | `.mn-empty`, `.ed-ban`, `Shell.toast` |
//! | [`Confirm`], [`Conflict`] | `.fl-dlg` |
//! | [`Chart`], [`StackedChart`], [`CoreGrid`] | `area()`, `stack()` in `monitor.js`, `.mn-core` |
//! | [`Progress`], [`Meter`], [`Series`] | `.fl-ops`, `.fl-meter`, `.mn-mini`, the charts |
//! | [`UsageRow`], [`Figure`], [`SegmentedMeter`] | `.mn-tr`, `.mn-mini`, the memory card's bar |
//! | [`Table`], [`Column`], [`TableRow`] | `.mn-th`, `.mn-tr`, `.mn-sub` |
//! | [`OpenIn`], [`Job`], [`OpenWith`] | the handoff menus, `openWith` in `files2.js` |
//! | [`Palette`], [`PaletteGroup`], [`PaletteEntry`], [`Keycap`] | `.fl-pal`, `.fl-pi`, `.kbd` |

#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod action;
mod chart;
mod chip;
mod dialog;
mod error;
mod header;
mod notice;
mod open;
mod palette;
mod progress;
mod sidebar;
mod style;
mod text;
mod usage;

pub use action::{Action, Emphasis};
pub use chart::{Chart, Core, CoreGrid, Layer, Line, StackedChart};
pub use chip::Chip;
pub use dialog::{Confirm, Conflict, Side};
pub use error::ViewError;
pub use header::{Crumb, Header, HeaderForm, Tab, Tool};
pub use notice::{Banner, EmptyState, Toast};
pub use open::{Always, Job, Offer, OfferGroup, OpenIn, OpenItem, OpenWith, Readiness};
pub use palette::{Hint, Keycap, Marks, Palette, PaletteEntry, PaletteGroup};
pub use progress::{Meter, Progress, ProgressState, Series};
pub use sidebar::{Brand, Lead, Row, Section, Sidebar, Trailing};
pub use style::{Dye, SeriesSlot, Tint, Tone};
pub use text::{
    ActionId, AppIconName, IconName, Label, Monogram, Permille, RowId, Text, is_icon_name,
};
pub use usage::{Column, Figure, Level, Segment, SegmentedMeter, Sort, Table, TableRow, UsageRow};

#[cfg(test)]
mod tests;
