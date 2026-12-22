//! F15 against real files in a temporary directory: reading and writing back what was read
//! changes no mode, and setting one class changes only that class's read and write bits.

use std::os::unix::fs::PermissionsExt;

use alder_fileops::{Access, Path, Permissions, Properties};
use alder_fileops_gio::GioFs;

fn mode_of(path: &std::path::Path) -> u32 {
    std::fs::metadata(path)
        .map(|m| m.permissions().mode() & 0o7777)
        .unwrap_or(0)
}

#[test]
fn f15_on_real_files_every_mode_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("f");
    std::fs::write(&file, b"x").unwrap();
    let path = Path::parse(&file.to_string_lossy()).unwrap();
    let mut fs = GioFs::new();
    // A sample of every shape: plain, write-only, set-id, sticky, execute patterns.
    for mode in [
        0o644, 0o600, 0o666, 0o755, 0o200, 0o020, 0o4755, 0o2755, 0o1777, 0o710, 0o100, 0o000,
        0o421,
    ] {
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).unwrap();
        let before = mode_of(&file);
        let words = fs.details(&path).unwrap().permissions;
        fs.set_permissions(&path, &words).unwrap();
        assert_eq!(
            mode_of(&file),
            before,
            "mode {mode:o} changed on write-back"
        );
    }
}

#[test]
fn setting_one_class_changes_only_its_read_and_write_bits() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("f");
    std::fs::write(&file, b"x").unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o754)).unwrap();
    let path = Path::parse(&file.to_string_lossy()).unwrap();
    let mut fs = GioFs::new();
    let mut want: Permissions = fs.details(&path).unwrap().permissions;
    want.group = Access::None;
    fs.set_permissions(&path, &want).unwrap();
    assert_eq!(mode_of(&file), 0o714);
    want.others = Access::ReadWrite;
    fs.set_permissions(&path, &want).unwrap();
    assert_eq!(mode_of(&file), 0o716);
}

#[test]
fn a_folder_is_counted_and_measured() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    std::fs::write(dir.path().join("a"), b"12345").unwrap();
    std::fs::write(dir.path().join("sub/b"), b"123").unwrap();
    let path = Path::parse(&dir.path().to_string_lossy()).unwrap();
    let fs = GioFs::new();
    let info = fs.details(&path).unwrap();
    assert_eq!(info.items, Some(2));
    assert!(info.owned_by_me);
    assert!(fs.can_write(&path).unwrap());
    let total = fs
        .measure(&path, &alder_fileops::Cancel::new(), &mut |_| {})
        .unwrap();
    assert_eq!((total.items, total.bytes.bytes()), (3, 8));
}
