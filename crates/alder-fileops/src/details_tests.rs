//! Details and permissions (#781): the mode rules and F15, and the `MemFs` side of the port.

use crate::details::{MODE_MASK, Permissions};
use crate::{
    Access, Cancel, FileSpec, FsError, Measured, MemFs, Mtime, Path, Properties, Size, Tree,
};

fn p(text: &str) -> Path {
    Path::parse(text).unwrap()
}

const CLASSES: [(u32, u32); 3] = [(6, 0o4000), (3, 0o2000), (0, 0o1000)];

fn class_of(perm: &Permissions, i: usize) -> Access {
    [perm.owner, perm.group, perm.others][i]
}

fn with_class(perm: &Permissions, i: usize, word: Access) -> Permissions {
    let mut out = *perm;
    match i {
        0 => out.owner = word,
        1 => out.group = word,
        _ => out.others = word,
    }
    out
}

/// F15, first half: for every mode (all 4096, as a file and as a folder), writing back what was
/// read leaves the mode as it was.
#[test]
fn f15_permissions_round_trip() {
    for mode in 0..=MODE_MASK {
        for is_folder in [false, true] {
            let words = Permissions::from_mode(mode, is_folder);
            assert_eq!(
                words.apply_to(mode, is_folder),
                mode,
                "mode {mode:o} (folder: {is_folder})"
            );
        }
    }
}

/// F15, second half: setting one class's word changes only that class's read and write bits, and
/// the file type bits never change; a class that is not special reads back as what was set.
#[test]
fn f15_setting_an_access_changes_only_that_classs_read_and_write_bits() {
    for mode in 0..=MODE_MASK {
        for is_folder in [false, true] {
            let now = Permissions::from_mode(mode, is_folder);
            for (i, (shift, special)) in CLASSES.into_iter().enumerate() {
                for word in [Access::ReadWrite, Access::ReadOnly, Access::None] {
                    let after = with_class(&now, i, word).apply_to(mode | 0o170000, is_folder);
                    let changed = (after ^ (mode | 0o170000)) & 0o177777;
                    let allowed = 0o6 << shift;
                    assert_eq!(
                        changed & !allowed,
                        0,
                        "mode {mode:o}, class {i}, {word:?}: touched more than read and write"
                    );
                    assert_eq!(after & 0o170000, 0o170000, "the file type is kept");
                    let back = Permissions::from_mode(after & MODE_MASK, is_folder);
                    // A class with a set-id or sticky bit still says Other afterwards.
                    if mode & special == 0 {
                        assert_eq!(class_of(&back, i), word, "mode {mode:o}, class {i}");
                    }
                    for j in (0..3).filter(|j| *j != i) {
                        assert_eq!(class_of(&back, j), class_of(&now, j), "another class moved");
                    }
                }
            }
        }
    }
}

#[test]
fn what_the_words_cannot_say_is_other_and_stays() {
    // Write without read, set-user-id, sticky.
    for mode in [0o200, 0o4755, 0o1777, 0o2755, 0o020] {
        let words = Permissions::from_mode(mode, false);
        assert!(
            [words.owner, words.group, words.others]
                .iter()
                .any(|a| matches!(a, Access::Other(_))),
            "{mode:o}"
        );
        assert_eq!(words.apply_to(mode, false), mode);
    }
    assert_eq!(
        Permissions::from_mode(0o644, false).owner,
        Access::ReadWrite
    );
    assert_eq!(Permissions::from_mode(0o644, false).group, Access::ReadOnly);
    assert_eq!(Permissions::from_mode(0o600, false).others, Access::None);
}

#[test]
fn running_as_a_program_sets_execute_where_it_can_be_read() {
    let mode = 0o640;
    let mut perm = Permissions::from_mode(mode, false);
    assert!(!perm.runs_as_program);
    perm.runs_as_program = true;
    assert_eq!(perm.apply_to(mode, false), 0o750);
    let mut off = Permissions::from_mode(0o755, false);
    assert!(off.runs_as_program);
    off.runs_as_program = false;
    assert_eq!(off.apply_to(0o755, false), 0o644);
    // A folder never runs: the flag is ignored.
    let mut dir = Permissions::from_mode(0o755, true);
    dir.runs_as_program = false;
    assert_eq!(dir.apply_to(0o755, true), 0o755);
}

fn fixture() -> MemFs {
    MemFs::build()
        .file(
            "/h/notes.txt",
            FileSpec::text("hello").modified(Mtime::new(5)),
        )
        .file("/h/d/a.txt", FileSpec::text("12345"))
        .file("/h/d/sub/b.txt", FileSpec::text("123"))
        .file("/h/theirs.txt", FileSpec::text("t"))
        .owned_by("/h/theirs.txt", "root", "root")
        .folder("/h/phone")
        .read_only("/h/phone")
        .file("/h/old.txt", FileSpec::text("o"))
        .times("/h/old.txt", None, None)
        .finish()
        .unwrap()
}

#[test]
fn details_say_what_the_dialog_shows() {
    let fs = fixture();
    let d = fs.details(&p("/h/notes.txt")).unwrap();
    assert_eq!(d.mime.as_str(), "text/plain");
    assert_eq!(d.size, Size::new(5));
    assert_eq!(d.items, None);
    assert_eq!(d.modified, Some(Mtime::new(5)));
    assert!(d.owned_by_me);
    assert_eq!((d.owner.as_str(), d.group.as_str()), ("me", "me"));
    assert_eq!(d.permissions.owner, Access::ReadWrite);
    assert_eq!(d.permissions.others, Access::ReadOnly);
    let folder = fs.details(&p("/h/d")).unwrap();
    assert_eq!(folder.items, Some(2));
    assert_eq!(folder.mime.as_str(), "inode/directory");
    let old = fs.details(&p("/h/old.txt")).unwrap();
    assert_eq!((old.created, old.opened), (None, None));
    assert_eq!(fs.details(&Path::root()), Err(FsError::IsRoot));
}

#[test]
fn only_the_owner_changes_permissions_and_only_what_differs() {
    let mut fs = fixture();
    let theirs = p("/h/theirs.txt");
    let mut want = fs.details(&theirs).unwrap().permissions;
    want.others = Access::None;
    assert_eq!(
        fs.set_permissions(&theirs, &want),
        Err(FsError::PermissionDenied(theirs.clone()))
    );
    let mine = p("/h/notes.txt");
    let before = fs.effects_applied();
    let same = fs.details(&mine).unwrap().permissions;
    fs.set_permissions(&mine, &same).unwrap();
    assert_eq!(
        fs.effects_applied(),
        before,
        "nothing differs, nothing is done"
    );
    want.others = Access::None;
    fs.set_permissions(&mine, &want).unwrap();
    assert_eq!(fs.details(&mine).unwrap().permissions.others, Access::None);
    assert_eq!(
        fs.details(&mine).unwrap().owner,
        "me",
        "the owner never changes"
    );
}

#[test]
fn a_read_only_place_takes_no_new_items() {
    let fs = fixture();
    assert_eq!(fs.can_write(&p("/h/d")), Ok(true));
    assert_eq!(fs.can_write(&p("/h/phone")), Ok(false));
    assert_eq!(
        fs.can_write(&p("/h/missing")),
        Err(FsError::NotFound(p("/h/missing")))
    );
}

#[test]
fn measuring_reports_as_it_goes_and_stops_when_cancelled() {
    let fs = fixture();
    let mut seen: Vec<Measured> = Vec::new();
    let total = fs
        .measure(&p("/h/d"), &Cancel::new(), &mut |m| seen.push(m))
        .unwrap();
    assert_eq!((total.items, total.bytes), (3, Size::new(8)));
    assert!(seen.windows(2).all(|w| w[0].items <= w[1].items));
    let cancel = Cancel::new();
    let flag = cancel.clone();
    let mut calls = 0;
    let result = fs.measure(&p("/h/d"), &cancel, &mut |_| {
        calls += 1;
        flag.cancel();
    });
    assert_eq!(result, Err(FsError::Interrupted));
    assert_eq!(calls, 1);
    // An empty folder still reports once.
    let empty = MemFs::build().folder("/e").finish().unwrap();
    let mut n = 0;
    empty
        .measure(&p("/e"), &Cancel::new(), &mut |_| n += 1)
        .unwrap();
    assert_eq!(n, 1);
    let _ = fs.stat(&p("/h")).unwrap();
}
