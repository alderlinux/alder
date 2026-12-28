//! What the Trash page needs beyond `trash` and `restore` (#780): whose Trash an item is in, the
//! 30-day rule, and the permit that lets the app clear what has expired.
//!
//! # The 30-day rule
//!
//! An item is **expired** when it has been in the Trash for 30 days or more. [`expires`] says how
//! many days are left (whole days, rounded up, so it is `0` exactly when the item is expired) and
//! [`expired`] names the ids past the limit. Both are pure functions of the items and of "now":
//! nothing here reads a clock.
//!
//! Who removes expired items, and when, is the app's: **Files does it at start and once a day
//! while it runs**, and nothing runs when Files is closed. It does so with an [`ExpiryPermit`],
//! made for one item by [`ExpiryPermit::for_item`] only when that item is expired, and spent by
//! [`Trash::purge_expired`](crate::Trash::purge_expired). A permit for expiry cannot be used for
//! a person's delete: [`Trash::purge`](crate::Trash::purge) and
//! [`Trash::empty`](crate::Trash::empty) take the kernel's
//! [`DeletePermit`](alder_fileops_kernel::DeletePermit), which only a dialog's handler makes (F7).
//!
//! # Whose Trash
//!
//! Each item says where its Trash is ([`TrashPlace`]): this computer's home, a named drive, or a
//! grove's home, so the page can show the grove's chip. A grove's Trash is
//! `~/Groves/<name>/.local/share/Trash`, read from the freedesktop Trash specification (a
//! "home" Trash is `$XDG_DATA_HOME/Trash` for the home's own filesystem, and a mounted
//! filesystem has its own `.Trash-<uid>`) and from Groves' layout, where a grove's home is its
//! own `XDG_DATA_HOME`. That was read, not run: the adapter (#784) checks it against a real
//! grove.

use groves_core::kernel::GroveName;
use groves_core::location::Location;

use crate::{Mtime, Name, TrashId, TrashItem};

/// How long an item stays in the Trash before the app may clear it, in days.
pub const TRASH_DAYS: u64 = 30;

const DAY_MILLIS: u64 = 86_400_000;

/// Whose Trash holds an item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrashPlace {
    /// This computer's home folder (outside every grove).
    Computer,
    /// A drive's own Trash, by the drive's label.
    Drive(Name),
    /// A grove's home.
    Grove(GroveName),
}

impl TrashPlace {
    /// The place of an item that was at a path in this realm, as the browser model's
    /// [`Location`] names it. `System` and network places have no Trash of their own and answer
    /// `None`; a drive whose label is not a valid [`Name`] answers `None` too.
    pub fn of(location: &Location) -> Option<TrashPlace> {
        match location {
            Location::Home { .. } => Some(TrashPlace::Computer),
            Location::Grove { name, .. } => Some(TrashPlace::Grove(name.clone())),
            Location::Device { label, .. } => Name::new(label).ok().map(TrashPlace::Drive),
            Location::Network { .. } | Location::System => None,
        }
    }
}

/// Whole days left before `item` may be cleared, rounded up: `30` for an item trashed just now,
/// `1` on its last day, `0` once it is expired. An item whose time is in the future counts as
/// trashed now.
pub fn expires(item: &TrashItem, now: Mtime) -> u64 {
    let age = now.millis().saturating_sub(item.deleted.millis());
    let limit = TRASH_DAYS * DAY_MILLIS;
    limit.saturating_sub(age).div_ceil(DAY_MILLIS)
}

/// The ids of the items that have been in the Trash for 30 days or more, in the order given.
/// Never names an item younger than that (F14).
pub fn expired(items: &[TrashItem], now: Mtime) -> Vec<TrashId> {
    items
        .iter()
        .filter(|item| expires(item, now) == 0)
        .map(|item| item.id)
        .collect()
}

/// Permission to clear one item that has passed the 30-day limit, and nothing else. It is not a
/// [`DeletePermit`](alder_fileops_kernel::DeletePermit) and cannot stand in for one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExpiryPermit(TrashId);

impl ExpiryPermit {
    /// The permit for `item`, only if it is expired at `now`.
    pub fn for_item(item: &TrashItem, now: Mtime) -> Option<ExpiryPermit> {
        (expires(item, now) == 0).then_some(ExpiryPermit(item.id))
    }

    /// The item this permit clears.
    pub fn id(self) -> TrashId {
        self.0
    }
}

#[expect(unexpected_cfgs, reason = "Kani bounded verification harness")]
mod kani_proofs {
    #[cfg(kani)]
    use super::*;
    #[cfg(kani)]
    use crate::{EntryKind, Size};

    /// F14: `expires` is total and overflow-free for every pair of `u64` timestamps, always stays
    /// within `0..=TRASH_DAYS`, and `ExpiryPermit::for_item` issues a permit if and only if the
    /// item is at least `TRASH_DAYS` (30 days) old.
    #[cfg(kani)]
    #[kani::proof]
    fn f14_expires_and_permit_overflow_free() {
        let deleted_ms: u64 = kani::any();
        let now_ms: u64 = kani::any();
        let id = TrashId::new(kani::any());
        let item = TrashItem {
            id,
            name: Name::new("item").unwrap(),
            original: Path::root(),
            kind: EntryKind::File,
            size: Size::new(0),
            deleted: Mtime::new(deleted_ms),
            place: TrashPlace::Computer,
        };
        let now = Mtime::new(now_ms);
        let left = expires(&item, now);
        assert!(left <= TRASH_DAYS);

        let limit = TRASH_DAYS * DAY_MILLIS;
        let is_expired = now_ms >= deleted_ms && (now_ms - deleted_ms) >= limit;
        assert_eq!(left == 0, is_expired);

        let permit = ExpiryPermit::for_item(&item, now);
        assert_eq!(permit.is_some(), is_expired);
        if let Some(p) = permit {
            assert_eq!(p.id(), id);
        }
    }
}
