//! The real files behind `alder-config`'s [`ConfigStore`](alder_config::ConfigStore) (#595).
//!
//! [`Store::open`] finds `$XDG_CONFIG_HOME/alder` (or `~/.config/alder`), `/etc/alder` and
//! `/usr/share/alder/defaults`; [`Store::at`] takes them for tests. It reads the three layers,
//! follows a change on disk through links, and writes one key at a time without ever replacing a
//! link. Every decision is `alder-config`'s: this crate reads, watches and carries out a plan.
//!
//! # Named assumptions
//!
//! 1. **`rename(2)` is atomic within a folder**, so a reader sees the old file or the new one.
//!    Not testable here beyond the happy path; the write test reads while writing.
//! 2. **`flock` on a file in `$XDG_RUNTIME_DIR/alder`** (std's `File::lock`) serialises writers
//!    on one machine. It is advisory: an editor does not take it. Tested with two stores writing
//!    different keys at once.
//! 3. **What a GIO folder monitor reports.** A file replaced by rename, created or deleted
//!    arrives as an event for its folder. A monitor on a folder that is itself a link follows the
//!    link: it does not report the link being re-pointed, which is why the folder *holding* every
//!    link met on the way is watched too. Tested against real directories (a link re-pointed; a
//!    link into a directory that is a link which is re-pointed; a folder swapped in one step).
//! 4. **An event is only a hint.** After the folders have been quiet for [`SETTLE`] every layer is
//!    read and traced again; what counts is content, so a lost or surplus event does no harm
//!    (and an event is not trusted to carry which file changed). Events may be lost while the
//!    watch is being rebuilt, which is why the files are read once after the monitors are up.
//! 5. **Access is asked of the kernel** (`access(2)` through GIO) when planning a write; a file
//!    system that lies about it surfaces as [`Io`](alder_config::StoreError::Io) after the
//!    attempt, and nothing is left half-written (the temporary file is removed).
//! 6. **Paths are UTF-8.** A configuration path that is not is an `Io` error.

mod store;
mod trace;
mod watch;

pub use store::Store;
pub use watch::{Followed, SETTLE};
