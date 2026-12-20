//! The shared conformance suite, on a temporary directory.

use alder_fileops::Path;
use alder_fileops::conformance;
use alder_fileops_gio::GioFs;

thread_local! {
    /// The directories of this test thread; they are removed when the thread ends.
    static DIRS: std::cell::RefCell<Vec<tempfile::TempDir>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// A fresh adapter and an empty folder, removed when the test thread ends.
fn make() -> (GioFs, Path) {
    let dir = tempfile::Builder::new()
        .prefix("alder-fileops-gio-")
        .tempdir()
        .unwrap_or_else(|e| panic!("tempdir: {e}"));
    let dir_path = dir.path().to_path_buf();
    let path = Path::parse(&dir.path().join("root").to_string_lossy())
        .unwrap_or_else(|e| panic!("path: {e}"));
    if let Err(e) = std::fs::create_dir(dir.path().join("root")) {
        panic!("root: {e}");
    }
    DIRS.with(|dirs| dirs.borrow_mut().push(dir));
    // The Trash lives beside the test directory, on the same filesystem, away from the user's.
    let trash = dir_path.join("trash");
    (GioFs::with_home_trash(trash), path)
}

#[test]
fn the_adapter_passes_the_shared_suite() {
    assert_eq!(conformance::all(make, std::thread::sleep), Ok(()));
}

#[test]
fn the_adapter_passes_the_trash_page_suite() {
    assert_eq!(conformance::purging(&make), Ok(()));
}

#[test]
fn the_adapter_passes_the_details_suite() {
    assert_eq!(conformance::details(&make), Ok(()));
}

mod modes {
    use super::make;
    use alder_fileops::save::{load, save};
    use alder_fileops::{Path, Tree, WriteMode};
    use std::os::unix::fs::PermissionsExt;

    fn mode(path: &std::path::Path) -> u32 {
        std::fs::symlink_metadata(path)
            .map(|m| m.permissions().mode() & 0o7777)
            .unwrap_or(0)
    }

    fn open_mode(path: &Path) -> std::path::PathBuf {
        std::path::PathBuf::from(path.to_string())
    }

    /// A save keeps `0600`, `0755` and the set-id modes, and leaves nothing behind.
    #[test]
    fn a_save_keeps_the_mode_of_the_file() {
        for wanted in [0o600, 0o755, 0o4755, 0o2755, 0o640, 0o400 | 0o200] {
            let (mut fs, root) = make();
            let path = root.join(&alder_fileops::Name::new("f").unwrap());
            fs.write(&path, b"old", WriteMode::CreateNew).unwrap();
            let real = open_mode(&path);
            std::fs::set_permissions(&real, std::fs::Permissions::from_mode(wanted)).unwrap();
            assert_eq!(mode(&real), wanted, "set up {wanted:o}");
            let opened = load(&fs, &path).unwrap();
            save(&mut fs, &path, b"new", &opened.stamp, None).unwrap();
            assert_eq!(std::fs::read(&real).unwrap(), b"new");
            assert_eq!(mode(&real), wanted, "a save of {wanted:o} kept the mode");
            let left: Vec<_> = std::fs::read_dir(real.parent().unwrap()).unwrap().collect();
            assert_eq!(left.len(), 1, "no temporary file is left");
        }
    }

    /// The temporary file is never wider than the file it replaces, from creation on.
    #[test]
    fn the_temporary_file_is_made_private_and_never_wider() {
        let (mut fs, root) = make();
        let path = root.join(&alder_fileops::Name::new("secret").unwrap());
        fs.write(&path, b"token", WriteMode::CreateNew).unwrap();
        let real = open_mode(&path);
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o600)).unwrap();
        let temp = root.join(&alder_fileops::Name::new("tmp").unwrap());
        fs.create_like(&temp, b"new", &path).unwrap();
        assert_eq!(mode(&open_mode(&temp)), 0o600);
        // A file that is not there to copy the mode from is refused, and nothing is created.
        let gone = root.join(&alder_fileops::Name::new("gone").unwrap());
        let other = root.join(&alder_fileops::Name::new("other").unwrap());
        assert!(fs.create_like(&other, b"x", &gone).is_err());
        assert!(!open_mode(&other).exists());
        // An occupied name is refused and the file there is untouched.
        assert!(fs.create_like(&temp, b"x", &path).is_err());
        assert_eq!(std::fs::read(open_mode(&temp)).unwrap(), b"new");
    }

    /// A save keeps extended attributes where the filesystem has them.
    #[test]
    fn a_save_keeps_extended_attributes_where_the_volume_has_them() {
        let (mut fs, root) = make();
        let path = root.join(&alder_fileops::Name::new("tagged").unwrap());
        fs.write(&path, b"old", WriteMode::CreateNew).unwrap();
        use gio::prelude::*;
        let file = gio::File::for_path(open_mode(&path));
        let set = file.set_attribute_string(
            "xattr::alder.test",
            "kept",
            gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS,
            gio::Cancellable::NONE,
        );
        if set.is_err() {
            // The temporary directory's filesystem has no user attributes: nothing to prove here.
            return;
        }
        let opened = load(&fs, &path).unwrap();
        save(&mut fs, &path, b"new", &opened.stamp, None).unwrap();
        let info = gio::File::for_path(open_mode(&path))
            .query_info(
                "xattr::*",
                gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS,
                gio::Cancellable::NONE,
            )
            .unwrap();
        assert_eq!(
            info.attribute_string("xattr::alder.test").as_deref(),
            Some("kept")
        );
    }
}
