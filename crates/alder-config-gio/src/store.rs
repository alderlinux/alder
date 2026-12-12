//! [`Store`]: the files under `~/.config/alder`, `/etc/alder` and `/usr/share/alder/defaults`.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use alder_config::reload::{Event, State, step};
use alder_config::write::{WritePlan, plan};
use alder_config::{
    Config, ConfigStore, Diagnostic, Key, Layer, Schema, Source, SourceInfo, StoreError,
    Subscription, Value, Written, edit, resolve, unset,
};

use crate::trace::{self, Trace, to_path};
use crate::watch::{self, Followed};

/// The three directories and the place for the lock.
#[derive(Clone, Debug)]
pub struct Store {
    user: PathBuf,
    admin: PathBuf,
    image: PathBuf,
    runtime: PathBuf,
}

/// The layers in priority order, each with its directory.
const SOURCES: [Source; 3] = [Source::User, Source::Admin, Source::Image];

impl Store {
    /// The standard places: `$XDG_CONFIG_HOME/alder` (or `~/.config/alder`), `/etc/alder` and
    /// `/usr/share/alder/defaults`; the lock lives in `$XDG_RUNTIME_DIR/alder`.
    pub fn open() -> Store {
        let home = glib::home_dir();
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join(".config"));
        let runtime = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(std::env::temp_dir);
        Store::at(
            config.join("alder"),
            PathBuf::from("/etc/alder"),
            PathBuf::from("/usr/share/alder/defaults"),
        )
        .with_runtime(runtime.join("alder"))
    }

    /// Stores over these three directories (for tests). The lock is in a folder of the system's
    /// temporary directory until [`with_runtime`](Store::with_runtime) says otherwise.
    pub fn at(user: PathBuf, admin: PathBuf, image: PathBuf) -> Store {
        Store {
            user,
            admin,
            image,
            runtime: std::env::temp_dir().join("alder-config-locks"),
        }
    }

    /// The folder that holds the lock file.
    #[must_use]
    pub fn with_runtime(mut self, runtime: PathBuf) -> Store {
        self.runtime = runtime;
        self
    }

    /// The directory of a layer.
    pub fn dir(&self, source: Source) -> &Path {
        match source {
            Source::User => &self.user,
            Source::Admin => &self.admin,
            Source::Image => &self.image,
        }
    }

    /// The path of an area's file in a layer.
    pub fn file(&self, schema: &Schema, source: Source) -> PathBuf {
        self.dir(source).join(schema.area.file())
    }

    /// What each layer's file holds now: its text, or `None` if there is none (or it cannot be
    /// read: that is logged and treated as no file).
    pub(crate) fn read_layers(&self, schema: &Schema) -> Vec<(Source, Option<String>)> {
        SOURCES
            .iter()
            .map(|s| (*s, read_text(&self.file(schema, *s))))
            .collect()
    }

    /// The state of the reload machine for what is on disk now (no commands kept).
    pub(crate) fn initial_state(&self, schema: &Schema) -> State {
        let mut state = State::new(*schema);
        for (source, text) in self.read_layers(schema) {
            if let Some(text) = text {
                state = step(state, Event::Text { source, text }).0;
            }
        }
        state
    }

    fn change(
        &self,
        schema: &Schema,
        make: impl FnOnce(&str) -> Result<String, alder_config::EditError>,
    ) -> Result<Written, StoreError> {
        let io = |e: std::io::Error| StoreError::Io(e.to_string());
        let file = self.file(schema, Source::User);
        std::fs::create_dir_all(&self.runtime).map_err(io)?;
        let lock = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.runtime.join("config.lock"))
            .map_err(io)?;
        lock.lock().map_err(io)?;
        let result = self.change_locked(&file, make);
        // Dropping the file releases the lock; an explicit unlock says so.
        if let Err(e) = lock.unlock() {
            tracing::warn!("could not release the configuration lock: {e}");
        }
        result
    }

    fn change_locked(
        &self,
        file: &Path,
        make: impl FnOnce(&str) -> Result<String, alder_config::EditError>,
    ) -> Result<Written, StoreError> {
        let t: Trace = trace::trace(file);
        let (facts, chain) = trace::facts(&t);
        let (Some(file_p), Some(real_p)) = (to_path(file), to_path(&t.real)) else {
            return Err(StoreError::Io("the path is not UTF-8".to_owned()));
        };
        let target = match plan(&file_p, &chain, &real_p, &facts) {
            WritePlan::Managed { link, target } => {
                return Err(StoreError::Managed { link, target });
            }
            WritePlan::Unwritable(p) => return Err(StoreError::Unwritable(p)),
            WritePlan::WriteBeside(_) => t.real.clone(),
            WritePlan::CreateFolderThenWrite(_) => {
                create_folder(t.real.parent().unwrap_or(Path::new("/")))
                    .map_err(|e| StoreError::Io(e.to_string()))?;
                t.real.clone()
            }
        };
        let before = match std::fs::read(&target) {
            Ok(bytes) => Some(String::from_utf8_lossy(&bytes).into_owned()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(StoreError::Io(e.to_string())),
        };
        let new = make(before.as_deref().unwrap_or("")).map_err(StoreError::Edit)?;
        if before.as_deref() == Some(new.as_str()) || (before.is_none() && new.is_empty()) {
            return Ok(Written::Unchanged);
        }
        write_atomic(&target, &new).map_err(|e| StoreError::Io(e.to_string()))?;
        Ok(Written::Changed)
    }
}

fn read_text(path: &Path) -> Option<String> {
    match std::fs::read(path) {
        Ok(bytes) => Some(String::from_utf8_lossy(&bytes).into_owned()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => {
            tracing::warn!("cannot read {}: {e}", path.display());
            None
        }
    }
}

fn create_folder(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
}

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A temporary file beside `target`, synced, renamed over it, with `target`'s permissions if it
/// had any. The rename is atomic within a folder: a reader sees the old file or the new one.
fn write_atomic(target: &Path, text: &str) -> std::io::Result<()> {
    let dir = target.parent().unwrap_or(Path::new("/"));
    let name = target
        .file_name()
        .map_or_else(|| "config".to_owned(), |n| n.to_string_lossy().into_owned());
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!(".{name}.alder-{}-{n}", std::process::id()));
    let outcome = (|| {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        if let Ok(meta) = std::fs::metadata(target) {
            f.set_permissions(meta.permissions())?;
        }
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        std::fs::rename(&tmp, target)
    })();
    if outcome.is_err() && std::fs::remove_file(&tmp).is_err() {
        tracing::debug!("no temporary file to remove at {}", tmp.display());
    }
    if outcome.is_ok()
        && let Ok(d) = std::fs::File::open(dir)
        && d.sync_all().is_err()
    {
        tracing::debug!("could not sync {}", dir.display());
    }
    outcome
}

impl Store {
    /// Calls `f` on the thread-default GLib main context for every change of `schema`, until the
    /// result is dropped (see [`ConfigStore::watch`] for what counts as a change). Read the
    /// area with `get` after this returns: what changed in between is delivered too.
    pub fn follow<F: Fn(alder_config::Update) + 'static>(&self, schema: &Schema, f: F) -> Followed {
        watch::follow(self, schema, f)
    }
}

impl ConfigStore for Store {
    fn get(&self, schema: &Schema) -> (Config, Vec<Diagnostic>) {
        let layers = self.read_layers(schema);
        let layers: Vec<Layer<'_>> = layers
            .iter()
            .filter_map(|(source, text)| {
                text.as_deref().map(|text| Layer {
                    source: *source,
                    text,
                })
            })
            .collect();
        resolve(schema, &layers)
    }

    fn set(&self, schema: &Schema, key: &Key, value: Value) -> Result<Written, StoreError> {
        self.change(schema, |text| edit(text, key, value))
    }

    fn unset(&self, schema: &Schema, key: &Key) -> Result<Written, StoreError> {
        self.change(schema, |text| unset(text, key))
    }

    fn source(&self, schema: &Schema) -> SourceInfo {
        let file = self.file(schema, Source::User);
        let t = trace::trace(&file);
        let Some(path) = to_path(&file) else {
            return SourceInfo::Absent;
        };
        if t.links.is_empty() {
            return if file.exists() {
                SourceInfo::File(path)
            } else {
                SourceInfo::Absent
            };
        }
        let (facts, chain) = trace::facts(&t);
        let Some(real) = to_path(&t.real) else {
            return SourceInfo::Absent;
        };
        match plan(&path, &chain, &real, &facts) {
            WritePlan::Managed { link, target } => SourceInfo::Managed { link, target },
            WritePlan::WriteBeside(target) | WritePlan::CreateFolderThenWrite(target) => {
                SourceInfo::Link {
                    path,
                    target,
                    writable: true,
                }
            }
            WritePlan::Unwritable(target) => SourceInfo::Link {
                path,
                target,
                writable: false,
            },
        }
    }

    fn watch(&self, schema: &Schema) -> Subscription {
        watch::watch(self, schema)
    }
}
