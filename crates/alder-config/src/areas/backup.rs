//! `backup.toml`: the keys of `alder-backup`'s `Settings`: where Home is backed up, whether a
//! connected drive starts a backup, and what is left out.
//!
//! "Rootless container storage" is always left out and is not a key (`Rule::Containers` cannot be
//! removed).

use crate::schema::{Area, Fallback, Key, Schema};
use crate::value::Kind;

pub const AREA: Area = Area::new("backup");

pub static DRIVE: Key = Key {
    path: "location.drive",
    kind: Kind::Text,
    fallback: Fallback::Text(""),
    description: "The drive that holds the backup: its filesystem UUID, as `lsblk -f` shows it (or `id:` and the drive's own number in hex when it has none). Empty: none chosen.",
    earlier: &[],
};
/// The first spelling of the drive, a number. Read once and replaced by [`DRIVE`] at the next write.
pub static VOLUME: Key = Key {
    path: "location.volume",
    kind: Kind::Int {
        min: 0,
        max: i64::MAX,
    },
    fallback: Fallback::Int(0),
    description: "Replaced by `location.drive`; an old file with this number is read once and rewritten (0: none chosen).",
    earlier: &[],
};
pub static FOLDER: Key = Key {
    path: "location.folder",
    kind: Kind::Path,
    fallback: Fallback::Text(""),
    description: "The folder on that drive, from the drive's own root (empty: none chosen).",
    earlier: &[],
};
pub static WHEN_CONNECTED: Key = Key {
    path: "when_connected",
    kind: Kind::Bool,
    fallback: Fallback::Bool(false),
    description: "Back up when the drive is connected.",
    earlier: &[],
};
pub static RULES: Key = Key {
    path: "exclude.rules",
    kind: Kind::List(&Kind::OneOf(&[
        "caches",
        "trash",
        "tagged_cache_folders",
        "node_modules",
        "flatpak_apps",
    ])),
    fallback: Fallback::Texts(&[
        "caches",
        "trash",
        "tagged_cache_folders",
        "node_modules",
        "flatpak_apps",
    ]),
    description: "What is left out of the backup, by rule.",
    earlier: &[],
};
pub static FOLDERS: Key = Key {
    path: "exclude.folders",
    kind: Kind::List(&Kind::Path),
    fallback: Fallback::Empty,
    description: "Folders of your own to leave out, from your home folder (such as \"/Videos\").",
    earlier: &[],
};

static KEYS: [Key; 6] = [WHEN_CONNECTED, DRIVE, VOLUME, FOLDER, RULES, FOLDERS];

pub static SCHEMA: Schema = Schema::new(AREA, &KEYS);
