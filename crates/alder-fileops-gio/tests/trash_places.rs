//! Whose Trash an item is in, read from the Trash directories on disk.

use alder_fileops::{DeletePermit, GroveName, Path, Trash, TrashPlace};
use alder_fileops_gio::GioFs;

fn put(trash: &std::path::Path, name: &str, original: &str) {
    std::fs::create_dir_all(trash.join("files")).unwrap();
    std::fs::create_dir_all(trash.join("info")).unwrap();
    std::fs::write(trash.join("files").join(name), b"x").unwrap();
    std::fs::write(
        trash.join("info").join(format!("{name}.trashinfo")),
        format!("[Trash Info]\nPath={original}\nDeletionDate=2026-12-01T10:00:00\n"),
    )
    .unwrap();
}

#[test]
fn an_item_says_whether_it_is_the_computers_or_a_groves() {
    let dir = tempfile::tempdir().unwrap();
    let groves = dir.path().join("Groves");
    put(&dir.path().join("home-trash"), "a.txt", "/home/me/a.txt");
    put(
        &groves.join("rust/.local/share/Trash"),
        "b.rs",
        "/home/me/Groves/rust/b.rs",
    );
    // A folder that is not a valid grove name is not a grove.
    put(&groves.join("not a grove!/.local/share/Trash"), "c", "/x/c");
    let mut fs = GioFs::with_home_trash(dir.path().join("home-trash")).with_groves_root(groves);
    let items = fs.items().unwrap();
    let place = |name: &str| {
        items
            .iter()
            .find(|i| i.original.name().is_some_and(|n| n.as_str() == name))
            .map(|i| i.place.clone())
    };
    assert_eq!(place("a.txt"), Some(TrashPlace::Computer));
    assert_eq!(
        place("b.rs"),
        Some(TrashPlace::Grove(GroveName::parse("rust").unwrap()))
    );
    assert_eq!(place("c"), None);
    // Emptying clears every Trash it can see, the grove's included.
    fs.empty(DeletePermit::confirmed()).unwrap();
    assert_eq!(fs.count(), Ok(0));
    let _ = Path::root();
}
