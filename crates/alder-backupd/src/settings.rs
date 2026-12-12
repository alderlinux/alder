//! `Settings` over `alder-config`'s `backup` area (`backup.toml`): read each time it is asked, so a
//! change made by an editor or by Settings shows at once, and written one key at a time so
//! comments and unknown keys stay. A file kept by a dotfiles tool (a link into a read-only
//! place) is refused with a typed error before anything is written.
//!
//! The area stores the drive as a non-negative integer, a `VolumeId` has 64 bits, so the top bit
//! is dropped on the way in ([`key_of`]) and compared the same way ([`same_volume`]): two drives
//! that differ only in that bit would be taken for one, a one in 2^63 chance. An id of 0 means
//! "none chosen" in the file, so a drive whose id is 0 cannot be chosen.

use alder_backup::exclude::{Exclusions, Rule};
use alder_backup::{BackupError, Location, Settings};
use alder_config::areas::backup::{FOLDER, FOLDERS, RULES, SCHEMA, VOLUME, WHEN_CONNECTED};
use alder_config::{ConfigStore, SourceInfo, StoreError, Subscription, Value};
use alder_fileops::{Path, VolumeId};

/// The rules the file names, in the file's words. `Rule::Containers` is always on and has none.
const RULE_NAMES: [(&str, Rule); 5] = [
    ("caches", Rule::Caches),
    ("trash", Rule::Trash),
    ("tagged_cache_folders", Rule::TaggedCacheFolders),
    ("node_modules", Rule::NodeModules),
    ("flatpak_apps", Rule::FlatpakApps),
];

/// What the file stores for a drive: its id without the top bit.
pub fn key_of(id: VolumeId) -> i64 {
    i64::try_from(id.get() & (u64::MAX >> 1)).unwrap_or(0)
}

/// Whether two ids are the same drive as far as the file can tell.
pub fn same_volume(a: VolumeId, b: VolumeId) -> bool {
    key_of(a) == key_of(b)
}

/// The effective settings, and how many diagnostics the layers' text had.
pub fn read(store: &dyn ConfigStore) -> Settings {
    let (config, diagnostics) = store.get(&SCHEMA);
    for d in &diagnostics {
        tracing::warn!("backup settings: {d:?}");
    }
    let volume = config.int(&VOLUME);
    let location = u64::try_from(volume)
        .ok()
        .filter(|v| *v != 0)
        .map(|v| Location {
            volume: VolumeId::new(v),
            folder: Path::parse(&config.text(&FOLDER)).unwrap_or_else(|_| Path::root()),
        });
    let named = config.list(&RULES);
    let mut rules: Vec<Rule> = RULE_NAMES
        .iter()
        .filter(|(n, _)| named.iter().any(|v| matches!(v, Value::Text(t) if t == n)))
        .map(|(_, r)| r.clone())
        .collect();
    rules.push(Rule::Containers);
    for v in config.list(&FOLDERS) {
        if let Value::Text(t) = v {
            if let Ok(p) = Path::parse(&t) {
                if !p.is_root() {
                    rules.push(Rule::Folder(p));
                }
            }
        }
    }
    Settings {
        location,
        when_connected: config.bool(&WHEN_CONNECTED),
        exclusions: Exclusions::from_rules(rules),
    }
}

fn refused(e: StoreError) -> BackupError {
    match e {
        StoreError::Managed { .. } => BackupError::SettingsManaged,
        StoreError::Unwritable(_) | StoreError::Io(_) | StoreError::Edit(_) => {
            BackupError::SettingsUnwritable
        }
    }
}

/// Writes `settings`, key by key. Nothing is written if the file is kept by another tool.
pub fn write(store: &dyn ConfigStore, settings: &Settings) -> Result<(), BackupError> {
    if let SourceInfo::Managed { .. } = store.source(&SCHEMA) {
        return Err(BackupError::SettingsManaged);
    }
    let set = |key, value| store.set(&SCHEMA, key, value).map(|_| ()).map_err(refused);
    set(&WHEN_CONNECTED, Value::Bool(settings.when_connected))?;
    match &settings.location {
        Some(l) => {
            set(&VOLUME, Value::Int(key_of(l.volume)))?;
            set(&FOLDER, Value::Text(l.folder.to_string()))?;
        }
        None => {
            store.unset(&SCHEMA, &VOLUME).map(|_| ()).map_err(refused)?;
            store.unset(&SCHEMA, &FOLDER).map(|_| ()).map_err(refused)?;
        }
    }
    let rules = RULE_NAMES
        .iter()
        .filter(|(_, r)| settings.exclusions.contains(r))
        .map(|(n, _)| Value::text(n))
        .collect();
    set(&RULES, Value::List(rules))?;
    let folders = settings
        .exclusions
        .rules()
        .filter_map(|r| match r {
            Rule::Folder(p) => Some(Value::Text(p.to_string())),
            Rule::Caches
            | Rule::Trash
            | Rule::TaggedCacheFolders
            | Rule::NodeModules
            | Rule::Containers
            | Rule::FlatpakApps => None,
        })
        .collect();
    set(&FOLDERS, Value::List(folders))
}

/// Follows the area on disk, whoever changes it.
pub fn watch(store: &dyn ConfigStore) -> Subscription {
    store.watch(&SCHEMA)
}
