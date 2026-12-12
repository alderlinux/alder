//! One suite for every implementation of the ports (#326): [`MemFs`](crate::MemFs) runs it in
//! this crate's tests, the GIO adapter runs it on a temporary directory. Both must pass the same
//! assertions, so the fake and the real thing cannot drift apart.
//!
//! Each suite takes `make`, which returns a fresh implementation and an existing, empty,
//! writable folder inside it (the "root" of the test). Suites assert only what the port
//! documentation promises: nothing here depends on how an implementation stores things.
//!
//! What the suite cannot show is the adapter's named assumptions, listed in its crate
//! documentation: that `rename` is atomic on the filesystems Alder supports, that `fsync`
//! reaches the disk, what a gvfs backend does.

use std::time::{Duration, Instant};

use crate::save::{self, SaveError};
use crate::{
    Change, Comparison, EntryKind, FsError, Name, Path, RenameMode, Subscription, Trash, Tree,
    Volumes, Watch, WriteMode,
};

/// Runs every suite, each on a fresh implementation.
pub fn all<F, M>(make: M)
where
    F: Tree + Trash + Volumes + Watch,
    M: Fn() -> (F, Path),
{
    listing(&make);
    reading_and_writing(&make);
    folders(&make);
    renaming(&make);
    removing(&make);
    comparing(&make);
    trashing(&make);
    volumes(&make);
    saving(&make);
    watching(&make);
}

fn n(text: &str) -> Name {
    match Name::new(text) {
        Ok(name) => name,
        Err(e) => panic!("test name {text:?}: {e:?}"),
    }
}

fn put<T: Tree>(fs: &mut T, dir: &Path, name: &str, text: &str) -> Path {
    let path = dir.join(&n(name));
    if let Err(e) = fs.write(&path, text.as_bytes(), WriteMode::CreateNew) {
        panic!("fixture {path}: {e}");
    }
    path
}

fn dir<T: Tree>(fs: &mut T, parent: &Path, name: &str) -> Path {
    let path = parent.join(&n(name));
    if let Err(e) = fs.create_folder(&path) {
        panic!("fixture {path}: {e}");
    }
    path
}

fn names<T: Tree>(fs: &T, dir: &Path) -> Vec<String> {
    match fs.list(dir) {
        Ok(entries) => entries.iter().map(|e| e.name.to_string()).collect(),
        Err(e) => panic!("list {dir}: {e}"),
    }
}

fn text<T: Tree>(fs: &T, path: &Path) -> String {
    match fs.read(path) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(e) => panic!("read {path}: {e}"),
    }
}

pub fn listing<F: Tree, M: Fn() -> (F, Path)>(make: &M) {
    let (mut fs, root) = make();
    assert!(names(&fs, &root).is_empty());
    put(&mut fs, &root, "b.txt", "bee");
    dir(&mut fs, &root, "a-folder");
    put(&mut fs, &root, "c.txt", "see you");
    assert_eq!(names(&fs, &root), ["a-folder", "b.txt", "c.txt"]);
    let entries = fs.list(&root).unwrap_or_default();
    assert_eq!(entries.first().map(|e| e.kind), Some(EntryKind::Folder));
    assert_eq!(
        entries.get(1).map(|e| (e.kind, e.size.bytes())),
        Some((EntryKind::File, 3))
    );
    assert_eq!(entries.get(2).map(|e| e.size.bytes()), Some(7));
    let stat = fs.stat(&root.join(&n("b.txt")));
    assert_eq!(
        stat.map(|e| e.stamp),
        entries.get(1).map(|e| e.stamp).ok_or(FsError::Io)
    );
    let missing = root.join(&n("nope"));
    assert_eq!(fs.list(&missing), Err(FsError::NotFound(missing.clone())));
    assert_eq!(fs.stat(&missing), Err(FsError::NotFound(missing.clone())));
    let file = root.join(&n("b.txt"));
    assert_eq!(fs.list(&file), Err(FsError::NotAFolder(file)));
    assert_eq!(fs.stat(&Path::root()), Err(FsError::IsRoot));
}

pub fn reading_and_writing<F: Tree, M: Fn() -> (F, Path)>(make: &M) {
    let (mut fs, root) = make();
    let path = root.join(&n("f.txt"));
    let created = fs.write(&path, b"first", WriteMode::CreateNew);
    assert!(created.is_ok(), "{created:?}");
    assert_eq!(text(&fs, &path), "first");
    assert_eq!(
        fs.write(&path, b"x", WriteMode::CreateNew),
        Err(FsError::Exists(path.clone()))
    );
    assert_eq!(text(&fs, &path), "first");
    let before = fs.stat(&path).map(|e| e.stamp);
    let after = fs.write(&path, b"second, longer", WriteMode::Overwrite);
    assert_eq!(text(&fs, &path), "second, longer");
    // An overwrite keeps the file's identity and changes its size.
    let (Ok(before), Ok(after)) = (before, after) else {
        panic!("stamps")
    };
    assert_eq!(before.id, after.id);
    assert_eq!(after.size.bytes(), 14);
    assert_eq!(fs.stat(&path).map(|e| e.stamp.id), Ok(before.id));
    // Overwrite creates when absent.
    let other = root.join(&n("g.txt"));
    assert!(fs.write(&other, b"g", WriteMode::Overwrite).is_ok());
    // Empty files are files.
    let empty = root.join(&n("empty"));
    assert!(fs.write(&empty, b"", WriteMode::CreateNew).is_ok());
    assert_eq!(fs.read(&empty), Ok(Vec::new()));
    // Errors.
    let folder = dir(&mut fs, &root, "d");
    assert_eq!(fs.read(&folder), Err(FsError::NotAFile(folder.clone())));
    assert_eq!(
        fs.write(&folder, b"x", WriteMode::Overwrite),
        Err(FsError::NotAFile(folder.clone()))
    );
    let lost = root.join(&n("no-such-folder")).join(&n("x"));
    assert_eq!(
        fs.write(&lost, b"x", WriteMode::CreateNew),
        Err(FsError::NotFound(root.join(&n("no-such-folder"))))
    );
    let under_file = path.join(&n("x"));
    assert!(matches!(
        fs.write(&under_file, b"x", WriteMode::CreateNew),
        Err(FsError::NotAFolder(_) | FsError::NotFound(_))
    ));
    assert_eq!(
        fs.read(&root.join(&n("absent"))),
        Err(FsError::NotFound(root.join(&n("absent"))))
    );
    assert_eq!(fs.sync(&path), Ok(()));
    assert_eq!(
        fs.sync(&root.join(&n("absent"))),
        Err(FsError::NotFound(root.join(&n("absent"))))
    );
}

pub fn folders<F: Tree, M: Fn() -> (F, Path)>(make: &M) {
    let (mut fs, root) = make();
    let a = root.join(&n("a"));
    let made = fs.create_folder(&a);
    assert_eq!(
        made.map(|e| (e.name.to_string(), e.kind)),
        Ok(("a".to_string(), EntryKind::Folder))
    );
    assert_eq!(fs.create_folder(&a), Err(FsError::Exists(a.clone())));
    let deep = root.join(&n("x")).join(&n("y"));
    assert_eq!(
        fs.create_folder(&deep),
        Err(FsError::NotFound(root.join(&n("x"))))
    );
    let file = put(&mut fs, &root, "f", "1");
    assert_eq!(fs.create_folder(&file), Err(FsError::Exists(file.clone())));
    assert!(matches!(
        fs.create_folder(&file.join(&n("z"))),
        Err(FsError::NotAFolder(_) | FsError::NotFound(_))
    ));
}

pub fn renaming<F: Tree, M: Fn() -> (F, Path)>(make: &M) {
    let (mut fs, root) = make();
    let a = put(&mut fs, &root, "a.txt", "alpha");
    let before = fs.stat(&a).map(|e| e.stamp);
    let b = root.join(&n("b.txt"));
    let renamed = fs.rename(&a, &b, RenameMode::NoReplace);
    // The file keeps its identity, size and modification time.
    let (Ok(before), Ok(after)) = (before, renamed) else {
        panic!("rename stamps")
    };
    assert_eq!(
        (before.id, before.size, before.mtime),
        (after.id, after.size, after.mtime)
    );
    assert_eq!(names(&fs, &root), ["b.txt"]);
    assert_eq!(fs.stat(&a), Err(FsError::NotFound(a.clone())));
    // Into a folder.
    let d = dir(&mut fs, &root, "d");
    assert!(
        fs.rename(&b, &d.join(&n("moved.txt")), RenameMode::NoReplace)
            .is_ok()
    );
    assert_eq!(text(&fs, &d.join(&n("moved.txt"))), "alpha");
    // To itself: nothing happens.
    let moved = d.join(&n("moved.txt"));
    assert!(fs.rename(&moved, &moved, RenameMode::NoReplace).is_ok());
    assert_eq!(text(&fs, &moved), "alpha");
    // An occupied destination.
    let c = put(&mut fs, &root, "c.txt", "see");
    assert_eq!(
        fs.rename(&c, &moved, RenameMode::NoReplace),
        Err(FsError::Exists(moved.clone()))
    );
    assert_eq!(text(&fs, &c), "see");
    assert!(fs.rename(&c, &moved, RenameMode::ReplaceFile).is_ok());
    assert_eq!(text(&fs, &moved), "see");
    assert_eq!(fs.stat(&c), Err(FsError::NotFound(c.clone())));
    // A folder is never replaced, and never replaces.
    let e = dir(&mut fs, &root, "e");
    let f = put(&mut fs, &root, "f.txt", "ef");
    assert_eq!(
        fs.rename(&f, &e, RenameMode::ReplaceFile),
        Err(FsError::NotAFile(e.clone()))
    );
    let g = dir(&mut fs, &root, "g");
    assert_eq!(
        fs.rename(&g, &f, RenameMode::ReplaceFile),
        Err(FsError::Exists(f.clone()))
    );
    // A folder takes its contents; never into itself.
    put(&mut fs, &e, "inside", "in");
    let deep = dir(&mut fs, &e, "deep");
    assert!(matches!(
        fs.rename(&e, &deep.join(&n("e")), RenameMode::NoReplace),
        Err(FsError::IntoItself(_))
    ));
    let e2 = root.join(&n("e2"));
    assert!(fs.rename(&e, &e2, RenameMode::NoReplace).is_ok());
    assert_eq!(names(&fs, &e2), ["deep", "inside"]);
    // Errors.
    let ghost = root.join(&n("ghost"));
    assert_eq!(
        fs.rename(&ghost, &root.join(&n("h")), RenameMode::NoReplace),
        Err(FsError::NotFound(ghost.clone()))
    );
    let no_parent = root.join(&n("nodir")).join(&n("h"));
    assert_eq!(
        fs.rename(&f, &no_parent, RenameMode::NoReplace),
        Err(FsError::NotFound(root.join(&n("nodir"))))
    );
    assert_eq!(
        fs.rename(&Path::root(), &root.join(&n("r")), RenameMode::NoReplace),
        Err(FsError::IsRoot)
    );
}

pub fn removing<F: Tree, M: Fn() -> (F, Path)>(make: &M) {
    let (mut fs, root) = make();
    let f = put(&mut fs, &root, "f", "1");
    assert_eq!(fs.remove(&f), Ok(()));
    assert_eq!(fs.stat(&f), Err(FsError::NotFound(f.clone())));
    assert_eq!(fs.remove(&f), Err(FsError::NotFound(f.clone())));
    let d = dir(&mut fs, &root, "d");
    put(&mut fs, &d, "x", "1");
    assert_eq!(fs.remove(&d), Err(FsError::NotEmpty(d.clone())));
    assert_eq!(names(&fs, &d), ["x"]);
    assert_eq!(fs.remove(&d.join(&n("x"))), Ok(()));
    assert_eq!(fs.remove(&d), Ok(()));
    assert_eq!(fs.remove(&Path::root()), Err(FsError::IsRoot));
}

pub fn comparing<F: Tree, M: Fn() -> (F, Path)>(make: &M) {
    let (mut fs, root) = make();
    let a = put(&mut fs, &root, "a", "same bytes");
    let b = put(&mut fs, &root, "b", "same bytes");
    let c = put(&mut fs, &root, "c", "other bytes");
    let d = put(&mut fs, &root, "d", "same byteX");
    assert_eq!(fs.compare(&a, &b), Ok(Comparison::Identical));
    assert_eq!(fs.compare(&a, &c), Ok(Comparison::Different));
    assert_eq!(fs.compare(&a, &d), Ok(Comparison::Different));
    assert_eq!(fs.compare(&a, &a), Ok(Comparison::Identical));
    let folder = dir(&mut fs, &root, "folder");
    assert_eq!(
        fs.compare(&a, &folder),
        Err(FsError::NotAFile(folder.clone()))
    );
    let gone = root.join(&n("gone"));
    assert_eq!(fs.compare(&a, &gone), Err(FsError::NotFound(gone)));
}

pub fn trashing<F: Tree + Trash, M: Fn() -> (F, Path)>(make: &M) {
    let (mut fs, root) = make();
    let start = fs.count().unwrap_or(usize::MAX);
    let f = put(&mut fs, &root, "doomed.txt", "bye");
    let before = fs.stat(&f).map(|e| e.stamp);
    let item = fs.trash(&f);
    let Ok(item) = item else {
        panic!("trash {item:?}")
    };
    assert_eq!(item.original, f);
    assert_eq!(item.kind, EntryKind::File);
    assert_eq!(fs.stat(&f), Err(FsError::NotFound(f.clone())));
    assert_eq!(fs.count(), Ok(start + 1));
    assert!(
        fs.items()
            .map(|v| v.iter().any(|i| i.id == item.id))
            .unwrap_or(false)
    );
    assert_eq!(fs.restore(item.id), Ok(f.clone()));
    assert_eq!(text(&fs, &f), "bye");
    // The same file comes back: identity, size and modification time.
    let after = fs.stat(&f).map(|e| e.stamp);
    let (Ok(before), Ok(after)) = (before, after) else {
        panic!("stamps")
    };
    assert_eq!(
        (before.id, before.size, before.mtime),
        (after.id, after.size, after.mtime)
    );
    assert_eq!(fs.count(), Ok(start));
    assert_eq!(fs.restore(item.id), Err(FsError::NotInTrash(item.id)));
    // A folder goes with everything inside.
    let d = dir(&mut fs, &root, "folder");
    put(&mut fs, &d, "inner", "i");
    let item = fs.trash(&d);
    let Ok(item) = item else {
        panic!("trash folder {item:?}")
    };
    assert_eq!(item.kind, EntryKind::Folder);
    assert_eq!(fs.stat(&d), Err(FsError::NotFound(d.clone())));
    // A taken place is not overwritten, and the item stays in the Trash.
    dir(&mut fs, &root, "folder");
    assert_eq!(fs.restore(item.id), Err(FsError::Exists(d.clone())));
    assert_eq!(fs.count(), Ok(start + 1));
    assert_eq!(fs.remove(&d), Ok(()));
    assert_eq!(fs.restore(item.id), Ok(d.clone()));
    assert_eq!(text(&fs, &d.join(&n("inner"))), "i");
    // Errors.
    let ghost = root.join(&n("ghost"));
    assert_eq!(fs.trash(&ghost).map(|_| ()), Err(FsError::NotFound(ghost)));
    assert_eq!(fs.trash(&Path::root()).map(|_| ()), Err(FsError::IsRoot));
}

pub fn volumes<F: Tree + Volumes, M: Fn() -> (F, Path)>(make: &M) {
    let (fs, _root) = make();
    let listed = fs.volumes();
    let Ok(listed) = listed else {
        panic!("volumes {listed:?}")
    };
    assert!(
        listed
            .windows(2)
            .all(|w| w.first().map(|a| a.id) < w.get(1).map(|b| b.id))
    );
    assert!(listed.iter().all(|v| v.free <= v.total));
}

pub fn saving<F: Tree, M: Fn() -> (F, Path)>(make: &M) {
    let (mut fs, root) = make();
    let path = put(&mut fs, &root, "doc.txt", "old");
    let opened = save::load(&fs, &path);
    let Ok(opened) = opened else {
        panic!("load {opened:?}")
    };
    assert_eq!(opened.bytes, b"old");
    let saved = save::save(&mut fs, &path, b"new", &opened.stamp, None);
    let Ok(saved) = saved else {
        panic!("save {saved:?}")
    };
    assert_eq!(text(&fs, &path), "new");
    // No temporary file is left behind.
    assert_eq!(names(&fs, &root), ["doc.txt"]);
    // Somebody else changed it: the stale save is refused and writes nothing.
    assert!(
        fs.write(&path, b"theirs, longer", WriteMode::Overwrite)
            .is_ok()
    );
    let stale = save::save(&mut fs, &path, b"mine", &saved, None);
    assert!(matches!(stale, Err(SaveError::Changed { .. })), "{stale:?}");
    assert_eq!(text(&fs, &path), "theirs, longer");
    assert_eq!(names(&fs, &root), ["doc.txt"]);
    // Gone.
    assert_eq!(fs.remove(&path), Ok(()));
    assert!(matches!(
        save::save(&mut fs, &path, b"x", &saved, None),
        Err(SaveError::Deleted)
    ));
    // A new document never replaces a file somebody made meanwhile.
    let fresh = root.join(&n("fresh.txt"));
    assert!(save::save_new(&mut fs, &fresh, b"hello").is_ok());
    assert!(matches!(
        save::save_new(&mut fs, &fresh, b"again"),
        Err(SaveError::Failed { .. })
    ));
    assert_eq!(text(&fs, &fresh), "hello");
    assert_eq!(names(&fs, &root), ["fresh.txt"]);
}

/// How long a suite waits for an event that is promised to arrive. Real implementations deliver
/// asynchronously; [`MemFs`](crate::MemFs) delivers at once.
const PATIENCE: Duration = Duration::from_secs(10);

fn await_change(sub: &Subscription, what: &str, wanted: impl Fn(&Change) -> bool) -> Vec<Change> {
    let started = Instant::now();
    let mut seen = Vec::new();
    while started.elapsed() < PATIENCE {
        for change in sub.drain() {
            let hit = wanted(&change);
            seen.push(change);
            if hit {
                return seen;
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("no event for {what}; saw {seen:?}");
}

pub fn watching<F: Tree + Watch, M: Fn() -> (F, Path)>(make: &M) {
    let (mut fs, root) = make();
    let ghost = root.join(&n("ghost"));
    assert_eq!(fs.watch(&ghost).map(|_| ()), Err(FsError::NotFound(ghost)));
    let sub = match fs.watch(&root) {
        Ok(sub) => sub,
        Err(e) => panic!("watch: {e}"),
    };
    // A new file appears (or is reported changed as it is written).
    let f = put(&mut fs, &root, "w.txt", "one");
    await_change(
        &sub,
        "a new file",
        |c| matches!(c, Change::Appeared { path, .. } | Change::Changed { path, .. } if *path == f),
    );
    // An atomic save arrives as a rename onto the file.
    let opened = save::load(&fs, &f);
    let Ok(opened) = opened else {
        panic!("load {opened:?}")
    };
    // Let the creation's events settle so they are not mistaken for the save's.
    std::thread::sleep(Duration::from_millis(200));
    sub.drain();
    assert!(save::save(&mut fs, &f, b"two", &opened.stamp, None).is_ok());
    await_change(&sub, "an atomic save", |c| {
        matches!(c, Change::Renamed { to, .. } if *to == f)
            || matches!(c, Change::Changed { path, .. } if *path == f)
    });
    // A removal.
    assert_eq!(fs.remove(&f), Ok(()));
    await_change(
        &sub,
        "a removal",
        |c| matches!(c, Change::Gone { path } if *path == f),
    );
    // A watch on a file reports that file alone.
    let g = put(&mut fs, &root, "g.txt", "g");
    std::thread::sleep(Duration::from_millis(200));
    let on_file = match fs.watch(&g) {
        Ok(sub) => sub,
        Err(e) => panic!("watch file: {e}"),
    };
    put(&mut fs, &root, "other.txt", "o");
    assert!(fs.write(&g, b"gg", WriteMode::Overwrite).is_ok());
    let seen = await_change(&on_file, "a change to the watched file", |c| c.concerns(&g));
    assert!(seen.iter().all(|c| c.concerns(&g)), "{seen:?}");
    // Dropping the subscription stops it: nothing more is delivered to it.
    drop(sub);
    put(&mut fs, &root, "after-drop.txt", "x");
}
