//! Drives, discs, phones and cameras (#782): what is plugged in, whether or not it is mounted,
//! mounting it, saying when it is safe to remove, and telling the app when any of that changes.
//!
//! [`Volumes`](crate::Volumes) stays as it was: the mounted subset, with free space, so Monitor's
//! Storage page and Groves' storage line do not change. [`Devices`] is the sidebar's list.
//!
//! # Contract
//!
//! - [`Devices::devices`] lists every device in a stable order (by [`DeviceId`]).
//! - A [`Device`]'s [`DeviceState`] moves `NotMounted` to `Mounting` to `Mounted`, and `Mounted` to
//!   `Unmounting` to `SafeToRemove`. A phone that is locked, or not set to transfer files, is
//!   `Locked`; when it is unlocked it becomes `Mounted` **by itself**, as an event. Nothing polls.
//! - [`Devices::mount`] answers when the mount ended, one way or the other. It says why not:
//!   [`FsError::DeviceLocked`], [`FsError::NeedsPassword`] (answered with
//!   [`Devices::mount_with`], and a wrong answer is [`FsError::WrongPassword`], which asks again),
//!   or [`FsError::NotSupportedHere`] (encrypted drives are not supported here: stated, not
//!   hidden).
//! - [`Devices::eject`] succeeds only with nothing in flight and nothing written and unsynced below
//!   the mount; otherwise [`FsError::DeviceBusy`] and the device stays `Mounted`. Its success moves
//!   the device to `SafeToRemove` until it is pulled out (F16).
//! - [`Devices::subscribe`] gives [`DeviceEvent`]s: added, removed, changed. A device pulled out
//!   while mounted is `Removed { was_mounted: true }`, and every path below its mount then answers
//!   [`FsError::NotFound`].
//!
//! # A job writing to a device that is pulled out
//!
//! The job machine (#323) turns any [`FsError`] from an effect into a failure of that one entry
//! and goes on with the rest, never removing a source whose copy was not synced (F5). A pulled
//! device therefore leaves the destination with whole files only and every source in place, and
//! each remaining entry reports `NotFound` under the gone mount. Nothing has to change for that
//! to be safe. What would be better is stopping the remaining entries at once with one sentence
//! instead of one failure each: that is a change to the machine, filed as its own issue (see the
//! pull request), not made here.

use std::fmt;

use crate::events::Feed;
use crate::{FsError, Name, Path, Size};

/// Identity of a device, stable while it is plugged in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DeviceId(u64);

impl DeviceId {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// What kind of thing is plugged in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceKind {
    Drive,
    Disc,
    Phone,
    Camera,
}

/// Where a device is in its life.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeviceState {
    NotMounted,
    Mounting,
    Mounted {
        mount: Path,
        total: Size,
        free: Size,
    },
    /// A phone that is locked, or not set to transfer files.
    Locked,
    Unmounting,
    /// Ejected; it can be pulled out.
    SafeToRemove,
}

/// What can be done with the files on a device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceAccess {
    ReadWrite,
    /// Nothing can be written (a disc, a write-protected card).
    ReadOnly,
    /// Files are copied off and on, never opened and written in place (a phone over MTP): the app
    /// says nothing is written back.
    CopyOnly,
}

/// What the sidebar lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub id: DeviceId,
    pub label: Name,
    pub kind: DeviceKind,
    pub state: DeviceState,
    pub ejectable: bool,
    pub access: DeviceAccess,
}

/// What a subscription reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeviceEvent {
    Added(Device),
    /// The device is as given now (its state changed).
    Changed(Device),
    /// Pulled out. With `was_mounted`, every path below its mount now answers
    /// [`FsError::NotFound`].
    Removed {
        id: DeviceId,
        was_mounted: bool,
    },
}

/// A password, kept out of logs: its `Debug` shows nothing.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    pub fn new(text: &str) -> Secret {
        Secret(text.to_owned())
    }

    /// The text, for the adapter that passes it on and nothing else.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(..)")
    }
}

/// What is plugged in. See the [module](self) documentation.
pub trait Devices {
    /// Every device, mounted or not, ordered by [`DeviceId`].
    fn devices(&self) -> Result<Vec<Device>, FsError>;

    /// Mounts a device. [`FsError::NoSuchDevice`] for an unknown id. Mounting a mounted device
    /// does nothing.
    fn mount(&mut self, id: DeviceId) -> Result<(), FsError>;

    /// Mounts a device that asked for a password ([`FsError::NeedsPassword`]).
    fn mount_with(&mut self, id: DeviceId, secret: &Secret) -> Result<(), FsError>;

    /// Unmounts a device so it can be pulled out; success leaves it `SafeToRemove`.
    /// [`FsError::DeviceBusy`] with work in flight or unsynced writes below its mount;
    /// [`FsError::PermissionDenied`] for a device that is not ejectable.
    fn eject(&mut self, id: DeviceId) -> Result<(), FsError>;

    /// Events from now on.
    fn subscribe(&mut self) -> Result<Feed<DeviceEvent>, FsError>;
}
