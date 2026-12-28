//! The real filesystem under Home backup. [`FsStore`] implements the `alder-backup` [`Store`] and
//! [`Walk`] ports over two directories (Home and one computer's folder on the location), and
//! [`probe`] decides whether a location can hold a backup. See [`alder_backup::layout`] for what
//! is on the drive.
//!
//! Assumed, not proved (docs/verification.md): that `renameat2` with `RENAME_EXCHANGE` is atomic
//! on the location's filesystem, and that `fsync` does what it says. Names that are not UTF-8 are
//! not backed up: they are listed by [`FsStore::skipped`] so the caller can name them.

mod copy;
mod lock;
mod probe;
mod store;
mod trash;
mod walk;

pub use lock::{DestinationLock, LockError};
pub use probe::{find, free_space, probe};
pub use store::FsStore;
