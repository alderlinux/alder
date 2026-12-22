mod common;

use std::time::Duration;

use alder_config::conformance::SIZE;
use alder_config::{ConfigStore, Value};
use common::*;

fn sized(n: i64) -> String {
    format!("size = {n}\n")
}

#[test]
fn a_file_edited_in_place() {
    let d = Disk::new();
    put(&d.file(), &sized(3));
    let sub = d.store.watch(schema());
    put(&d.file(), &sized(4));
    expect_size(&sub, 4);
}

#[test]
fn a_file_replaced_by_rename() {
    let d = Disk::new();
    put(&d.file(), &sized(3));
    let sub = d.store.watch(schema());
    put_by_rename(&d.file(), &sized(6));
    expect_size(&sub, 6);
    put_by_rename(&d.file(), &sized(7));
    expect_size(&sub, 7);
}

#[test]
fn a_file_deleted_falls_back_to_the_layers_below() {
    let d = Disk::new();
    put(&d.image.join("conformance.toml"), &sized(2));
    put(&d.file(), &sized(3));
    let sub = d.store.watch(schema());
    std::fs::remove_file(d.file()).unwrap();
    expect_size(&sub, 2);
}

#[test]
fn a_file_created_where_there_was_none() {
    let d = Disk::new();
    put(&d.file(), "name = \"x\"\n");
    std::fs::remove_file(d.file()).unwrap();
    let sub = d.store.watch(schema());
    put(&d.file(), &sized(8));
    expect_size(&sub, 8);
}

#[test]
fn the_whole_folder_created_after_the_watch_began() {
    let d = Disk::new();
    assert!(!d.user.exists());
    let sub = d.store.watch(schema());
    std::fs::create_dir_all(&d.user).unwrap();
    put(&d.file(), &sized(9));
    expect_size(&sub, 9);
    // And the file is now watched in its new folder.
    put_by_rename(&d.file(), &sized(1));
    expect_size(&sub, 1);
}

#[test]
fn a_link_re_pointed() {
    let d = Disk::new();
    let repo = d.root().join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    put(&repo.join("a.toml"), &sized(3));
    put(&repo.join("b.toml"), &sized(4));
    std::fs::create_dir_all(&d.user).unwrap();
    std::os::unix::fs::symlink(repo.join("a.toml"), d.file()).unwrap();
    let sub = d.store.watch(schema());
    repoint(&d.file(), &repo.join("b.toml"));
    expect_size(&sub, 4);
    // The new target is watched: editing it is seen.
    put_by_rename(&repo.join("b.toml"), &sized(5));
    expect_size(&sub, 5);
    // The old one is not.
    put(&repo.join("a.toml"), &sized(8));
    assert!(quiet(&sub));
}

#[test]
fn a_link_into_a_directory_that_is_re_pointed() {
    // The shape of a Gripsack apply: the file in Home is a link into `current/`, `current` is a
    // link to a generation, and an apply re-points `current`. Nothing in Home changes.
    let d = Disk::new();
    let store = d.root().join("store");
    for (gen_, n) in [("g1", 3), ("g2", 4)] {
        put(&store.join(gen_).join("conformance.toml"), &sized(n));
    }
    std::os::unix::fs::symlink(store.join("g1"), store.join("current")).unwrap();
    std::fs::create_dir_all(&d.user).unwrap();
    std::os::unix::fs::symlink(store.join("current/conformance.toml"), d.file()).unwrap();
    let sub = d.store.watch(schema());
    repoint(&store.join("current"), &store.join("g2"));
    expect_size(&sub, 4);
    repoint(&store.join("current"), &store.join("g1"));
    expect_size(&sub, 3);
}

#[test]
fn a_folder_swapped_for_another_in_one_step() {
    let d = Disk::new();
    let a = d.root().join("a");
    let b = d.root().join("b");
    put(&a.join("conformance.toml"), &sized(3));
    put(&b.join("conformance.toml"), &sized(4));
    std::os::unix::fs::symlink(&a, &d.user).unwrap();
    let sub = d.store.watch(schema());
    repoint(&d.user, &b);
    expect_size(&sub, 4);
}

#[test]
fn a_rewrite_that_changes_nothing_says_nothing() {
    let d = Disk::new();
    put(&d.file(), &sized(3));
    let sub = d.store.watch(schema());
    put(&d.file(), "# a comment\nsize = 3\n");
    assert!(quiet(&sub));
}

#[test]
fn a_burst_of_writes_is_read_once() {
    let d = Disk::new();
    put(&d.file(), &sized(1));
    let sub = d.store.watch(schema());
    for n in 2..=9 {
        put_by_rename(&d.file(), &sized(n));
    }
    let u = expect_size(&sub, 9);
    assert_eq!(u.changed, ["size"]);
    assert!(quiet(&sub), "one update for the burst");
}

#[test]
fn a_write_by_this_store_arrives_once_and_reaches_another_process() {
    let d = Disk::new();
    let other = d.another_store();
    let mine = d.store.watch(schema());
    let theirs = other.watch(schema());
    d.store.set(schema(), &SIZE, Value::Int(6)).unwrap();
    let u = expect_size(&mine, 6);
    assert!(u.diagnostics.is_empty());
    let u = expect_size(&theirs, 6);
    assert!(u.diagnostics.is_empty());
    assert!(quiet(&mine) && quiet(&theirs), "no echo");
}

#[test]
fn a_broken_file_is_reported_once_and_mending_it_clears_it() {
    let d = Disk::new();
    put(&d.file(), &sized(3));
    let sub = d.store.watch(schema());
    put(&d.file(), "size = = 3\n");
    let u = sub.next_within(Duration::from_secs(8)).unwrap();
    assert!(u.changed.is_empty() && !u.diagnostics.is_empty());
    put(&d.file(), "size = = 4\n");
    assert!(quiet(&sub), "the same problem is not reported again");
    put(&d.file(), &sized(5));
    let u = expect_size(&sub, 5);
    assert!(u.diagnostics.is_empty());
}

#[test]
fn follow_calls_back_on_the_callers_main_context() {
    use std::cell::RefCell;
    use std::rc::Rc;
    let d = Disk::new();
    put(&d.file(), &sized(3));
    let seen: Rc<RefCell<Vec<i64>>> = Rc::default();
    let s2 = seen.clone();
    let _followed = d
        .store
        .follow(schema(), move |u| s2.borrow_mut().push(u.config.int(&SIZE)));
    put(&d.file(), &sized(4));
    let ctx = glib::MainContext::default();
    let end = std::time::Instant::now() + Duration::from_secs(8);
    while seen.borrow().is_empty() && std::time::Instant::now() < end {
        ctx.iteration(false);
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(*seen.borrow(), [4]);
}

/// An idle desk's processes each follow a file or two; a follower that asked again every so often
/// woke every one of them several times a second (#1459).
#[test]
fn following_leaves_an_idle_main_context_asleep_until_a_change() {
    use std::cell::RefCell;
    use std::rc::Rc;
    let d = Disk::new();
    put(&d.file(), &sized(3));
    let ctx = glib::MainContext::new();
    ctx.with_thread_default(|| {
        let seen: Rc<RefCell<Vec<i64>>> = Rc::default();
        let s2 = seen.clone();
        let followed = d
            .store
            .follow(schema(), move |u| s2.borrow_mut().push(u.config.int(&SIZE)));
        let dispatched = |for_how_long: Duration| {
            let end = std::time::Instant::now() + for_how_long;
            let mut n = 0;
            while std::time::Instant::now() < end {
                n += usize::from(ctx.iteration(false));
                std::thread::sleep(Duration::from_millis(10));
            }
            n
        };
        dispatched(Duration::from_millis(500)); // the follower starts
        assert_eq!(
            dispatched(Duration::from_secs(2)),
            0,
            "woke with nothing to do"
        );
        put(&d.file(), &sized(4));
        assert!(dispatched(Duration::from_secs(2)) >= 1);
        assert_eq!(*seen.borrow(), [4]);
        drop(followed);
        dispatched(Duration::from_millis(500)); // it sees that it was dropped
        put(&d.file(), &sized(5));
        assert_eq!(
            dispatched(Duration::from_secs(1)),
            0,
            "a dropped follower still runs"
        );
        assert_eq!(*seen.borrow(), [4]);
    })
    .unwrap();
}
