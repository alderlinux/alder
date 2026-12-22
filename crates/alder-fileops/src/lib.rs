//! File operations for Alder's apps: the nominal types, the ports and an in-memory filesystem.
//!
//! This is the contract that Files' and Editor's models are written against (#380, #397), that
//! the save protocol (#324) and the GIO adapter (#326) implement, and that the job machine
//! (#323) will wrap. It depends on no workspace crate and no toolkit; the filesystem, the clock
//! and the environment arrive as parameters (the ports). **A change to a signature below is a
//! new issue, not a drive-by.**
//!
//! # Public API
//!
//! Types ([`types`]):
//! - identities: [`JobId`], [`EntryId`], [`TrashId`], [`VolumeId`];
//! - quantities: [`Size`] (bytes), [`Mtime`] (milliseconds since the epoch), [`ContentHash`];
//! - [`Stamp`] (identity, size, modification time and, where computed, a hash;
//!   [`Stamp::matches`]);
//! - places: [`Name`] (one component), [`Path`] (absolute and normalised; [`Path::parse`],
//!   [`join`](Path::join), [`parent`](Path::parent), [`name`](Path::name),
//!   [`starts_with`](Path::starts_with), [`is_below`](Path::is_below),
//!   [`rebase`](Path::rebase)), with [`PathError`];
//! - what a listing returns: [`Entry`] (name, [`EntryKind`], size, modification time, stamp);
//! - [`Comparison`], [`WriteMode`], [`RenameMode`], [`TrashItem`], [`Volume`];
//! - [`FsError`], the one error enum of all three ports.
//!
//! Ports ([`ports`]):
//! - [`Tree`]: `list`, `stat`, `read`, `create_folder`, `write`, `sync`, `rename`, `remove`,
//!   `compare`;
//! - [`Trash`]: `trash`, `restore`, `restore_to`, `items`, `count`, `purge`, `empty` (both need the
//!   kernel's `DeletePermit`) and `purge_expired` (needs an [`ExpiryPermit`]); the 30-day rule is
//!   [`trash::expires`] and [`trash::expired`], and each [`TrashItem`] says whose Trash it is in
//!   ([`TrashPlace`]) (#780);
//! - [`Properties`] (#781): `details` (a [`Details`]: type, size, items inside, times, owner and
//!   group, [`Permissions`] as three [`Access`] words), `set_permissions`, `can_write` and
//!   `measure` (cancellable, reports as it goes); the mode rules are pure ([`details`]);
//! - [`Devices`] (#782): `devices` (mounted or not, phones, `Locked`), `mount`, `mount_with`,
//!   `eject` (to `SafeToRemove`, F16) and `subscribe` ([`DeviceEvent`]s on a [`Feed`]);
//! - [`Servers`] (#783): [`ServerAddress::parse`] at the edge, `connect` (by event: credentials,
//!   `Connected { place }`, `Failed`), `answer`, `cancel`, `servers`, `bookmark`, `forget`,
//!   `disconnect`, `reconnect`, `recent` and `subscribe`; a lost connection is `Lost` and then
//!   [`FsError::Disconnected`] (F17);
//! - [`Volumes`]: `volumes` (the mounted subset), `eject`; and [`volume_of`] to pick the volume holding a path.
//!
//! The in-memory implementation ([`memfs`]):
//! - [`MemFs`] implements all the ports. [`MemFs::build`] takes a literal description
//!   ([`MemFsBuilder`]: `folder`, `file` with a [`FileSpec`], `link`, `volume` with a
//!   [`VolumeSpec`], `trashed`, `clock`, and for an entry's details `owned_by`, `permissions`,
//!   `read_only`, `times`, `mime`), reporting a [`BuildError`].
//! - Failure injection: [`MemFs::fail_after`] (one failure after N applied effects),
//!   [`MemFs::cut_after`] (a power cut: everything fails with [`FsError::Interrupted`] from
//!   there), [`MemFs::clear_fault`], and [`MemFs::effects_applied`] to count.
//!
//! Change events ([`watch`], #468):
//! - the port [`Watch`] (`watch(place) -> `[`Subscription`]; `next`, `drain`; dropping it stops
//!   the watch) delivering [`Change`] values (`Appeared`, `Changed`, `Renamed`, `Gone`,
//!   `PlaceGone`), with what is and is not promised in the module documentation;
//!   [`Subscription::channel`] and [`Publisher`] are for adapters.
//! - [`MemFs`] announces every effect and takes changes "from outside": [`MemFs::outside_write`],
//!   [`MemFs::outside_remove`], [`MemFs::outside_rename`] (not counted, never failed by injected
//!   faults).
//!
//! The save protocol ([`save`]), F9:
//! - [`save::load`] returns [`save::Loaded`] (bytes and [`Stamp`]); [`save::save`] and
//!   [`save::save_new`] write atomically and refuse with a [`save::SaveError`]
//!   (`Changed { disk }`, `Deleted`, `Failed`) unless the caller holds an
//!   [`save::OverwritePermit`] for the version now on disk.
//!
//! Recent files ([`recents`], #469): [`Recents`] (`list`, `note_opened`, `forget`, `clear`,
//! `subscribe`), [`Recent`], [`RecentsPolicy`] (what is never recorded and how long entries are
//! kept are the caller's), [`Noted`], [`RecentsChange`], [`RecentsError`]; implemented by
//! [`MemRecents`], built from a literal list, which records [`MemRecents::calls`].
//!
//! Search ([`search`], #768): the port [`Search`] (`search(`[`Query`]`) ->` [`SearchRun`], a stream
//! of [`Hit`]s and one [`End`] that says which places were not covered and why, FL8), [`Latest`]
//! (a new query cancels the one before it), the walk both the fake and the adapter use
//! ([`search_walk::walk`], [`search_walk::Ignore`]) and [`MemSearch`], the fake over [`MemFs`].
//!
//! Compress and extract ([`archive`], #738): [`Staging`] (an archive job's first half: stage into a
//! hidden folder, then the job machine's own move asks the conflicts and renames into place),
//! [`archive::confine`] (F11: what an archive may write, and what is refused), [`Codec`] and
//! [`MemCodec`], and the journal's [`journal::Journal::record_created`] (F13).
//!
//! The job machine ([`job`], #323): [`job::prepare`] (a [`job::Request`] to a [`job::Prepared`]
//! through the ports), [`job::JobMachine`] and [`job::step`] (events in, [`job::JobCommand`]s
//! out, plain data), [`job::execute`] and [`job::run`] (through [`Tree`] and [`Trash`]),
//! [`job::Tape`] and [`job::replay`], and the views: [`job::question_view`] (the kit's conflict
//! dialog, its choices the kernel's), [`job::decision`] (the only maker of a replace permit) and
//! [`job::progress_view`].
//!
//! # Rules
//!
//! No `unwrap`, `expect`, panicking index or unchecked arithmetic. Nothing here opens a file,
//! reads a clock or an environment variable, or starts a process. The adapter's behaviour is
//! pinned by the same words as `MemFs`'s: the method documentation of [`ports`].

pub mod archive;
mod archive_conformance;
mod archive_read;
pub mod conformance;
pub mod details;
pub mod devices;
pub mod events;
pub mod job;
pub mod journal;
pub mod memfs;
pub mod ports;
pub mod recents;
mod recents_mem;
pub mod save;
pub mod search;
mod search_conformance;
mod search_mem;
pub mod search_walk;
pub mod servers;
pub mod staged;
pub mod trash;
pub mod types;
pub mod watch;

pub use alder_fileops_kernel::DeletePermit;
pub use archive::{ArchiveError, Codec, Format, MemCodec, Member, MemberKind, Refusal, Staging};
pub use archive_read::{ArchiveEntry, ArchiveInfo, Archives, Opened};
pub use details::{Access, Cancel, Details, Measured, Permissions, Properties, RawAccess};
pub use devices::{
    Device, DeviceAccess, DeviceEvent, DeviceId, DeviceKind, DeviceState, Devices, Secret,
};
pub use events::Feed;
pub use groves_core::kernel::GroveName;
pub use memfs::{BuildError, DeviceSpec, FileSpec, MemFs, MemFsBuilder, ServerSpec, VolumeSpec};
pub use ports::{COPY_CHUNK, Trash, Tree, Volumes, volume_of};
pub use recents::{
    Noted, Recent, Recents, RecentsCall, RecentsChange, RecentsError, RecentsEvents, RecentsPolicy,
    RecentsPublisher,
};
pub use recents_mem::MemRecents;
pub use search::{
    End, Hit, IndexUse, Latest, LookIn, Matched, MemSearch, NotCovered, Query, QueryError, Search,
    SearchEvent, SearchRun, Stop, TEXT_BOUND, Why,
};
pub use servers::{
    AddressError, AskFor, CONNECT_TIMEOUT, ConnectError, ConnectId, Credentials, Keep,
    RECENT_LIMIT, Scheme, Server, ServerAddress, ServerEvent, ServerKind, Servers, Trust,
    TrustKind, TrustQuestion,
};
pub use staged::{Probe, StageId, Verdict};
pub use trash::{ExpiryPermit, TRASH_DAYS, TrashPlace, expired, expires};
pub use types::{
    Comparison, ContentHash, Entry, EntryId, EntryKind, FsError, JobId, Mtime, Name, Path,
    PathError, RenameMode, Size, Stamp, TrashId, TrashItem, Volume, VolumeId, WriteMode,
};
pub use watch::{Change, Publisher, Subscription, Watch};

#[cfg(test)]
mod archive_tests;

#[cfg(test)]
mod conformance_tests;

#[cfg(test)]
mod job_tests;
#[cfg(test)]
mod journal_tests;
#[cfg(test)]
mod search_tests;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod details_tests;

#[cfg(test)]
mod devices_tests;

#[cfg(test)]
mod servers_tests;

#[cfg(test)]
mod trash_tests;

#[cfg(test)]
mod watch_tests;

#[cfg(test)]
mod save_tests;

#[cfg(test)]
mod recents_tests;

#[cfg(test)]
mod copy_tests;
