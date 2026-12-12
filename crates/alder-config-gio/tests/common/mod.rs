#![expect(dead_code, reason = "each test file uses part of these helpers")]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use alder_config::conformance::{self, Fixture, SCHEMA, SIZE};
use alder_config::{ConfigStore, Subscription, Update};
use alder_config_gio::{SETTLE, Store};

/// Three directories in a temporary folder, and a store over them.
pub struct Disk {
    pub tmp: tempfile::TempDir,
    pub user: PathBuf,
    pub admin: PathBuf,
    pub image: PathBuf,
    pub store: Store,
}

impl Default for Disk {
    fn default() -> Self {
        Disk::new()
    }
}

impl Disk {
    pub fn new() -> Disk {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let (user, admin, image) = (root.join("home/alder"), root.join("etc"), root.join("img"));
        std::fs::create_dir_all(user.parent().unwrap()).unwrap();
        let store = Disk::store_for(&tmp, &user, &admin, &image);
        Disk {
            tmp,
            user,
            admin,
            image,
            store,
        }
    }

    pub fn store_for(tmp: &tempfile::TempDir, user: &Path, admin: &Path, image: &Path) -> Store {
        Store::at(user.to_owned(), admin.to_owned(), image.to_owned())
            .with_runtime(tmp.path().join("run"))
    }

    pub fn another_store(&self) -> Store {
        Disk::store_for(&self.tmp, &self.user, &self.admin, &self.image)
    }

    pub fn file(&self) -> PathBuf {
        self.user.join("conformance.toml")
    }

    pub fn root(&self) -> &Path {
        self.tmp.path()
    }
}

impl Drop for Disk {
    fn drop(&mut self) {
        // Folders made read-only by a test must be removable.
        for e in walk(self.tmp.path()) {
            if e.is_dir() {
                let _ = std::fs::set_permissions(&e, std::fs::Permissions::from_mode(0o755));
            }
        }
    }
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = vec![dir.to_owned()];
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() && !p.is_symlink() {
                out.extend(walk(&p));
            }
        }
    }
    out
}

pub fn is_root() -> bool {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find_map(|l| {
                    l.strip_prefix("Uid:")
                        .map(|r| r.split_whitespace().next().map(str::to_owned))
                })
                .flatten()
        })
        .is_some_and(|uid| uid == "0")
}

pub fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// Saves the way an editor does: a temporary file renamed over the target.
pub fn put_by_rename(path: &Path, text: &str) {
    let tmp = path.with_extension("swp");
    std::fs::write(&tmp, text).unwrap();
    std::fs::rename(&tmp, path).unwrap();
}

/// A link replaced in one step, as a dotfiles tool re-points it.
pub fn repoint(link: &Path, to: &Path) {
    let tmp = link.with_extension("new-link");
    std::os::unix::fs::symlink(to, &tmp).unwrap();
    std::fs::rename(&tmp, link).unwrap();
}

/// The next update that says `size` is `n`, within a few seconds.
pub fn expect_size(sub: &Subscription, n: i64) -> Update {
    let end = Instant::now() + Duration::from_secs(8);
    while let Some(left) = end.checked_duration_since(Instant::now()) {
        if let Some(u) = sub.next_within(left)
            && u.config.int(&SIZE) == n
        {
            return u;
        }
    }
    panic!("no update with size = {n}");
}

pub fn quiet(sub: &Subscription) -> bool {
    sub.next_within(SETTLE + Duration::from_millis(400))
        .is_none()
}

pub struct Fix(pub Disk);

impl Fixture for Fix {
    fn store(&self) -> &dyn ConfigStore {
        &self.0.store
    }
    fn put(&self, _: &alder_config::Schema, text: &str) {
        put(&self.0.file(), text);
    }
    fn remove(&self, _: &alder_config::Schema) {
        let _ = std::fs::remove_file(self.0.file());
    }
    fn make_managed(&self, _: &alder_config::Schema) -> bool {
        if is_root() {
            return false;
        }
        let store = self.0.root().join("dotfiles");
        std::fs::create_dir_all(&store).unwrap();
        let real = store.join("conformance.toml");
        std::fs::copy(self.0.file(), &real).unwrap();
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o444)).unwrap();
        std::fs::set_permissions(&store, std::fs::Permissions::from_mode(0o555)).unwrap();
        std::fs::remove_file(self.0.file()).unwrap();
        std::os::unix::fs::symlink(&real, self.0.file()).unwrap();
        true
    }
    fn settle(&self) {
        std::thread::sleep(SETTLE + Duration::from_millis(250));
    }
    fn text(&self, _: &alder_config::Schema) -> Option<String> {
        std::fs::read_to_string(self.0.file()).ok()
    }
}

pub fn schema() -> &'static alder_config::Schema {
    &SCHEMA
}

pub fn suite() -> Result<(), String> {
    conformance::conformance(|| Fix(Disk::new()))
}
