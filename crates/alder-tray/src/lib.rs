//! The status-notifier tray, as D-Bus services and clients on GIO. KWin without plasmashell has no
//! host: Plasma's lives in the shell Alder does not run. [`Host::start`] therefore
//!
//! 1. tries to own `org.kde.StatusNotifierWatcher` itself ([`watcher`]); if another process (kded's
//!    module) already does, it simply uses that one;
//! 2. registers as a host and follows the watcher's list ([`host`]);
//! 3. reads each item's properties and listens to its change signals ([`item`]);
//! 4. fetches an item's menu from `com.canonical.dbusmenu` ([`menu`]) and sends clicks back.
//!
//! What the tray shows and how a menu is cleaned up are decisions in `alder_shell_model::tray`;
//! this crate only moves bytes over the bus. Everything runs on the GLib main loop of the caller.

pub mod host;
pub mod item;
pub mod menu;
pub mod watcher;

pub use host::Host;
pub use item::{Icon, Item, ItemData, Pixmap};
