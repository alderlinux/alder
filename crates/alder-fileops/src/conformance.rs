//! One suite for every implementation of the ports (#326): [`MemFs`](crate::MemFs) runs it in
//! this crate's tests, the GIO adapter runs it on a temporary directory. Both must pass the same
//! checks, so the fake and the real thing cannot drift apart.
//!
//! Each suite takes `make`, which returns a fresh implementation and an existing, empty,
//! writable folder inside it (the "root" of the test), and returns `Err(reason)` on the first
//! disagreement, so a test asserts `Ok(())`. Suites check only what the port documentation
//! promises: nothing here depends on how an implementation stores things.
//!
//! What the suite cannot show is the adapter's named assumptions, listed in its crate
//! documentation: that `rename` is atomic on the filesystems Alder supports, that `fsync`
//! reaches the disk, what a gvfs backend does.

use std::fmt::Debug;
use std::time::Duration;

use alder_fileops_kernel::DeletePermit;

use crate::devices::{Device, DeviceEvent, DeviceId, DeviceKind, DeviceState, Devices, Secret};
use crate::servers::{
    CONNECT_TIMEOUT, ConnectError, ConnectId, Credentials, Keep, ServerAddress, ServerEvent,
    ServerKind, Servers, Trust, TrustKind, TrustQuestion,
};

use crate::recents::{Noted, Recents, RecentsChange, RecentsEvents, RecentsPolicy};
use crate::save::{self, SaveError};
use crate::{
    Access, Cancel, Change, Comparison, EntryKind, ExpiryPermit, FsError, Mtime, Name, Path,
    Properties, RenameMode, Subscription, Trash, Tree, Volumes, Watch, WriteMode,
};

pub use crate::archive_conformance::archive;
pub use crate::search_conformance::{Item as SearchItem, Outcome as SearchOutcome, search};

/// A suite's result: `Err` carries what disagreed.
pub type Verdict = Result<(), String>;

/// Runs every suite that every adapter passes today, each on a fresh implementation. The
/// contracts of #780 to #783 have their own suites ([`purging`], and the others as they land),
/// which the real adapter joins to this list when it implements them (#784).
///
/// `pause` waits the given time (a real
/// adapter delivers events asynchronously; [`MemFs`](crate::MemFs) at once), so this crate needs
/// no clock of its own: tests pass `std::thread::sleep`.
pub fn all<F, M, P>(make: M, pause: P) -> Verdict
where
    F: Tree + Trash + Volumes + Watch,
    M: Fn() -> (F, Path),
    P: Fn(Duration),
{
    listing(&make)?;
    reading_and_writing(&make)?;
    folders(&make)?;
    renaming(&make)?;
    removing(&make)?;
    comparing(&make)?;
    trashing(&make)?;
    volumes(&make)?;
    saving(&make)?;
    copying(&make)?;
    watching(&make, &pause)
}

// ---- helpers: nothing here panics ---------------------------------------------------------

fn check(condition: bool, what: &str) -> Verdict {
    if condition {
        Ok(())
    } else {
        Err(what.to_owned())
    }
}

fn same<T: PartialEq + Debug>(got: T, want: T, what: &str) -> Verdict {
    if got == want {
        Ok(())
    } else {
        Err(format!("{what}: got {got:?}, wanted {want:?}"))
    }
}

fn ok<T, E: Debug>(result: Result<T, E>, what: &str) -> Result<T, String> {
    result.map_err(|e| format!("{what}: {e:?}"))
}

/// The call must fail with exactly `want`.
fn refuses<T: Debug>(result: Result<T, FsError>, want: FsError, what: &str) -> Verdict {
    match result {
        Err(got) if got == want => Ok(()),
        other => Err(format!("{what}: wanted {want:?}, got {other:?}")),
    }
}

fn n(text: &str) -> Result<Name, String> {
    ok(Name::new(text), text)
}

fn put<T: Tree>(fs: &mut T, dir: &Path, name: &str, text: &str) -> Result<Path, String> {
    let path = dir.join(&n(name)?);
    ok(
        fs.write(&path, text.as_bytes(), WriteMode::CreateNew),
        &format!("fixture {path}"),
    )?;
    Ok(path)
}

fn dir<T: Tree>(fs: &mut T, parent: &Path, name: &str) -> Result<Path, String> {
    let path = parent.join(&n(name)?);
    ok(fs.create_folder(&path), &format!("fixture {path}"))?;
    Ok(path)
}

fn names<T: Tree>(fs: &T, dir: &Path) -> Result<Vec<String>, String> {
    let entries = ok(fs.list(dir), &format!("list {dir}"))?;
    Ok(entries.iter().map(|e| e.name.to_string()).collect())
}

fn text<T: Tree>(fs: &T, path: &Path) -> Result<String, String> {
    let bytes = ok(fs.read(path), &format!("read {path}"))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

// ---- the suites ---------------------------------------------------------------------------

pub fn listing<F: Tree, M: Fn() -> (F, Path)>(make: &M) -> Verdict {
    let (mut fs, root) = make();
    same(names(&fs, &root)?, Vec::new(), "a new folder is empty")?;
    put(&mut fs, &root, "b.txt", "bee")?;
    dir(&mut fs, &root, "a-folder")?;
    put(&mut fs, &root, "c.txt", "see you")?;
    same(
        names(&fs, &root)?,
        strings(&["a-folder", "b.txt", "c.txt"]),
        "ordered by name",
    )?;
    let entries = ok(fs.list(&root), "list")?;
    let kinds: Vec<EntryKind> = entries.iter().map(|e| e.kind).collect();
    same(
        kinds,
        vec![EntryKind::Folder, EntryKind::File, EntryKind::File],
        "kinds",
    )?;
    let sizes: Vec<u64> = entries.iter().skip(1).map(|e| e.size.bytes()).collect();
    same(sizes, vec![3, 7], "sizes")?;
    let b = root.join(&n("b.txt")?);
    let listed = entries.get(1).map(|e| e.stamp);
    same(
        fs.stat(&b).map(|e| e.stamp).ok(),
        listed,
        "stat and list agree on the stamp",
    )?;
    let missing = root.join(&n("nope")?);
    refuses(
        fs.list(&missing),
        FsError::NotFound(missing.clone()),
        "list of a missing folder",
    )?;
    refuses(
        fs.stat(&missing),
        FsError::NotFound(missing.clone()),
        "stat of a missing path",
    )?;
    refuses(
        fs.list(&b),
        FsError::NotAFolder(b.clone()),
        "list of a file",
    )?;
    refuses(fs.stat(&Path::root()), FsError::IsRoot, "stat of the root")
}

pub fn reading_and_writing<F: Tree, M: Fn() -> (F, Path)>(make: &M) -> Verdict {
    let (mut fs, root) = make();
    let path = root.join(&n("f.txt")?);
    ok(fs.write(&path, b"first", WriteMode::CreateNew), "create")?;
    same(text(&fs, &path)?, "first".to_owned(), "read back")?;
    refuses(
        fs.write(&path, b"x", WriteMode::CreateNew),
        FsError::Exists(path.clone()),
        "create over a file",
    )?;
    same(
        text(&fs, &path)?,
        "first".to_owned(),
        "a refused write changes nothing",
    )?;
    let before = ok(fs.stat(&path), "stat")?.stamp;
    let after = ok(
        fs.write(&path, b"second, longer", WriteMode::Overwrite),
        "overwrite",
    )?;
    same(
        text(&fs, &path)?,
        "second, longer".to_owned(),
        "overwritten",
    )?;
    same(after.id, before.id, "an overwrite keeps the identity")?;
    same(after.size.bytes(), 14, "the stamp has the new size")?;
    same(
        ok(fs.stat(&path), "stat")?.stamp.id,
        before.id,
        "stat keeps the identity",
    )?;
    let other = root.join(&n("g.txt")?);
    ok(
        fs.write(&other, b"g", WriteMode::Overwrite),
        "overwrite creates",
    )?;
    let empty = root.join(&n("empty")?);
    ok(fs.write(&empty, b"", WriteMode::CreateNew), "empty file")?;
    same(fs.read(&empty), Ok(Vec::new()), "an empty file reads empty")?;
    let folder = dir(&mut fs, &root, "d")?;
    refuses(
        fs.read(&folder),
        FsError::NotAFile(folder.clone()),
        "read of a folder",
    )?;
    refuses(
        fs.write(&folder, b"x", WriteMode::Overwrite),
        FsError::NotAFile(folder.clone()),
        "write over a folder",
    )?;
    let lost_dir = root.join(&n("no-such-folder")?);
    refuses(
        fs.write(&lost_dir.join(&n("x")?), b"x", WriteMode::CreateNew),
        FsError::NotFound(lost_dir.clone()),
        "write below a missing folder",
    )?;
    let below_file = fs.write(&path.join(&n("x")?), b"x", WriteMode::CreateNew);
    check(
        matches!(
            below_file,
            Err(FsError::NotAFolder(_) | FsError::NotFound(_))
        ),
        "write below a file is refused",
    )?;
    let absent = root.join(&n("absent")?);
    refuses(
        fs.read(&absent),
        FsError::NotFound(absent.clone()),
        "read of a missing file",
    )?;
    same(fs.sync(&path), Ok(()), "sync")?;
    refuses(
        fs.sync(&absent),
        FsError::NotFound(absent),
        "sync of a missing file",
    )
}

pub fn folders<F: Tree, M: Fn() -> (F, Path)>(make: &M) -> Verdict {
    let (mut fs, root) = make();
    let a = root.join(&n("a")?);
    let made = ok(fs.create_folder(&a), "create_folder")?;
    same(
        (made.name.to_string(), made.kind),
        ("a".to_owned(), EntryKind::Folder),
        "the new entry",
    )?;
    refuses(
        fs.create_folder(&a),
        FsError::Exists(a.clone()),
        "create_folder twice",
    )?;
    let missing = root.join(&n("x")?);
    refuses(
        fs.create_folder(&missing.join(&n("y")?)),
        FsError::NotFound(missing),
        "create_folder below a missing folder",
    )?;
    let file = put(&mut fs, &root, "f", "1")?;
    refuses(
        fs.create_folder(&file),
        FsError::Exists(file.clone()),
        "create_folder over a file",
    )?;
    let below = fs.create_folder(&file.join(&n("z")?));
    check(
        matches!(below, Err(FsError::NotAFolder(_) | FsError::NotFound(_))),
        "create_folder below a file is refused",
    )
}

pub fn renaming<F: Tree, M: Fn() -> (F, Path)>(make: &M) -> Verdict {
    let (mut fs, root) = make();
    let a = put(&mut fs, &root, "a.txt", "alpha")?;
    let before = ok(fs.stat(&a), "stat")?.stamp;
    let b = root.join(&n("b.txt")?);
    let after = ok(fs.rename(&a, &b, RenameMode::NoReplace), "rename")?;
    same(
        (after.id, after.size, after.mtime),
        (before.id, before.size, before.mtime),
        "a rename keeps identity, size and time",
    )?;
    same(
        names(&fs, &root)?,
        strings(&["b.txt"]),
        "only the new name is listed",
    )?;
    refuses(
        fs.stat(&a),
        FsError::NotFound(a.clone()),
        "the old name is gone",
    )?;
    let d = dir(&mut fs, &root, "d")?;
    let moved = d.join(&n("moved.txt")?);
    ok(
        fs.rename(&b, &moved, RenameMode::NoReplace),
        "move into a folder",
    )?;
    same(text(&fs, &moved)?, "alpha".to_owned(), "moved content")?;
    ok(
        fs.rename(&moved, &moved, RenameMode::NoReplace),
        "rename to itself",
    )?;
    same(
        text(&fs, &moved)?,
        "alpha".to_owned(),
        "rename to itself changes nothing",
    )?;
    let c = put(&mut fs, &root, "c.txt", "see")?;
    refuses(
        fs.rename(&c, &moved, RenameMode::NoReplace),
        FsError::Exists(moved.clone()),
        "NoReplace",
    )?;
    same(
        text(&fs, &c)?,
        "see".to_owned(),
        "a refused rename changes nothing",
    )?;
    ok(
        fs.rename(&c, &moved, RenameMode::ReplaceFile),
        "ReplaceFile",
    )?;
    same(text(&fs, &moved)?, "see".to_owned(), "replaced")?;
    refuses(
        fs.stat(&c),
        FsError::NotFound(c.clone()),
        "the source of a replace is gone",
    )?;
    let e = dir(&mut fs, &root, "e")?;
    let f = put(&mut fs, &root, "f.txt", "ef")?;
    refuses(
        fs.rename(&f, &e, RenameMode::ReplaceFile),
        FsError::NotAFile(e.clone()),
        "a folder is never replaced",
    )?;
    let g = dir(&mut fs, &root, "g")?;
    refuses(
        fs.rename(&g, &f, RenameMode::ReplaceFile),
        FsError::Exists(f.clone()),
        "a folder never replaces",
    )?;
    put(&mut fs, &e, "inside", "in")?;
    let deep = dir(&mut fs, &e, "deep")?;
    let into_itself = fs.rename(&e, &deep.join(&n("e")?), RenameMode::NoReplace);
    check(
        matches!(into_itself, Err(FsError::IntoItself(_))),
        "a folder into itself",
    )?;
    let e2 = root.join(&n("e2")?);
    ok(fs.rename(&e, &e2, RenameMode::NoReplace), "rename a folder")?;
    same(
        names(&fs, &e2)?,
        strings(&["deep", "inside"]),
        "a folder takes its contents",
    )?;
    let ghost = root.join(&n("ghost")?);
    refuses(
        fs.rename(&ghost, &root.join(&n("h")?), RenameMode::NoReplace),
        FsError::NotFound(ghost),
        "rename of a missing source",
    )?;
    let nodir = root.join(&n("nodir")?);
    refuses(
        fs.rename(&f, &nodir.join(&n("h")?), RenameMode::NoReplace),
        FsError::NotFound(nodir),
        "rename into a missing folder",
    )?;
    refuses(
        fs.rename(&Path::root(), &root.join(&n("r")?), RenameMode::NoReplace),
        FsError::IsRoot,
        "rename of the root",
    )
}

pub fn removing<F: Tree, M: Fn() -> (F, Path)>(make: &M) -> Verdict {
    let (mut fs, root) = make();
    let f = put(&mut fs, &root, "f", "1")?;
    same(fs.remove(&f), Ok(()), "remove a file")?;
    refuses(fs.stat(&f), FsError::NotFound(f.clone()), "it is gone")?;
    refuses(fs.remove(&f), FsError::NotFound(f.clone()), "remove twice")?;
    let d = dir(&mut fs, &root, "d")?;
    let x = put(&mut fs, &d, "x", "1")?;
    refuses(
        fs.remove(&d),
        FsError::NotEmpty(d.clone()),
        "remove a folder with something in it",
    )?;
    same(
        names(&fs, &d)?,
        strings(&["x"]),
        "a refused remove changes nothing",
    )?;
    same(fs.remove(&x), Ok(()), "remove the file")?;
    same(fs.remove(&d), Ok(()), "remove the empty folder")?;
    refuses(fs.remove(&Path::root()), FsError::IsRoot, "remove the root")
}

pub fn comparing<F: Tree, M: Fn() -> (F, Path)>(make: &M) -> Verdict {
    let (mut fs, root) = make();
    let a = put(&mut fs, &root, "a", "same bytes")?;
    let b = put(&mut fs, &root, "b", "same bytes")?;
    let c = put(&mut fs, &root, "c", "other bytes")?;
    let d = put(&mut fs, &root, "d", "same byteX")?;
    same(fs.compare(&a, &b), Ok(Comparison::Identical), "same bytes")?;
    same(fs.compare(&a, &c), Ok(Comparison::Different), "other bytes")?;
    same(
        fs.compare(&a, &d),
        Ok(Comparison::Different),
        "one byte apart",
    )?;
    same(fs.compare(&a, &a), Ok(Comparison::Identical), "with itself")?;
    let folder = dir(&mut fs, &root, "folder")?;
    refuses(
        fs.compare(&a, &folder),
        FsError::NotAFile(folder),
        "compare with a folder",
    )?;
    let gone = root.join(&n("gone")?);
    refuses(
        fs.compare(&a, &gone),
        FsError::NotFound(gone),
        "compare with a missing file",
    )
}

pub fn trashing<F: Tree + Trash, M: Fn() -> (F, Path)>(make: &M) -> Verdict {
    let (mut fs, root) = make();
    let start = ok(fs.count(), "count")?;
    let held = start.saturating_add(1);
    let f = put(&mut fs, &root, "doomed.txt", "bye")?;
    let before = ok(fs.stat(&f), "stat")?.stamp;
    let item = ok(fs.trash(&f), "trash")?;
    same(
        item.original.clone(),
        f.clone(),
        "the item remembers where it was",
    )?;
    same(item.kind, EntryKind::File, "the item's kind")?;
    refuses(
        fs.stat(&f),
        FsError::NotFound(f.clone()),
        "it left its place",
    )?;
    same(fs.count(), Ok(held), "one more in the Trash")?;
    check(
        ok(fs.items(), "items")?.iter().any(|i| i.id == item.id),
        "listed in the Trash",
    )?;
    same(fs.restore(item.id), Ok(f.clone()), "restore")?;
    same(text(&fs, &f)?, "bye".to_owned(), "restored content")?;
    let after = ok(fs.stat(&f), "stat")?.stamp;
    same(
        (after.id, after.size, after.mtime),
        (before.id, before.size, before.mtime),
        "the same file comes back",
    )?;
    same(fs.count(), Ok(start), "the Trash is as it was")?;
    refuses(
        fs.restore(item.id),
        FsError::NotInTrash(item.id),
        "restore twice",
    )?;
    let d = dir(&mut fs, &root, "folder")?;
    put(&mut fs, &d, "inner", "i")?;
    let item = ok(fs.trash(&d), "trash a folder")?;
    same(item.kind, EntryKind::Folder, "a folder's kind")?;
    refuses(fs.stat(&d), FsError::NotFound(d.clone()), "the folder left")?;
    dir(&mut fs, &root, "folder")?;
    refuses(
        fs.restore(item.id),
        FsError::Exists(d.clone()),
        "restore onto a taken place",
    )?;
    same(fs.count(), Ok(held), "the item stays in the Trash")?;
    same(fs.remove(&d), Ok(()), "clear the place")?;
    same(fs.restore(item.id), Ok(d.clone()), "restore a folder")?;
    same(
        text(&fs, &d.join(&n("inner")?))?,
        "i".to_owned(),
        "with everything inside",
    )?;
    let ghost = root.join(&n("ghost")?);
    refuses(
        fs.trash(&ghost).map(|_| ()),
        FsError::NotFound(ghost),
        "trash of a missing path",
    )?;
    refuses(
        fs.trash(&Path::root()).map(|_| ()),
        FsError::IsRoot,
        "trash of the root",
    )
}

/// The Trash page's operations (#780), not yet in [`all`]: purge, empty, restore elsewhere and the expiry permit.
pub fn purging<F: Tree + Trash, M: Fn() -> (F, Path)>(make: &M) -> Verdict {
    let permit = DeletePermit::confirmed();
    let (mut fs, root) = make();
    let start = ok(fs.count(), "count")?;

    // Purge removes one item for good.
    let a = put(&mut fs, &root, "a.txt", "a")?;
    let item = ok(fs.trash(&a), "trash")?;
    same(fs.count(), Ok(start.saturating_add(1)), "one more")?;
    same(fs.purge(item.id, permit), Ok(()), "purge")?;
    check(
        !ok(fs.items(), "items")?.iter().any(|i| i.id == item.id),
        "purged items are not listed",
    )?;
    same(fs.count(), Ok(start), "the Trash is as it was")?;
    refuses(
        fs.restore(item.id),
        FsError::NotInTrash(item.id),
        "restore after purge",
    )?;
    refuses(
        fs.purge(item.id, permit),
        FsError::NotInTrash(item.id),
        "purge twice",
    )?;
    refuses(
        fs.stat(&a),
        FsError::NotFound(a.clone()),
        "and it is not back",
    )?;

    // Restore elsewhere keeps the name, in the folder the caller names.
    let x = put(&mut fs, &root, "x.txt", "first")?;
    let first = ok(fs.trash(&x), "trash x")?;
    let dst = dir(&mut fs, &root, "dst")?;
    let landed = dst.join(&n("x.txt")?);
    same(
        fs.restore_to(first.id, &dst),
        Ok(landed.clone()),
        "restore_to",
    )?;
    same(text(&fs, &landed)?, "first".to_owned(), "its content")?;
    refuses(
        fs.stat(&x),
        FsError::NotFound(x.clone()),
        "not at the old place",
    )?;
    same(fs.count(), Ok(start), "it left the Trash")?;
    refuses(
        fs.restore_to(first.id, &dst),
        FsError::NotInTrash(first.id),
        "restore_to twice",
    )?;

    // A taken name changes nothing.
    let x = put(&mut fs, &root, "x.txt", "second")?;
    let second = ok(fs.trash(&x), "trash x again")?;
    refuses(
        fs.restore_to(second.id, &dst),
        FsError::Exists(landed.clone()),
        "restore_to onto a taken name",
    )?;
    same(
        text(&fs, &landed)?,
        "first".to_owned(),
        "the file there is untouched",
    )?;
    same(
        fs.count(),
        Ok(start.saturating_add(1)),
        "the item stays in the Trash",
    )?;
    let ghost = root.join(&n("ghost")?);
    refuses(
        fs.restore_to(second.id, &ghost),
        FsError::NotFound(ghost),
        "restore_to a missing folder",
    )?;
    refuses(
        fs.restore_to(second.id, &landed),
        FsError::NotAFolder(landed.clone()),
        "restore_to a file",
    )?;
    same(fs.count(), Ok(start.saturating_add(1)), "still there")?;

    // Expiry: a permit exists only for an item past 30 days.
    check(
        ExpiryPermit::for_item(&second, second.deleted).is_none(),
        "no expiry permit for an item trashed just now",
    )?;
    let later = Mtime::new(
        second
            .deleted
            .millis()
            .saturating_add(crate::TRASH_DAYS * 86_400_000),
    );
    let Some(expiry) = ExpiryPermit::for_item(&second, later) else {
        return Err("an item 30 days old is expired".to_owned());
    };
    same(fs.purge_expired(expiry), Ok(()), "purge_expired")?;
    same(fs.count(), Ok(start), "expired item is gone")?;
    refuses(
        fs.purge_expired(expiry),
        FsError::NotInTrash(second.id),
        "purge_expired twice",
    )?;

    // Empty leaves nothing.
    for name in ["e1", "e2", "e3"] {
        let p = put(&mut fs, &root, name, name)?;
        ok(fs.trash(&p), "trash")?;
    }
    same(fs.empty(permit), Ok(()), "empty")?;
    same(fs.count(), Ok(0), "empty leaves the Trash empty")?;
    same(fs.empty(permit), Ok(()), "emptying an empty Trash")
}

/// An entry's details and permissions (#781), not yet in [`all`].
pub fn details<F: Tree + Properties, M: Fn() -> (F, Path)>(make: &M) -> Verdict {
    let (mut fs, root) = make();
    let a = put(&mut fs, &root, "a.txt", "hello")?;
    let d = dir(&mut fs, &root, "d")?;
    put(&mut fs, &d, "one.txt", "12345")?;
    let inner = dir(&mut fs, &d, "inner")?;
    put(&mut fs, &inner, "two.txt", "123")?;

    let info = ok(fs.details(&a), "details of a file")?;
    same(
        info.mime.as_str().to_owned(),
        "text/plain".to_owned(),
        "a text file's type",
    )?;
    same(info.size.bytes(), 5, "its size")?;
    same(info.items, None, "a file has no items")?;
    check(info.modified.is_some(), "a modification time")?;
    check(info.owned_by_me, "the person owns what they made")?;
    check(
        !info.owner.is_empty() && !info.group.is_empty(),
        "owner and group by name",
    )?;
    check(
        info.permissions.owner == Access::ReadWrite,
        "the owner of a new file reads and writes it",
    )?;
    let folder = ok(fs.details(&d), "details of a folder")?;
    same(
        folder.mime.as_str().to_owned(),
        "inode/directory".to_owned(),
        "a folder's type",
    )?;
    same(folder.items, Some(2), "items directly inside, not below")?;
    check(!folder.permissions.runs_as_program, "a folder does not run")?;
    let ghost = root.join(&n("ghost")?);
    refuses(
        fs.details(&ghost).map(|_| ()),
        FsError::NotFound(ghost.clone()),
        "details of a missing path",
    )?;

    // Reading and writing back what was read changes nothing.
    ok(
        fs.set_permissions(&a, &info.permissions),
        "set the same permissions",
    )?;
    same(
        ok(fs.details(&a), "details")?.permissions,
        info.permissions,
        "unchanged",
    )?;

    // Changing one class changes that class.
    let mut want = info.permissions;
    want.owner = Access::ReadOnly;
    ok(fs.set_permissions(&a, &want), "make it read only")?;
    same(
        ok(fs.details(&a), "details")?.permissions.owner,
        Access::ReadOnly,
        "read only reads back",
    )?;
    want.owner = Access::ReadWrite;
    want.runs_as_program = true;
    ok(fs.set_permissions(&a, &want), "allow running")?;
    check(
        ok(fs.details(&a), "details")?.permissions.runs_as_program,
        "runs as a program reads back",
    )?;
    refuses(
        fs.set_permissions(&ghost, &info.permissions),
        FsError::NotFound(ghost),
        "set_permissions of a missing path",
    )?;

    // Writing in a folder.
    same(
        fs.can_write(&root),
        Ok(true),
        "the test's folder takes new items",
    )?;
    refuses(
        fs.can_write(&a),
        FsError::NotAFolder(a.clone()),
        "can_write of a file",
    )?;

    // Measuring: everything below, reported as it goes, and cancellable.
    let mut seen = Vec::new();
    let total = ok(
        fs.measure(&d, &Cancel::new(), &mut |m| seen.push(m)),
        "measure",
    )?;
    same(total.bytes.bytes(), 8, "bytes of everything inside")?;
    same(total.items, 3, "entries inside (two files and a folder)")?;
    check(
        seen.last().is_some_and(|last| *last == total),
        "the last report is the total",
    )?;
    let cancel = Cancel::new();
    cancel.cancel();
    same(
        fs.measure(&d, &cancel, &mut |_| {}),
        Err(FsError::Interrupted),
        "a cancelled measure stops",
    )?;
    refuses(
        fs.measure(&a, &Cancel::new(), &mut |_| {}).map(|_| ()),
        FsError::NotAFolder(a),
        "measure of a file",
    )
}

/// What a device suite needs from the world: devices that come and go. [`MemFs`](crate::MemFs)
/// does it directly; an adapter replays a recorded sequence of the desktop's own events.
pub trait Stage {
    /// A drive with one file, `hello.txt`, containing `hello`, plugged in and not mounted; with
    /// `password`, mounting asks for it first.
    fn plug_drive(&mut self, label: &str, password: Option<&str>) -> DeviceId;
    /// A phone that is locked, with one file below its mount.
    fn plug_phone(&mut self, label: &str) -> DeviceId;
    fn unlock(&mut self, id: DeviceId);
    fn pull_out(&mut self, id: DeviceId);
    /// Work is, or is no longer, in flight on the device (a job machine writing to it).
    fn set_busy(&mut self, id: DeviceId, busy: bool);
}

fn find(fs: &impl Devices, id: DeviceId) -> Result<Device, String> {
    ok(fs.devices(), "devices")?
        .into_iter()
        .find(|d| d.id == id)
        .ok_or_else(|| format!("device {} is not listed", id.get()))
}

fn mount_of(device: &Device) -> Option<Path> {
    match &device.state {
        DeviceState::Mounted { mount, .. } => Some(mount.clone()),
        DeviceState::NotMounted
        | DeviceState::Mounting
        | DeviceState::Locked
        | DeviceState::Unmounting
        | DeviceState::SafeToRemove => None,
    }
}

/// Devices (#782), not yet in [`all`]: plugged in and not mounted, mounting, a password, a phone
/// that is locked and then unlocks by itself, eject and `SafeToRemove`, and a device pulled out.
pub fn devices<F, M>(make: M) -> Verdict
where
    F: Tree + Devices + Volumes + Stage,
    M: Fn() -> (F, Path),
{
    let (mut fs, _root) = make();
    let feed = ok(fs.subscribe(), "subscribe")?;

    // Plugged in, not mounted: listed, with no volume.
    let stick = fs.plug_drive("STICK", None);
    let listed = find(&fs, stick)?;
    same(
        listed.state.clone(),
        DeviceState::NotMounted,
        "a new drive is not mounted",
    )?;
    same(listed.kind, DeviceKind::Drive, "its kind")?;
    check(
        !ok(fs.volumes(), "volumes")?
            .iter()
            .any(|v| v.label.as_str() == "STICK"),
        "volumes() is the mounted subset only",
    )?;
    let events = feed.drain();
    check(
        matches!(events.first(), Some(DeviceEvent::Added(d)) if d.id == stick),
        "plugging in is an Added event",
    )?;

    // Mount: the files appear, the volume is listed, events say Mounting then Mounted.
    ok(fs.mount(stick), "mount")?;
    let mount = mount_of(&find(&fs, stick)?).ok_or("mounted devices say where")?;
    same(
        text(&fs, &mount.join(&n("hello.txt")?))?,
        "hello".to_owned(),
        "the drive's files are under its mount",
    )?;
    check(
        ok(fs.volumes(), "volumes")?
            .iter()
            .any(|v| v.mount == mount),
        "a mounted device is in volumes()",
    )?;
    let states: Vec<DeviceState> = feed
        .drain()
        .into_iter()
        .filter_map(|e| match e {
            DeviceEvent::Changed(d) if d.id == stick => Some(d.state),
            DeviceEvent::Changed(_) | DeviceEvent::Added(_) | DeviceEvent::Removed { .. } => None,
        })
        .collect();
    check(
        matches!(
            states.as_slice(),
            [DeviceState::Mounting, DeviceState::Mounted { .. }]
        ),
        "Mounting then Mounted",
    )?;
    same(
        fs.mount(stick),
        Ok(()),
        "mounting a mounted device does nothing",
    )?;

    // Eject: SafeToRemove, nothing reachable, volume gone.
    ok(Devices::eject(&mut fs, stick), "eject")?;
    same(
        find(&fs, stick)?.state,
        DeviceState::SafeToRemove,
        "safe to remove",
    )?;
    refuses(
        fs.stat(&mount.join(&n("hello.txt")?)).map(|_| ()),
        FsError::NotFound(mount.join(&n("hello.txt")?)),
        "nothing below the mount after eject",
    )?;
    check(
        !ok(fs.volumes(), "volumes")?
            .iter()
            .any(|v| v.mount == mount),
        "an ejected device is not in volumes()",
    )?;
    feed.drain();

    // Busy: work in flight, or an unsynced write, refuses eject.
    let busy = fs.plug_drive("BUSY", None);
    ok(fs.mount(busy), "mount")?;
    fs.set_busy(busy, true);
    refuses(
        Devices::eject(&mut fs, busy),
        FsError::DeviceBusy(busy),
        "eject with work in flight",
    )?;
    check(mount_of(&find(&fs, busy)?).is_some(), "it stays mounted")?;
    fs.set_busy(busy, false);
    let busy_mount = mount_of(&find(&fs, busy)?).ok_or("mounted")?;
    let fresh = busy_mount.join(&n("new.txt")?);
    ok(fs.write(&fresh, b"x", WriteMode::CreateNew), "write")?;
    refuses(
        Devices::eject(&mut fs, busy),
        FsError::DeviceBusy(busy),
        "eject with an unsynced write",
    )?;
    ok(fs.sync(&fresh), "sync")?;
    same(Devices::eject(&mut fs, busy), Ok(()), "eject once synced")?;

    // A password.
    let locked = fs.plug_drive("SECRET", Some("open sesame"));
    refuses(
        fs.mount(locked),
        FsError::NeedsPassword(locked),
        "mount asks for a password",
    )?;
    refuses(
        fs.mount_with(locked, &Secret::new("wrong")),
        FsError::WrongPassword(locked),
        "a wrong password asks again",
    )?;
    same(
        find(&fs, locked)?.state,
        DeviceState::NotMounted,
        "still not mounted",
    )?;
    same(
        fs.mount_with(locked, &Secret::new("open sesame")),
        Ok(()),
        "the right password mounts",
    )?;

    // A phone: locked, then mounted by itself.
    let phone = fs.plug_phone("Pixel");
    same(
        find(&fs, phone)?.state,
        DeviceState::Locked,
        "a new phone is locked",
    )?;
    refuses(
        fs.mount(phone),
        FsError::DeviceLocked(phone),
        "a locked phone does not mount",
    )?;
    feed.drain();
    fs.unlock(phone);
    check(
        mount_of(&find(&fs, phone)?).is_some(),
        "unlocking mounts it, nothing polled",
    )?;
    check(
        feed.drain().iter().any(|e| matches!(e, DeviceEvent::Changed(d) if d.id == phone && matches!(d.state, DeviceState::Mounted { .. }))),
        "and says so as an event",
    )?;

    // Pulled out while mounted.
    let phone_mount = mount_of(&find(&fs, phone)?).ok_or("mounted")?;
    let file = phone_mount.join(&n("photo.jpg")?);
    ok(fs.stat(&file), "the phone's file is there")?;
    fs.pull_out(phone);
    check(
        feed.drain()
            .iter()
            .any(|e| matches!(e, DeviceEvent::Removed { id, was_mounted: true } if *id == phone)),
        "Removed with was_mounted",
    )?;
    refuses(
        fs.stat(&file).map(|_| ()),
        FsError::NotFound(file),
        "every path below the mount is gone",
    )?;
    refuses(
        fs.mount(phone),
        FsError::NoSuchDevice(phone),
        "a pulled device is unknown",
    )
}

/// The network a server suite needs: servers that exist, and time and trouble.
pub trait NetStage {
    /// A server on the network at `address`, found by discovery, asking for `credentials` if
    /// given, answering unless `online` is false.
    fn offer(&mut self, name: &str, address: &str, credentials: Option<(&str, &str)>, online: bool);
    /// Time passes (the fake's clock; an adapter replays).
    fn advance(&mut self, by: std::time::Duration);
    /// The connection at `place` drops.
    fn drop_connection(&mut self, place: &Path);
    /// The server at `address` (offered already) now shows this identity: a host key or a
    /// certificate the system does not trust. Showing another one later is a change.
    fn show_identity(&mut self, address: &str, kind: crate::TrustKind, fingerprint: &str);
}

fn addr(text: &str) -> Result<ServerAddress, String> {
    ok(ServerAddress::parse(text), text)
}

fn creds(user: &str, password: &str) -> Credentials {
    Credentials {
        user: user.to_owned(),
        domain: None,
        password: Secret::new(password),
    }
}

fn ended(events: &[ServerEvent], id: ConnectId) -> Vec<&ServerEvent> {
    events
        .iter()
        .filter(|e| match e {
            ServerEvent::Connected { id: i, .. } | ServerEvent::Failed { id: i, .. } => *i == id,
            ServerEvent::Found(_)
            | ServerEvent::Gone(_)
            | ServerEvent::NeedsCredentials { .. }
            | ServerEvent::NeedsTrust { .. }
            | ServerEvent::Disconnected { .. }
            | ServerEvent::Lost { .. } => false,
        })
        .collect()
}

/// Network places (#783), not yet in [`all`]: a server that answers, one that asks for a
/// password (wrong, then right), one that does not answer (within 20 seconds), a cancel, a
/// connection that is lost and comes back, bookmarks and recent addresses.
pub fn servers<F, M>(make: M) -> Verdict
where
    F: Tree + Servers + NetStage,
    M: Fn() -> (F, Path),
{
    let (mut fs, _root) = make();
    let feed = ok(fs.subscribe(), "subscribe")?;
    fs.offer("NAS", "smb://nas.local", None, true);
    fs.offer("Pi", "sftp://pi.local", Some(("rowan", "pw")), true);
    fs.offer("Off", "nfs://off.local", None, false);

    // A server that answers.
    let nas = addr("smb://nas.local/Photos")?;
    let id = ok(fs.connect(&nas, true), "connect")?;
    let events = feed.drain();
    let place = match ended(&events, id).as_slice() {
        [ServerEvent::Connected { place, .. }] => place.clone(),
        other => return Err(format!("a plain server connects at once: {other:?}")),
    };
    ok(fs.list(&place), "the place can be listed")?;
    let rows = ok(fs.servers(), "servers")?;
    check(
        rows.iter().any(|r| {
            r.address == nas
                && matches!(&r.kind, ServerKind::Connected { place: p } if *p == place)
                && r.bookmarked
                && r.reachable
        }),
        "connected, bookmarked and reachable",
    )?;
    same(ok(fs.recent(), "recent")?, vec![nas.clone()], "recent")?;

    // A password: wrong, asks again; then right.
    let pi = addr("sftp://rowan@pi.local/home")?;
    let id = ok(fs.connect(&pi, false), "connect")?;
    check(
        feed.drain().iter().any(
            |e| matches!(e, ServerEvent::NeedsCredentials { id: i, again: false, .. } if *i == id),
        ),
        "asks for credentials",
    )?;
    ok(fs.answer(id, creds("rowan", "nope"), Keep::Never), "answer")?;
    let events = feed.drain();
    check(
        events.iter().any(
            |e| matches!(e, ServerEvent::NeedsCredentials { id: i, again: true, .. } if *i == id),
        ),
        "wrong credentials ask again, and are not Unreachable",
    )?;
    check(
        ended(&events, id).is_empty(),
        "and the connect has not ended",
    )?;
    ok(fs.answer(id, creds("rowan", "pw"), Keep::Session), "answer")?;
    let events = feed.drain();
    check(
        matches!(
            ended(&events, id).as_slice(),
            [ServerEvent::Connected { .. }]
        ),
        "the right credentials connect",
    )?;
    refuses(
        fs.answer(id, creds("rowan", "pw"), Keep::Never),
        FsError::NoSuchConnection(id),
        "an ended connect is not waiting",
    )?;

    // Three wrong answers end as WrongCredentials.
    let again = addr("sftp://pi.local:2222/x")?;
    fs.offer("Pi2", "sftp://pi.local:2222", Some(("rowan", "pw")), true);
    let id = ok(fs.connect(&again, false), "connect")?;
    for _ in 0..3 {
        ok(fs.answer(id, creds("rowan", "bad"), Keep::Never), "answer")?;
    }
    check(
        matches!(
            ended(&feed.drain(), id).as_slice(),
            [ServerEvent::Failed {
                error: ConnectError::WrongCredentials,
                ..
            }]
        ),
        "three wrong answers end as WrongCredentials",
    )?;

    // A server that does not answer: nothing at 19.9 s, Unreachable by 20 s.
    let off = addr("nfs://off.local/share")?;
    let id = ok(fs.connect(&off, false), "connect")?;
    fs.advance(CONNECT_TIMEOUT.saturating_sub(std::time::Duration::from_millis(100)));
    check(
        ended(&feed.drain(), id).is_empty(),
        "still trying at 19.9 s",
    )?;
    fs.advance(std::time::Duration::from_millis(100));
    check(
        matches!(
            ended(&feed.drain(), id).as_slice(),
            [ServerEvent::Failed { error: ConnectError::Unreachable { tried, after }, .. }]
                if *tried == off && *after <= CONNECT_TIMEOUT
        ),
        "Unreachable within 20 seconds",
    )?;

    // A connect that is cancelled ends once, as Cancelled.
    let id = ok(fs.connect(&off, false), "connect")?;
    ok(fs.cancel(id), "cancel")?;
    fs.advance(CONNECT_TIMEOUT.saturating_mul(2));
    check(
        matches!(
            ended(&feed.drain(), id).as_slice(),
            [ServerEvent::Failed {
                error: ConnectError::Cancelled,
                ..
            }]
        ),
        "a cancelled connect ends once, as Cancelled",
    )?;
    refuses(fs.cancel(id), FsError::NoSuchConnection(id), "cancel twice")?;

    // A connection that is lost: Lost, then Disconnected below it, then back.
    ok(fs.list(&place), "listed before")?;
    fs.drop_connection(&place);
    check(
        feed.drain()
            .iter()
            .any(|e| matches!(e, ServerEvent::Lost { place: p, .. } if *p == place)),
        "Lost",
    )?;
    refuses(
        fs.list(&place).map(|_| ()),
        FsError::Disconnected(place.clone()),
        "listing a lost place",
    )?;
    let id = ok(fs.reconnect(&place), "reconnect")?;
    check(
        matches!(ended(&feed.drain(), id).as_slice(), [ServerEvent::Connected { place: p, .. }] if *p == place),
        "reconnect connects to the same place",
    )?;
    ok(fs.list(&place), "listed again")?;

    // Disconnect, forget, and the recent list's bound.
    ok(fs.disconnect(&place), "disconnect")?;
    check(
        feed.drain()
            .iter()
            .any(|e| matches!(e, ServerEvent::Disconnected { place: p } if *p == place)),
        "Disconnected",
    )?;
    ok(fs.forget(&nas), "forget")?;
    check(
        !ok(fs.servers(), "servers")?
            .iter()
            .any(|r| r.address == nas && r.bookmarked),
        "a forgotten server is not bookmarked",
    )?;
    for i in 0..(crate::servers::RECENT_LIMIT + 3) {
        let host = format!("h{i}.local");
        fs.offer(&host, &format!("smb://{host}"), None, true);
        ok(
            fs.connect(&addr(&format!("smb://{host}/s"))?, false),
            "connect",
        )?;
    }
    let recent = ok(fs.recent(), "recent")?;
    same(
        recent.len(),
        crate::servers::RECENT_LIMIT,
        "recent is bounded",
    )?;
    same(
        recent.first().map(|a| a.host().to_owned()),
        Some(format!("h{}.local", crate::servers::RECENT_LIMIT + 2)),
        "newest first",
    )?;
    trust_questions(make)
}

fn asked_trust(events: &[ServerEvent], id: ConnectId) -> Option<TrustQuestion> {
    events.iter().find_map(|e| match e {
        ServerEvent::NeedsTrust { id: i, question } if *i == id => Some(question.clone()),
        ServerEvent::Found(_)
        | ServerEvent::Gone(_)
        | ServerEvent::NeedsTrust { .. }
        | ServerEvent::NeedsCredentials { .. }
        | ServerEvent::Connected { .. }
        | ServerEvent::Failed { .. }
        | ServerEvent::Disconnected { .. }
        | ServerEvent::Lost { .. } => None,
    })
}

/// A server that cannot prove who it is (#850): the question comes first, `No` ends as
/// `NotTrusted`, `Always` is remembered and `Once` is not, a changed identity asks again and says
/// so, and with nobody subscribed the defaults apply.
fn trust_questions<F, M>(make: M) -> Verdict
where
    F: Tree + Servers + NetStage,
    M: Fn() -> (F, Path),
{
    let (mut fs, _root) = make();
    let feed = ok(fs.subscribe(), "subscribe")?;
    fs.offer("Key", "sftp://key.local", Some(("rowan", "pw")), true);
    fs.show_identity("sftp://key.local", TrustKind::HostKey, "SHA256:one");
    let key = addr("sftp://rowan@key.local/x")?;

    let id = ok(fs.connect(&key, false), "connect")?;
    let events = feed.drain();
    let question = asked_trust(&events, id).ok_or("a host key seen first asks")?;
    check(
        question.kind == TrustKind::HostKey
            && question.fingerprint == "SHA256:one"
            && !question.changed
            && question.host == "key.local",
        "the question names the host key and is not a change",
    )?;
    check(
        ended(&events, id).is_empty()
            && !events
                .iter()
                .any(|e| matches!(e, ServerEvent::NeedsCredentials { .. })),
        "nothing else happens before the answer, and no password is asked",
    )?;
    ok(fs.trust(id, Trust::No), "trust")?;
    check(
        matches!(
            ended(&feed.drain(), id).as_slice(),
            [ServerEvent::Failed {
                error: ConnectError::NotTrusted,
                ..
            }]
        ),
        "No ends as NotTrusted",
    )?;
    refuses(
        fs.trust(id, Trust::Once),
        FsError::NoSuchConnection(id),
        "an ended connect is not waiting for trust",
    )?;

    // Always is remembered: the next connect goes to the password.
    let id = ok(fs.connect(&key, false), "connect")?;
    check(
        asked_trust(&feed.drain(), id).is_some(),
        "No was not remembered",
    )?;
    ok(fs.trust(id, Trust::Always), "trust")?;
    check(
        feed.drain().iter().any(
            |e| matches!(e, ServerEvent::NeedsCredentials { id: i, again: false, .. } if *i == id),
        ),
        "after the answer the password is asked",
    )?;
    ok(fs.answer(id, creds("rowan", "pw"), Keep::Never), "answer")?;
    check(
        matches!(
            ended(&feed.drain(), id).as_slice(),
            [ServerEvent::Connected { .. }]
        ),
        "and the server connects",
    )?;
    let id = ok(fs.connect(&key, false), "connect")?;
    check(
        asked_trust(&feed.drain(), id).is_none(),
        "an identity said Always to is not asked again",
    )?;
    ok(fs.cancel(id), "cancel")?;
    feed.drain();

    // A changed identity asks again, and says so; Once is not remembered.
    fs.show_identity("sftp://key.local", TrustKind::HostKey, "SHA256:two");
    let id = ok(fs.connect(&key, false), "connect")?;
    let question = asked_trust(&feed.drain(), id).ok_or("a changed host key asks")?;
    check(
        question.changed && question.fingerprint == "SHA256:two",
        "the question says the identity changed",
    )?;
    ok(fs.trust(id, Trust::Once), "trust")?;
    ok(fs.cancel(id), "cancel")?;
    feed.drain();
    let id = ok(fs.connect(&key, false), "connect")?;
    check(
        asked_trust(&feed.drain(), id).is_some(),
        "Once is not remembered",
    )?;
    ok(fs.cancel(id), "cancel")?;

    // A certificate: asked as one.
    fs.offer("Dav", "https://dav.local", None, true);
    fs.show_identity("https://dav.local", TrustKind::Certificate, "AB:CD");
    let id = ok(fs.connect(&addr("https://dav.local/")?, false), "connect")?;
    let question = asked_trust(&feed.drain(), id).ok_or("a certificate asks")?;
    check(
        question.kind == TrustKind::Certificate,
        "a certificate is asked as one",
    )?;
    ok(fs.trust(id, Trust::Once), "trust")?;
    check(
        matches!(
            ended(&feed.drain(), id).as_slice(),
            [ServerEvent::Connected { .. }]
        ),
        "a server with no password connects once trusted",
    )?;

    // Nobody subscribed, so nobody to ask: a first-seen host key is accepted, a changed one and
    // a certificate are declined. Seen through `servers()`, since no event can be read.
    let (mut quiet, _root) = make();
    quiet.offer("Key", "sftp://key.local", None, true);
    quiet.show_identity("sftp://key.local", TrustKind::HostKey, "SHA256:one");
    quiet.offer("Dav", "https://dav.local", None, true);
    quiet.show_identity("https://dav.local", TrustKind::Certificate, "AB:CD");
    let connected = |fs: &F| -> Result<usize, String> {
        Ok(ok(fs.servers(), "servers")?
            .iter()
            .filter(|s| matches!(s.kind, ServerKind::Connected { .. }))
            .count())
    };
    let key = addr("sftp://key.local/x")?;
    ok(quiet.connect(&key, false), "connect")?;
    same(connected(&quiet)?, 1, "a first-seen host key is accepted")?;
    let place = match ok(quiet.servers(), "servers")?
        .first()
        .map(|s| s.kind.clone())
    {
        Some(ServerKind::Connected { place }) => place,
        other => return Err(format!("the host key's server is connected: {other:?}")),
    };
    ok(quiet.disconnect(&place), "disconnect")?;
    ok(quiet.connect(&key, false), "connect")?;
    same(connected(&quiet)?, 1, "and it is remembered")?;
    ok(quiet.disconnect(&place), "disconnect")?;
    quiet.show_identity("sftp://key.local", TrustKind::HostKey, "SHA256:two");
    ok(quiet.connect(&key, false), "connect")?;
    same(connected(&quiet)?, 0, "a changed host key is declined")?;
    ok(
        quiet.connect(&addr("https://dav.local/")?, false),
        "connect",
    )?;
    same(
        connected(&quiet)?,
        0,
        "an untrusted certificate is declined",
    )?;
    Ok(())
}

pub fn volumes<F: Tree + Volumes, M: Fn() -> (F, Path)>(make: &M) -> Verdict {
    let (fs, _root) = make();
    let listed = ok(fs.volumes(), "volumes")?;
    check(
        listed
            .windows(2)
            .all(|w| w.first().map(|a| a.id) < w.get(1).map(|b| b.id)),
        "volumes are ordered by id",
    )?;
    check(
        listed.iter().all(|v| v.free <= v.total),
        "free space is at most the total",
    )
}

pub fn saving<F: Tree, M: Fn() -> (F, Path)>(make: &M) -> Verdict {
    let (mut fs, root) = make();
    let path = put(&mut fs, &root, "doc.txt", "old")?;
    let opened = ok(save::load(&fs, &path), "load")?;
    same(opened.bytes.clone(), b"old".to_vec(), "loaded bytes")?;
    let saved = ok(
        save::save(&mut fs, &path, b"new", &opened.stamp, None),
        "save",
    )?;
    same(text(&fs, &path)?, "new".to_owned(), "saved")?;
    same(
        names(&fs, &root)?,
        strings(&["doc.txt"]),
        "no temporary file is left behind",
    )?;
    ok(
        fs.write(&path, b"theirs, longer", WriteMode::Overwrite),
        "somebody else writes",
    )?;
    let stale = save::save(&mut fs, &path, b"mine", &saved, None);
    check(
        matches!(stale, Err(SaveError::Changed { .. })),
        "a stale save is refused",
    )?;
    same(
        text(&fs, &path)?,
        "theirs, longer".to_owned(),
        "and writes nothing",
    )?;
    same(
        names(&fs, &root)?,
        strings(&["doc.txt"]),
        "and leaves nothing behind",
    )?;
    same(fs.remove(&path), Ok(()), "remove")?;
    let deleted = save::save(&mut fs, &path, b"x", &saved, None);
    check(
        matches!(deleted, Err(SaveError::Deleted)),
        "a save of a deleted file is refused",
    )?;
    let fresh = root.join(&n("fresh.txt")?);
    ok(save::save_new(&mut fs, &fresh, b"hello"), "save_new")?;
    let again = save::save_new(&mut fs, &fresh, b"again");
    check(
        matches!(again, Err(SaveError::Failed { .. })),
        "save_new never replaces",
    )?;
    same(
        text(&fs, &fresh)?,
        "hello".to_owned(),
        "the first one stays",
    )?;
    same(
        names(&fs, &root)?,
        strings(&["fresh.txt"]),
        "no temporary file is left behind",
    )
}

/// How many times a suite waits for an event that is promised to arrive, and for how long each
/// time: ten seconds in all.
const ATTEMPTS: u32 = 500;
const STEP: Duration = Duration::from_millis(20);

/// `Tree::copy` (#1163): streamed in chunks with progress, staged and renamed into place, whole
/// or absent, replacing only on request, cancellable without a trace.
pub fn copying<F: Tree, M: Fn() -> (F, Path)>(make: &M) -> Verdict {
    let (mut fs, root) = make();
    let chunk = ok(usize::try_from(crate::COPY_CHUNK), "chunk")?;
    let big = vec![b'x'; chunk.saturating_mul(2).saturating_add(7)];
    let from = root.join(&n("src")?);
    ok(fs.write(&from, &big, WriteMode::CreateNew), "fixture")?;
    let to = root.join(&n("dst")?);

    // The copy has the same bytes, is a new entry, leaves the source and no staged file, and
    // reports its progress in whole chunks up to the size.
    let mut seen = Vec::new();
    let stamp = ok(
        fs.copy(&from, &to, false, &mut |b| {
            seen.push(b.bytes());
            true
        }),
        "copy",
    )?;
    same(
        ok(fs.compare(&from, &to), "compare")?,
        Comparison::Identical,
        "same bytes",
    )?;
    let (a, b) = (ok(fs.stat(&from), "stat")?, ok(fs.stat(&to), "stat")?);
    check(a.stamp.id != b.stamp.id, "a copy is a new entry")?;
    same(b.stamp.id, stamp.id, "the stamp returned is the copy's")?;
    same(b.size, a.size, "size")?;
    same(b.mtime, a.mtime, "a copy keeps the modification time")?;
    check(
        seen.len() >= 3 && seen.is_sorted_by(|a, b| a < b),
        &format!("progress grows chunk by chunk: {seen:?}"),
    )?;
    same(
        seen.last().copied(),
        Some(a.size.bytes()),
        "progress ends at the size",
    )?;
    same(
        names(&fs, &root)?,
        strings(&["dst", "src"]),
        "no staged file is left",
    )?;

    // Nothing is replaced unless asked, and what is refused changes nothing.
    let small = put(&mut fs, &root, "small", "old")?;
    refuses(
        fs.copy(&from, &small, false, &mut |_| true),
        FsError::Exists(small.clone()),
        "no replace",
    )?;
    same(
        text(&fs, &small)?,
        "old".to_owned(),
        "the destination is as it was",
    )?;
    refuses(
        fs.copy(&from, &from, true, &mut |_| true),
        FsError::Exists(from.clone()),
        "onto itself",
    )?;
    let folder = dir(&mut fs, &root, "folder")?;
    refuses(
        fs.copy(&folder, &root.join(&n("x")?), false, &mut |_| true),
        FsError::NotAFile(folder.clone()),
        "a folder is not copied here",
    )?;
    refuses(
        fs.copy(&from, &folder, true, &mut |_| true),
        FsError::NotAFile(folder.clone()),
        "a folder is not replaced",
    )?;
    let gone = root.join(&n("gone")?);
    refuses(
        fs.copy(&gone, &root.join(&n("x")?), false, &mut |_| true),
        FsError::NotFound(gone.clone()),
        "a missing source",
    )?;
    let nowhere = root.join(&n("nowhere")?).join(&n("x")?);
    check(
        fs.copy(&from, &nowhere, false, &mut |_| true).is_err(),
        "a missing destination folder",
    )?;

    // A cancelled copy leaves no trace; a cancelled replacing copy leaves the old file.
    refuses(
        fs.copy(&from, &root.join(&n("cut")?), false, &mut |_| false),
        FsError::Interrupted,
        "cancel",
    )?;
    refuses(
        fs.copy(&from, &small, true, &mut |b| b.bytes() < 1),
        FsError::Interrupted,
        "cancel while replacing",
    )?;
    same(
        text(&fs, &small)?,
        "old".to_owned(),
        "old or new, whole: the old",
    )?;
    same(
        names(&fs, &root)?,
        strings(&["dst", "folder", "small", "src"]),
        "a cancelled copy leaves nothing",
    )?;

    // Replacing, when asked, ends with the whole new file.
    ok(fs.copy(&from, &small, true, &mut |_| true), "replace")?;
    same(
        ok(fs.compare(&from, &small), "compare")?,
        Comparison::Identical,
        "replaced",
    )?;
    same(
        names(&fs, &root)?,
        strings(&["dst", "folder", "small", "src"]),
        "no staged file after a replace",
    )
}

fn await_change<P: Fn(Duration)>(
    sub: &Subscription,
    pause: &P,
    what: &str,
    wanted: impl Fn(&Change) -> bool,
) -> Result<Vec<Change>, String> {
    let mut seen = Vec::new();
    for _ in 0..ATTEMPTS {
        for change in sub.drain() {
            let hit = wanted(&change);
            seen.push(change);
            if hit {
                return Ok(seen);
            }
        }
        pause(STEP);
    }
    Err(format!("no event for {what}; saw {seen:?}"))
}

pub fn watching<F: Tree + Watch, M: Fn() -> (F, Path), P: Fn(Duration)>(
    make: &M,
    pause: &P,
) -> Verdict {
    let (mut fs, root) = make();
    let ghost = root.join(&n("ghost")?);
    refuses(
        fs.watch(&ghost).map(|_| ()),
        FsError::NotFound(ghost),
        "watch of a missing place",
    )?;
    let sub = ok(fs.watch(&root), "watch")?;
    let f = put(&mut fs, &root, "w.txt", "one")?;
    await_change(
        &sub,
        pause,
        "a new file",
        |c| matches!(c, Change::Appeared { path, .. } | Change::Changed { path, .. } if *path == f),
    )?;
    let opened = ok(save::load(&fs, &f), "load")?;
    // Let the creation's events settle so they are not mistaken for the save's.
    pause(Duration::from_millis(200));
    sub.drain();
    ok(save::save(&mut fs, &f, b"two", &opened.stamp, None), "save")?;
    await_change(&sub, pause, "an atomic save", |c| {
        matches!(c, Change::Renamed { to, .. } if *to == f)
            || matches!(c, Change::Changed { path, .. } if *path == f)
    })?;
    same(fs.remove(&f), Ok(()), "remove")?;
    await_change(
        &sub,
        pause,
        "a removal",
        |c| matches!(c, Change::Gone { path } if *path == f),
    )?;
    // A watch on a file reports that file alone.
    let g = put(&mut fs, &root, "g.txt", "g")?;
    pause(Duration::from_millis(200));
    let on_file = ok(fs.watch(&g), "watch a file")?;
    put(&mut fs, &root, "other.txt", "o")?;
    ok(fs.write(&g, b"gg", WriteMode::Overwrite), "write")?;
    let seen = await_change(&on_file, pause, "a change to the watched file", |c| {
        c.concerns(&g)
    })?;
    check(
        seen.iter().all(|c| c.concerns(&g)),
        "a file's watch reports that file alone",
    )?;
    // Dropping the subscription stops it; the fixture goes on working.
    drop(sub);
    put(&mut fs, &root, "after-drop.txt", "x")?;
    Ok(())
}

// ---- Recents --------------------------------------------------------------------------------

fn app(id: &str) -> alder_domain::AppId {
    alder_domain::AppId::new(id)
}

fn pth(text: &str) -> Result<Path, String> {
    ok(Path::parse(text), text)
}

fn listed<R: Recents>(r: &R, limit: usize) -> Result<Vec<(String, u64, String)>, String> {
    let entries = ok(r.list(limit), "list")?;
    Ok(entries
        .iter()
        .map(|e| (e.path.to_string(), e.opened.millis(), e.app.to_string()))
        .collect())
}

fn triple(path: &str, opened: u64, by: &str) -> (String, u64, String) {
    (path.to_owned(), opened, by.to_owned())
}

fn await_recents<P: Fn(Duration)>(
    events: &RecentsEvents,
    pause: &P,
    what: &str,
    wanted: impl Fn(&RecentsChange) -> bool,
) -> Verdict {
    let mut seen = Vec::new();
    for _ in 0..ATTEMPTS {
        for change in events.drain() {
            let hit = wanted(&change);
            seen.push(change);
            if hit {
                return Ok(());
            }
        }
        pause(STEP);
    }
    Err(format!("no change for {what}; saw {seen:?}"))
}

/// The suite for [`Recents`]. `make` returns a fresh, empty list.
pub fn recents<R: Recents, M: Fn() -> R, P: Fn(Duration)>(make: M, pause: P) -> Verdict {
    let mut r = make();
    let (files, editor) = (app("dev.alderlinux.Files"), app("dev.alderlinux.Editor"));
    let keep = RecentsPolicy::keep_last(100);
    let (a, b, c) = (
        pth("/home/me/a.txt")?,
        pth("/home/me/b.txt")?,
        pth("/home/me/c.txt")?,
    );
    same(listed(&r, 10)?, Vec::new(), "a new list is empty")?;
    let events = ok(r.subscribe(), "subscribe")?;
    same(
        r.note_opened(&a, &files, Mtime::new(1000), &keep),
        Ok(Noted::Recorded),
        "note a",
    )?;
    await_recents(&events, &pause, "a noted file", |c| {
        *c == RecentsChange::Noted(a.clone())
    })?;
    same(
        r.note_opened(&b, &editor, Mtime::new(2000), &keep),
        Ok(Noted::Recorded),
        "note b",
    )?;
    same(
        listed(&r, 10)?,
        vec![
            triple("/home/me/b.txt", 2000, "dev.alderlinux.Editor"),
            triple("/home/me/a.txt", 1000, "dev.alderlinux.Files"),
        ],
        "newest first, with the app that opened it",
    )?;
    same(
        listed(&r, 1)?,
        vec![triple("/home/me/b.txt", 2000, "dev.alderlinux.Editor")],
        "a limit",
    )?;
    // Noting again keeps one entry, with the later time and the latest app.
    ok(
        r.note_opened(&a, &editor, Mtime::new(3000), &keep),
        "note a again",
    )?;
    same(
        listed(&r, 10)?,
        vec![
            triple("/home/me/a.txt", 3000, "dev.alderlinux.Editor"),
            triple("/home/me/b.txt", 2000, "dev.alderlinux.Editor"),
        ],
        "one entry per path",
    )?;
    ok(
        r.note_opened(&a, &editor, Mtime::new(500), &keep),
        "note a with an earlier time",
    )?;
    same(
        listed(&r, 10)?.first().map(|t| t.1),
        Some(3000),
        "an earlier time never moves an entry back",
    )?;
    // The policy: never under, how many, how long.
    let private = pth("/home/me/private")?;
    let secret = pth("/home/me/private/s.txt")?;
    let mut excluded = RecentsPolicy::keep_last(100);
    excluded.never_under.push(private);
    same(
        r.note_opened(&secret, &files, Mtime::new(4000), &excluded),
        Ok(Noted::Skipped),
        "never under",
    )?;
    same(listed(&r, 10)?.len(), 2, "a skipped path is not recorded")?;
    ok(
        r.note_opened(&c, &files, Mtime::new(5000), &RecentsPolicy::keep_last(2)),
        "note with keep 2",
    )?;
    same(
        listed(&r, 10)?,
        vec![
            triple("/home/me/c.txt", 5000, "dev.alderlinux.Files"),
            triple("/home/me/a.txt", 3000, "dev.alderlinux.Editor"),
        ],
        "the oldest go first",
    )?;
    // From here only the states that hold `b` can announce it: drop what is still queued.
    events.drain();
    let mut aged = RecentsPolicy::keep_last(100);
    aged.max_age = Some(1500);
    ok(
        r.note_opened(&b, &files, Mtime::new(6000), &aged),
        "note with an age limit",
    )?;
    same(
        listed(&r, 10)?,
        vec![
            triple("/home/me/b.txt", 6000, "dev.alderlinux.Files"),
            triple("/home/me/c.txt", 5000, "dev.alderlinux.Files"),
        ],
        "entries older than the limit go",
    )?;
    // Forget and clear. A subscriber may see only the states the file passes through that it
    // reads (an entry added and removed before it looks produces no event), so wait until it has
    // seen `b` before `b` goes: then `Forgotten(b)` is promised, whatever the timing.
    await_recents(&events, &pause, "a noted file", |c| {
        *c == RecentsChange::Noted(b.clone())
    })?;
    same(r.forget(&b), Ok(()), "forget")?;
    await_recents(&events, &pause, "a forgotten file", |c| {
        *c == RecentsChange::Forgotten(b.clone())
    })?;
    same(
        r.forget(&b),
        Ok(()),
        "forgetting an absent entry is not an error",
    )?;
    same(
        listed(&r, 10)?,
        vec![triple("/home/me/c.txt", 5000, "dev.alderlinux.Files")],
        "forgotten",
    )?;
    same(r.clear(), Ok(()), "clear")?;
    await_recents(&events, &pause, "a cleared list", |ch| {
        *ch == RecentsChange::Cleared || *ch == RecentsChange::Forgotten(c.clone())
    })?;
    same(listed(&r, 10)?, Vec::new(), "cleared")
}
