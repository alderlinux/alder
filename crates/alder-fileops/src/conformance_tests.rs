//! `MemFs` passes the shared suite, so the fake agrees with the contract the adapters are held to.

use crate::conformance;
use crate::{MemFs, Path, Tree};

fn make() -> (MemFs, Path) {
    let mut fs = MemFs::new();
    let root = Path::parse("/work").unwrap();
    fs.create_folder(&root).unwrap();
    (fs, root)
}

#[test]
fn memfs_passes_the_shared_suite() {
    assert_eq!(conformance::all(make, std::thread::sleep), Ok(()));
}

#[test]
fn memrecents_passes_the_shared_suite() {
    assert_eq!(
        conformance::recents(crate::MemRecents::new, std::thread::sleep),
        Ok(())
    );
}

#[test]
fn memfs_passes_the_trash_page_suite() {
    assert_eq!(conformance::purging(&make), Ok(()));
}

#[test]
fn memfs_passes_the_details_suite() {
    assert_eq!(conformance::details(&make), Ok(()));
}
