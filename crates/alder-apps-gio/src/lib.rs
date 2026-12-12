//! The real side of the `Apps` and `Launcher` ports of `alder-apps`.
//!
//! - [`GioApps`]: reads desktop entries, `mimeapps.list`, `xdg-terminals.list` and the autostart
//!   directories from [`Dirs`], and watches them. The reading is `alder_apps::parse_entry` over the
//!   files themselves, not GIO's application database, because that database is read once per
//!   process from the environment and cannot be pointed at a test fixture.
//! - [`GioLauncher`]: the one place in the workspace that starts another app's process.
//!
//! Both pass the conformance suites in `alder-apps` (`conformance::run` for `Apps`; the launcher's
//! checks are in this crate's tests).

mod apps;
mod files;
mod launcher;

pub use apps::{Dirs, GioApps};
pub use launcher::GioLauncher;
