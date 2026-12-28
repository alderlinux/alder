//! The real side of `alder-fileops`: [`GioFs`] implements [`Tree`], [`Trash`], [`Volumes`] and
//! [`Watch`] for local files through GIO. It passes the same conformance suite as
//! [`MemFs`](alder_fileops::MemFs) (`tests/conformance.rs` runs
//! [`alder_fileops::conformance::all`] on a temporary directory).
//!
//! It must not depend on `alder-ui` or `gtk4`, and it needs no main loop of the caller's: the
//! change monitor runs on a thread of its own, with its own GLib main context.
//!
//! # Blocking and cancelling
//!
//! The ports are plain blocking calls. A long operation (a read of a large file, a compare) runs
//! on the caller's worker thread, and [`GioFs::cancel`] makes the call in flight, and every call
//! after it, return [`FsError::Interrupted`] until [`GioFs::reset`]. Nothing here touches a
//! main loop, so a job driver can run it anywhere.
//!
//! # Errors
//!
//! Every [`glib::Error`] becomes an [`FsError`] by its [`gio::IOErrorEnum`] code (see
//! [`error::map`]); what has no better name is [`FsError::Io`]. The path in the error is the one
//! that was missing or in the way: for a missing parent, the parent.
//!
//! # Named assumptions
//!
//! What the conformance suite cannot show, and what this adapter relies on:
//!
//! 1. `rename(2)` is atomic on the filesystems Alder supports (ext4, btrfs, xfs, tmpfs): the
//!    save protocol's last step, and `Tree::rename`, depend on it. A filesystem that is not
//!    POSIX about it (some FUSE and network ones) can break F9 there.
//! 2. `fsync` reaches the disk. `Tree::sync` opens the file and calls `sync_all` (GIO has no
//!    fsync of its own for a closed file), so a disk that lies about flushes defeats it.
//! 3. An [`EntryId`](alder_fileops::EntryId) is derived from the device and inode numbers
//!    (see [`convert::entry_id`]). An inode can be reused after a delete, so a deleted and
//!    recreated file on a filesystem that reuses inodes at once can keep an id; the stamp's
//!    size and time still differ in practice, and it is the stamp as a whole that is compared.
//! 4. Modification times are taken at the filesystem's resolution, truncated to milliseconds.
//! 5. Names that are not valid UTF-8 are skipped by listings (a [`Name`](alder_fileops::Name) is
//!    text); they stay on disk untouched.
//! 6. The Trash is the freedesktop.org one: `$XDG_DATA_HOME/Trash` and a `.Trash-$uid` at the
//!    top of each mounted filesystem, written by `g_file_trash` and read here from the
//!    `info/*.trashinfo` files (the `trash:///` view needs gvfs, which a build container or a
//!    minimal session lacks). A trashed item is found by its original path and the set of items
//!    before the call, so two processes trashing the same path at once can mix their ids.
//! 7. An overwrite in place (`Tree::write` over an existing file, keeping its identity) is not
//!    atomic: it truncates then writes. A volume with too little free space is refused before
//!    the truncation; any other failure in the middle leaves a partial file, which is why the
//!    save protocol never uses it on a user's document.
//! 8. Volumes come from the kernel's mount table through `gio-unix`, not from gvfs: network and
//!    MTP places beyond what is mounted are out of scope. Ejecting asks GIO's volume monitor,
//!    which needs a session with udisks; elsewhere it reports [`FsError::NoSuchVolume`].
//! 9. A file monitor reports what inotify reports: events are coalesced by the kernel and by
//!    GIO, and an event for a very short-lived file may never arrive. The [`Watch`] promises
//!    only what its documentation does.
//! 10. **Devices and servers (#784)** need a GLib main loop on the thread that calls them (the
//!     app's), and gvfs with its fuse mount; see the module documentation of [`GioDevices`] and
//!     [`GioServers`] for what was and was not run. Grove Trashes are read from
//!     `<groves>/<name>/.local/share/Trash`.

#[cfg(feature = "archive")]
pub mod archive;
pub mod convert;
mod details;
mod devices;
pub mod error;
mod fs;
mod recents;
pub mod search;
mod servers;
mod staged;
mod system;
mod trash;
mod volumes;
mod watch;

pub use devices::{Facts, GioDevices, device_of, diff, map_mount_error};
pub use fs::GioFs;
pub use recents::GioRecents;
pub use servers::{
    GioServers, LostPlaces, address_of_uri, gio_uri, map_connect_error, parse_state, reclassified,
    render_state,
};

pub use alder_fileops::FsError as Error;
