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
