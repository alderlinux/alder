//! A lost place makes every call below it answer `Disconnected`, through the real adapter.

use alder_fileops::{FsError, Path, Tree};
use alder_fileops_gio::GioFs;

#[test]
fn listing_below_a_lost_place_is_disconnected_and_elsewhere_is_not() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("share")).unwrap();
    std::fs::create_dir(dir.path().join("other")).unwrap();
    let share = Path::parse(&dir.path().join("share").to_string_lossy()).unwrap();
    let other = Path::parse(&dir.path().join("other").to_string_lossy()).unwrap();
    let mut fs = GioFs::new();
    assert!(fs.list(&share).is_ok());
    fs.lost_places().mark(&share);
    assert_eq!(
        fs.list(&share).map(|_| ()),
        Err(FsError::Disconnected(share.clone()))
    );
    assert_eq!(
        fs.stat(&share).map(|_| ()),
        Err(FsError::Disconnected(share.clone()))
    );
    assert_eq!(
        fs.create_folder(&share.join(&alder_fileops::Name::new("n").unwrap()))
            .map(|_| ()),
        Err(FsError::Disconnected(share.clone()))
    );
    assert!(fs.list(&other).is_ok());
    fs.lost_places().clear(&share);
    assert!(fs.list(&share).is_ok());
}
