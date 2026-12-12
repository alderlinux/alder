mod common;

use std::os::unix::fs::{MetadataExt, PermissionsExt};

use alder_config::conformance::{FAST, NAME, SIZE};
use alder_config::{ConfigStore, SourceInfo, StoreError, Value, Written};
use common::*;

#[test]
fn the_real_store_passes_the_conformance_suite() {
    suite().unwrap();
}

#[test]
fn three_layers_resolve_highest_first() {
    let d = Disk::new();
    put(
        &d.image.join("conformance.toml"),
        "size = 2\nname = \"image\"\n[speed]\nfast = true\n",
    );
    put(&d.admin.join("conformance.toml"), "name = \"admin\"\n");
    put(&d.file(), "size = 9\n");
    let (c, diags) = d.store.get(schema());
    assert!(diags.is_empty(), "{diags:?}");
    assert_eq!(
        (c.int(&SIZE), c.text(&NAME).as_str(), c.bool(&FAST)),
        (9, "admin", true)
    );
}

#[test]
fn a_missing_folder_is_created_private() {
    let d = Disk::new();
    assert_eq!(
        d.store.set(schema(), &SIZE, Value::Int(4)),
        Ok(Written::Changed)
    );
    let mode = std::fs::metadata(&d.user).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700);
    assert_eq!(
        std::fs::read_to_string(d.file()).unwrap().trim(),
        "size = 4"
    );
}

#[test]
fn permissions_are_kept() {
    let d = Disk::new();
    put(&d.file(), "size = 3\n");
    std::fs::set_permissions(d.file(), std::fs::Permissions::from_mode(0o600)).unwrap();
    d.store.set(schema(), &SIZE, Value::Int(4)).unwrap();
    assert_eq!(
        std::fs::metadata(d.file()).unwrap().permissions().mode() & 0o777,
        0o600
    );
    // No temporary file is left behind.
    let names: Vec<_> = std::fs::read_dir(&d.user).unwrap().flatten().collect();
    assert_eq!(names.len(), 1);
}

#[test]
fn two_stores_setting_different_keys_both_land() {
    let d = Disk::new();
    let other = d.another_store();
    let mine = d.store.clone();
    let t = std::thread::spawn(move || {
        for i in 0..25 {
            other
                .set(schema(), &NAME, Value::Text(format!("n{i}")))
                .unwrap();
        }
    });
    for i in 0..25 {
        mine.set(schema(), &SIZE, Value::Int(i % 10 + 1)).unwrap();
        mine.set(schema(), &FAST, Value::Bool(i % 2 == 0)).unwrap();
    }
    t.join().unwrap();
    let (c, diags) = d.store.get(schema());
    assert!(diags.is_empty(), "{diags:?}");
    assert_eq!(c.text(&NAME), "n24");
    assert_eq!(c.int(&SIZE), 24 % 10 + 1);
    assert!(c.bool(&FAST));
}

#[test]
fn a_link_stays_and_the_write_lands_on_its_target() {
    let d = Disk::new();
    let repo = d.root().join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::create_dir_all(&d.user).unwrap();
    let real = repo.join("conformance.toml");
    std::fs::write(&real, "# in my repository\nsize = 3\n").unwrap();
    std::os::unix::fs::symlink(&real, d.file()).unwrap();
    let before = std::fs::symlink_metadata(d.file()).unwrap();
    assert!(matches!(
        d.store.source(schema()),
        SourceInfo::Link { writable: true, .. }
    ));
    assert_eq!(
        d.store.set(schema(), &SIZE, Value::Int(4)),
        Ok(Written::Changed)
    );
    let after = std::fs::symlink_metadata(d.file()).unwrap();
    assert!(after.file_type().is_symlink());
    assert_eq!((before.ino(), before.dev()), (after.ino(), after.dev()));
    assert_eq!(std::fs::read_link(d.file()).unwrap(), real);
    assert_eq!(
        std::fs::read_to_string(&real).unwrap(),
        "# in my repository\nsize = 4\n"
    );
}

#[test]
fn a_folder_that_is_a_link_is_written_through() {
    let d = Disk::new();
    let repo = d.root().join("repo/alder");
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::write(repo.join("conformance.toml"), "size = 3\n").unwrap();
    std::os::unix::fs::symlink(&repo, &d.user).unwrap();
    d.store.set(schema(), &SIZE, Value::Int(5)).unwrap();
    assert!(
        std::fs::symlink_metadata(&d.user)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(
        std::fs::read_to_string(repo.join("conformance.toml")).unwrap(),
        "size = 5\n"
    );
    // And a file that is not yet in the linked folder is created there.
    d.store.set(schema(), &NAME, Value::text("x2")).unwrap();
    assert!(
        std::fs::read_to_string(repo.join("conformance.toml"))
            .unwrap()
            .contains("x2")
    );
}

#[test]
fn a_link_to_a_read_only_file_is_managed_and_nothing_is_written() {
    if is_root() {
        eprintln!("skipped: root can write a read-only file");
        return;
    }
    let d = Disk::new();
    let store = d.root().join("store");
    std::fs::create_dir_all(&store).unwrap();
    std::fs::create_dir_all(&d.user).unwrap();
    let real = store.join("conformance.toml");
    std::fs::write(&real, "size = 3\n").unwrap();
    std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o444)).unwrap();
    std::os::unix::fs::symlink(&real, d.file()).unwrap();
    let r = d.store.set(schema(), &SIZE, Value::Int(4));
    assert!(matches!(r, Err(StoreError::Managed { .. })), "{r:?}");
    assert_eq!(std::fs::read_to_string(&real).unwrap(), "size = 3\n");
    assert_eq!(std::fs::read_link(d.file()).unwrap(), real);
    assert_eq!(
        std::fs::read_dir(&store).unwrap().count(),
        1,
        "no temporary file"
    );
}

#[test]
fn a_link_into_a_read_only_folder_is_managed() {
    if is_root() {
        eprintln!("skipped: root can write a read-only folder");
        return;
    }
    let d = Disk::new();
    let store = d.root().join("store");
    std::fs::create_dir_all(&store).unwrap();
    std::fs::create_dir_all(&d.user).unwrap();
    let real = store.join("conformance.toml");
    std::fs::write(&real, "size = 3\n").unwrap();
    std::fs::set_permissions(&store, std::fs::Permissions::from_mode(0o555)).unwrap();
    std::os::unix::fs::symlink(&real, d.file()).unwrap();
    let r = d.store.set(schema(), &SIZE, Value::Int(4));
    assert!(matches!(r, Err(StoreError::Managed { .. })), "{r:?}");
    assert_eq!(std::fs::read_to_string(&real).unwrap(), "size = 3\n");
}

#[test]
fn a_dangling_link_is_managed_not_filled_in() {
    let d = Disk::new();
    std::fs::create_dir_all(&d.user).unwrap();
    let nowhere = d.root().join("nowhere/conformance.toml");
    std::os::unix::fs::symlink(&nowhere, d.file()).unwrap();
    let r = d.store.set(schema(), &SIZE, Value::Int(4));
    assert!(matches!(r, Err(StoreError::Managed { .. })), "{r:?}");
    assert!(!d.root().join("nowhere").exists());
    assert!(matches!(
        d.store.source(schema()),
        SourceInfo::Managed { .. }
    ));
    let (c, _) = d.store.get(schema());
    assert_eq!(c.int(&SIZE), 5, "a dangling link is no file");
}

#[test]
fn a_plain_read_only_file_is_unwritable() {
    if is_root() {
        return;
    }
    let d = Disk::new();
    put(&d.file(), "size = 3\n");
    std::fs::set_permissions(d.file(), std::fs::Permissions::from_mode(0o444)).unwrap();
    let r = d.store.set(schema(), &SIZE, Value::Int(4));
    assert!(matches!(r, Err(StoreError::Unwritable(_))), "{r:?}");
}
