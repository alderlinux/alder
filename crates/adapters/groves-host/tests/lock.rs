//! The runtime lock: one holder for each runtime directory, a number for each holder, and a
//! refusal of a directory that is not the user's own.

mod common;

use groves_host::lock::{LockError, RuntimeLock};
use std::os::unix::fs::PermissionsExt;

#[test]
fn a_second_holder_is_refused_and_the_next_gets_a_larger_number() {
    let root = common::scratch("lock-two");
    let run = common::runtime_dir(&root);
    let first = RuntimeLock::acquire(&run).expect("the first holder");
    let refused = RuntimeLock::acquire(&run);
    assert!(matches!(refused, Err(LockError::Busy(_))), "{refused:?}");
    let before = first.epoch();
    drop(first);
    let second = RuntimeLock::acquire(&run).expect("the lock is free again");
    assert!(second.epoch() > before);
    // The counter is the lock file's content.
    let text = std::fs::read_to_string(second.path()).expect("the lock file");
    assert_eq!(text, second.epoch().to_string());
    // The directory and the file are the user's alone.
    let mode = |p: &std::path::Path| std::fs::metadata(p).map(|m| m.permissions().mode() & 0o777);
    assert_eq!(mode(second.path().parent().expect("dir")).ok(), Some(0o700));
    assert_eq!(mode(second.path()).ok(), Some(0o600));
}

#[test]
fn a_directory_that_is_not_safe_is_refused() {
    let root = common::scratch("lock-unsafe");
    let run = common::runtime_dir(&root);
    std::fs::set_permissions(&run, std::fs::Permissions::from_mode(0o777)).expect("mode");
    assert!(matches!(
        RuntimeLock::acquire(&run),
        Err(LockError::Unsafe(_))
    ));
    assert!(matches!(
        RuntimeLock::acquire(std::path::Path::new("relative/run")),
        Err(LockError::NoRuntimeDirectory(_))
    ));
    assert!(matches!(
        RuntimeLock::acquire(&root.join("missing")),
        Err(LockError::NoRuntimeDirectory(_))
    ));
}

#[test]
fn a_lock_file_that_is_a_link_is_not_followed() {
    let root = common::scratch("lock-link");
    let run = common::runtime_dir(&root);
    let elsewhere = root.join("elsewhere");
    std::fs::write(&elsewhere, "7").expect("target");
    let dir = run.join("groves");
    std::fs::create_dir_all(&dir).expect("dir");
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).expect("mode");
    std::os::unix::fs::symlink(&elsewhere, dir.join("service.lock")).expect("link");
    assert!(RuntimeLock::acquire(&run).is_err());
    assert_eq!(std::fs::read_to_string(&elsewhere).expect("untouched"), "7");
}

#[test]
fn the_lock_is_not_inherited_by_a_child() {
    let root = common::scratch("lock-child");
    let run = common::runtime_dir(&root);
    let held = RuntimeLock::acquire(&run).expect("held");
    // A child that outlives the holder must not keep the lock: its descriptor is close-on-exec.
    let mut child = std::process::Command::new("sleep")
        .arg("5")
        .spawn()
        .expect("sleep");
    drop(held);
    let again = RuntimeLock::acquire(&run);
    child.kill().ok();
    child.wait().ok();
    assert!(again.is_ok(), "{again:?}");
}
