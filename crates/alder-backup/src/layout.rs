//! What a location holds. These names are a promise once shipped (the manifest's `format` 1 goes
//! with them).
//!
//! ```text
//! <location>/Alder Backup/<computer name>/
//! ├─ Home            a link to current/Home: the stable name a person browses
//! ├─ current/        the last complete backup
//! │  ├─ backup.json  the manifest (#568)
//! │  └─ Home/        Home as it was: ordinary files and folders
//! └─ .incoming/      a run in progress, then the replaced tree; removed by the next run
//! ```
//!
//! A run builds `.incoming/` and exchanges it with `current/` in one step, so the manifest and the
//! tree beside it cannot disagree (HB3).

/// The folder under the location that holds every computer's backup.
pub const ROOT: &str = "Alder Backup";
/// The last complete backup.
pub const CURRENT: &str = "current";
/// The tree being built.
pub const INCOMING: &str = ".incoming";
/// Exclusive destination lock held for the full backup/restore lifecycle (FH3).
pub const LOCK: &str = ".alder-backup.lock";
pub const MANIFEST: &str = "backup.json";
/// Home's copy, inside `current/` and `.incoming/`.
pub const HOME: &str = "Home";
