//! The lock is not inherited by a child. Alone in its test binary: a process started by another
//! test in the same binary would hold a copy of every descriptor open between its fork and its
//! exec, and look like an inheritor.

mod common;

use groves_backend::host::lock::RuntimeLock;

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
