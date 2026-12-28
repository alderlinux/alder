//! Home backup, contract first: the types, what is left out, the manifest, the restore choice,
//! the ports [`Backup`] and [`GroveSource`] and their fakes.
//!
//! Ring 1 (model and ports), tier core. No filesystem, clock, environment or process access, and
//! no toolkit or bus crate: the service (`alder-backupd`, #569) provides those and implements
//! [`Backup`]. Settings' Backup page (#572) and Welcome's restore (#573) are written against
//! these names and [`FakeBackup`]. **After this merges, a change to a signature below is a new
//! issue, not a drive-by.**
//!
//! Paths under Home are **relative to Home**: `/` is Home and `/.cache` is `~/.cache`.
//!
//! # Public API
//!
//! | Name | What it is |
//! | --- | --- |
//! | [`BackupId`], [`Location`] | a backup found at a place; a volume and a folder on it, so a drive is recognised at any mount point |
//! | [`Suitability`], [`Reason`] | whether a location can hold a faithful copy, or why not |
//! | [`Settings`] | the location, "back up when this drive is connected", the [`Exclusions`] |
//! | [`Status`], [`Job`], [`Phase`], [`Progress`], [`Failure`] | where the one job stands: never backed up, location not connected, running, done, restored, failed |
//! | [`Outcome`], [`RestoreOutcome`], [`GroveState`], [`Counts`] | what a backup run, or a restore, did |
//! | [`Found`] | a backup at a location: computer, time, size, groves |
//! | [`BackupError`] | the one error enum of the port |
//! | [`exclude::Rule`], [`exclude::Exclusions`], [`exclude::excluded`], [`exclude::Facts`] | what is left out; `Containers` cannot be removed |
//! | [`manifest::Manifest`], [`manifest::GroveRecord`], [`manifest::render`], [`manifest::parse`] | the one small file beside a backup; `format` 1 |
//! | [`restore::Difference`], [`restore::RestorePreview`], [`restore::Choice`], [`restore::choose`] | what a restore would do; the answer that lets it replace |
//! | [`Backup`], [`Change`], [`Subscription`] | the port: `settings`, `set_settings`, `check`, `status`, `back_up_now`, `cancel`, `find`, `preview_restore`, `restore`, `watch` |
//! | [`GroveSource`], [`SourceError`] | what backup asks of Groves: `records`, `leave_out`, `rebuild` |
//! | [`FakeBackup`], [`Fixture`], [`FakeGroveSource`] | the in-memory ports, scripted from a literal description; see [`fake`] for the states |

pub mod conformance;
pub mod exclude;
pub mod fake;
pub mod layout;
pub mod listing;
pub mod manifest;
pub mod memstore;
pub mod plan;
pub mod port;
pub mod restore;
pub mod run;
pub mod store;
pub mod types;
pub mod wire;

pub use exclude::{ExcludeError, Exclusions, Facts, Rule, excluded};
pub use fake::{FakeBackup, FakeGroveSource, Fixture, Stored};
pub use manifest::{FileStamp, GroveRecord, GroveSettings, Manifest, ManifestError};
pub use port::{Backup, Change, GroveSource, SourceError, Subscription};
pub use restore::{Answer, Choice, Difference, RestorePreview, choose};
pub use types::{
    BackupError, BackupId, Counts, Failure, Found, GroveState, Job, Location, Outcome, Phase,
    Progress, Reason, RestoreOutcome, Settings, Status, Suitability,
};

#[cfg(test)]
mod plan_tests;
#[cfg(test)]
mod run_tests;
#[cfg(test)]
mod tests;
