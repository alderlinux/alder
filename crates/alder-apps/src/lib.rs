//! Which apps are installed, and (in later modules) how work is handed to them.
//!
//! Ring 1 (model and ports), tier core. No filesystem, clock, environment, process or toolkit
//! access: the adapter (`alder-apps-gio`) provides those and implements the ports.
//!
//! - [`catalog`]: [`AppEntry`], [`MimeType`], the [`Apps`] port, its in-memory [`FakeApps`], the
//!   desktop-entry parser [`parse_entry`] and the conformance suite an adapter must pass.
//!
//! # Public API of `catalog`
//!
//! The app issues are written against these names. After this crate's first release a change to
//! a signature below is a new issue, not a drive-by.
//!
//! | Name | What it is |
//! | --- | --- |
//! | [`AppEntry`] | one installed app: id, names, keywords, icon, categories, MIME types, actions, `shown`, [`Origin`] |
//! | [`Origin`] | [`Origin::Host`], [`Origin::Flatpak`], [`Origin::Grove`] with a [`GroveName`] |
//! | [`MimeType`] | `type/subtype`, grammar checked, lower case |
//! | [`Apps`] | the port: `list`, `handlers_for`, `default_for`, `set_default`, `default_terminal`, `startup`, `set_startup`, `watch` |
//! | [`AppsError`] | the one error type of the port |
//! | [`Change`], [`Subscription`] | what `watch` announces, and the guard that ends it |
//! | [`FakeApps`], [`Fixture`], [`Request`] | the in-memory implementation, its starting state and the log of changes it was asked for |
//! | [`parse_entry`] | desktop-entry text to an [`AppEntry`], total |
//! | [`conformance`] | the suite every [`Apps`] implementation passes |

pub mod catalog;

pub use catalog::{
    Action, AppEntry, Apps, AppsError, Change, FakeApps, Fixture, GroveName, IconName, MimeError,
    MimeType, Origin, Request, Subscription, conformance, parse_entry,
};
