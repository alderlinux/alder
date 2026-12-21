//! An installed system's `/home` is a link to `var/home` (#1146): first writes must still work,
//! and links the person keeps must still be respected.

mod common;

use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;

use alder_config::conformance::{SCHEMA, SIZE};
use alder_config::{Area, ConfigStore, Schema, SourceInfo, StoreError, Value, Written};
use common::*;

/// An area in a folder of its own, as an app's is (`apps/<name>.toml`).
const NESTED: Schema = Schema {
    area: Area::new("apps/conformance"),
    ..SCHEMA
};

/// `var/home/test/.config`, reached through `home -> var/home`, and a store over `alder` in it.
fn installed() -> (Disk, PathBuf) {
    let mut d = Disk::new();
    let root = d.root().to_owned();
    std::fs::create_dir_all(root.join("var/home/test/.config")).unwrap();
    std::fs::remove_dir(root.join("home")).unwrap();
    symlink("var/home", root.join("home")).unwrap();
    d.user = root.join("home/test/.config/alder");
    d.store = d.another_store();
    let real = root.join("var/home/test/.config/alder");
    (d, real)
}

#[test]
fn the_first_write_lands_whatever_folders_are_missing() {
    for (schema, made) in [(&SCHEMA, ""), (&NESTED, ""), (&NESTED, "alder")] {
        let (d, _) = installed();
        if !made.is_empty() {
            std::fs::create_dir(&d.user).unwrap();
        }
        assert_eq!(
            d.store.set(schema, &SIZE, Value::Int(4)),
            Ok(Written::Changed),
            "{schema:?} {made}"
        );
        assert_eq!(d.another_store().get(schema).0.int(&SIZE), 4);
        let home = d.root().join("home");
        assert_eq!(std::fs::read_link(home).unwrap(), PathBuf::from("var/home"));
    }
}

#[test]
fn a_linked_dotfiles_folder_gets_the_missing_folder() {
    let (d, real) = installed();
    let repo = d.root().join("repo");
    std::fs::create_dir(&repo).unwrap();
    symlink(&repo, real).unwrap();
    assert_eq!(
        d.store.set(&NESTED, &SIZE, Value::Int(4)),
        Ok(Written::Changed)
    );
    assert!(repo.join("apps/conformance.toml").is_file());
}

#[test]
fn a_link_to_a_folder_that_is_not_there_is_managed_and_not_filled_in() {
    let (d, real) = installed();
    let nowhere = d.root().join("nowhere");
    symlink(&nowhere, real).unwrap();
    for schema in [&SCHEMA, &NESTED] {
        let r = d.store.set(schema, &SIZE, Value::Int(4));
        assert!(matches!(r, Err(StoreError::Managed { .. })), "{r:?}");
    }
    assert!(!nowhere.exists());
}

#[test]
fn a_looping_link_is_managed() {
    let (d, real) = installed();
    symlink(&real, &real).unwrap();
    let r = d.store.set(&NESTED, &SIZE, Value::Int(4));
    assert!(matches!(r, Err(StoreError::Managed { .. })), "{r:?}");
}

#[test]
fn a_linked_read_only_folder_is_managed_and_nothing_is_made_in_it() {
    if is_root() {
        eprintln!("skipped: root can write a read-only folder");
        return;
    }
    let (d, real) = installed();
    let store = d.root().join("store");
    std::fs::create_dir(&store).unwrap();
    std::fs::set_permissions(&store, std::fs::Permissions::from_mode(0o555)).unwrap();
    symlink(&store, real).unwrap();
    let r = d.store.set(&NESTED, &SIZE, Value::Int(4));
    assert!(matches!(r, Err(StoreError::Managed { .. })), "{r:?}");
    assert_eq!(std::fs::read_dir(&store).unwrap().count(), 0);
}

/// The real case needs a link root owns: a merged-`/usr` host's `/bin -> usr/bin` is one.
#[test]
fn a_link_of_the_systems_layout_is_not_a_link_of_the_persons() {
    if is_root() || !std::path::Path::new("/bin").is_symlink() {
        eprintln!("skipped: needs a non-root user and a /bin link");
        return;
    }
    let d = Disk::new();
    let none = Disk::store_for(
        &d.tmp,
        "/bin/alder-no-such-folder".as_ref(),
        &d.admin,
        &d.image,
    );
    assert_eq!(none.source(schema()), SourceInfo::Absent);
    let r = none.set(schema(), &SIZE, Value::Int(4));
    assert!(matches!(r, Err(StoreError::Io(_))), "{r:?}");
}
