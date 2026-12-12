//! `Settings` over `alder-config`'s `backup` area (`backup.toml`): read each time it is asked, so a
//! change made by an editor or by Settings shows at once, and written one key at a time so
//! comments and unknown keys stay. A file kept by a dotfiles tool (a link into a read-only
//! place) is refused with a typed error before anything is written.
//!
//! **The drive is named by its filesystem UUID** (`location.drive = "3f2a…"`, what `lsblk -f`
//! shows), so a person editing the file can tell which drive it means and two drives can never be
//! taken for one. A drive with no UUID is `id:` and its own 64-bit number in hex. A file written by
//! the first version (`location.volume`, a number with the top bit dropped) is read once: it names
//! the connected drive whose id has those low 63 bits, and the next write replaces it with
//! `location.drive`. While the drive is not connected the service cannot know its number, so the
//! location carries a number derived from the text, which no connected drive has.

use alder_backup::exclude::{Exclusions, Rule};
use alder_backup::{BackupError, Location, Settings};
use alder_config::areas::backup::{DRIVE, FOLDER, FOLDERS, RULES, SCHEMA, VOLUME, WHEN_CONNECTED};
use alder_config::{ConfigStore, SourceInfo, StoreError, Subscription, Value};
use alder_fileops::{Path, Volume, VolumeId};

/// The rules the file names, in the file's words. `Rule::Containers` is always on and has none.
const RULE_NAMES: [(&str, Rule); 5] = [
    ("caches", Rule::Caches),
    ("trash", Rule::Trash),
    ("tagged_cache_folders", Rule::TaggedCacheFolders),
    ("node_modules", Rule::NodeModules),
    ("flatpak_apps", Rule::FlatpakApps),
];

/// The UUID of the filesystem mounted at a path, if it has one.
pub type Identify = dyn Fn(&std::path::Path) -> Option<String>;

/// The text the file holds for a connected drive: its UUID, or `id:` and its number in hex.
pub fn key_of(volume: &Volume, identify: &Identify) -> String {
    let mount = std::path::Path::new("/").join(volume.mount.to_string().trim_start_matches('/'));
    identify(&mount)
        .filter(|u| !u.is_empty())
        .unwrap_or_else(|| format!("id:{:x}", volume.id.get()))
}

/// A stable number for a drive that is not connected (FNV-1a of its text).
fn derived(key: &str) -> VolumeId {
    let hash = key.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    VolumeId::new(hash)
}

/// The drive a key names: the connected one if there is one, else a number derived from the key.
fn id_of(key: &str, volumes: &[Volume], identify: &Identify) -> VolumeId {
    volumes
        .iter()
        .find(|v| key_of(v, identify) == key)
        .map(|v| v.id)
        .or_else(|| {
            key.strip_prefix("id:")
                .and_then(|h| u64::from_str_radix(h, 16).ok())
                .map(VolumeId::new)
        })
        .unwrap_or_else(|| derived(key))
}

/// The effective settings, and how many diagnostics the layers' text had.
pub fn read(store: &dyn ConfigStore, volumes: &[Volume], identify: &Identify) -> Settings {
    let (config, diagnostics) = store.get(&SCHEMA);
    for d in &diagnostics {
        tracing::warn!("backup settings: {d:?}");
    }
    let drive = config.text(&DRIVE);
    let old = u64::try_from(config.int(&VOLUME)).ok().filter(|v| *v != 0);
    let volume = if !drive.is_empty() {
        Some(id_of(&drive, volumes, identify))
    } else {
        // The first spelling: a number without its top bit.
        old.map(|n| {
            volumes
                .iter()
                .find(|v| v.id.get() & (u64::MAX >> 1) == n)
                .map_or(VolumeId::new(n), |v| v.id)
        })
    };
    let location = volume.map(|volume| Location {
        volume,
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
pub fn write(
    store: &dyn ConfigStore,
    settings: &Settings,
    volumes: &[Volume],
    identify: &Identify,
) -> Result<(), BackupError> {
    if let SourceInfo::Managed { .. } = store.source(&SCHEMA) {
        return Err(BackupError::SettingsManaged);
    }
    let set = |key, value| store.set(&SCHEMA, key, value).map(|_| ()).map_err(refused);
    set(&WHEN_CONNECTED, Value::Bool(settings.when_connected))?;
    match &settings.location {
        Some(l) => {
            let stored = store.get(&SCHEMA).0.text(&DRIVE);
            // A drive that is not connected keeps the text it has: its number is only derived.
            let key = match volumes.iter().find(|v| v.id == l.volume) {
                Some(v) => key_of(v, identify),
                None if !stored.is_empty() && derived(&stored) == l.volume => stored,
                None => format!("id:{:x}", l.volume.get()),
            };
            set(&DRIVE, Value::Text(key))?;
            store.unset(&SCHEMA, &VOLUME).map(|_| ()).map_err(refused)?;
            set(&FOLDER, Value::Text(l.folder.to_string()))?;
        }
        None => {
            store.unset(&SCHEMA, &DRIVE).map(|_| ()).map_err(refused)?;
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

/// The UUID of the filesystem mounted at `mount`, from the kernel's mount table and
/// `/dev/disk/by-uuid` (what `lsblk -f` reads): no udev client needed.
pub fn system_identify(mount: &std::path::Path) -> Option<String> {
    let table = std::fs::read_to_string("/proc/self/mountinfo").ok()?;
    let source = table.lines().find_map(|line| {
        let (before, after) = line.split_once(" - ")?;
        let at = unescape(before.split(' ').nth(4)?);
        if std::path::Path::new(&at) != mount {
            return None;
        }
        after.split(' ').nth(1).map(unescape)
    })?;
    let device = std::fs::canonicalize(source).ok()?;
    std::fs::read_dir("/dev/disk/by-uuid")
        .ok()?
        .flatten()
        .find(|e| std::fs::canonicalize(e.path()).ok().as_deref() == Some(device.as_path()))
        .and_then(|e| e.file_name().into_string().ok())
}

/// mountinfo writes a space, tab, newline or backslash as an octal escape.
fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find('\\') {
        out.push_str(&rest[..i]);
        let digits = rest
            .get(i + 1..i + 4)
            .and_then(|d| u8::from_str_radix(d, 8).ok());
        match digits {
            Some(b) => {
                out.push(char::from(b));
                rest = &rest[i + 4..];
            }
            None => {
                out.push('\\');
                rest = &rest[i + 1..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mountinfo_escapes_are_undone() {
        assert_eq!(
            unescape("/run/media/a/My\\040Drive"),
            "/run/media/a/My Drive"
        );
        assert_eq!(unescape("/plain"), "/plain");
        assert_eq!(unescape("/odd\\9"), "/odd\\9");
    }
}
