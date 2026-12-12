//! One conformance suite for every implementation of [`Groves`].
//!
//! It runs against the scripted fake in this crate's tests and against a real
//! Groves service in the `groves-e2e` job. It states only what the interface
//! promises (`data/dev.alderlinux.Groves1.xml`), and reports the first broken
//! promise as text, so a core crate needs no assertion.

use crate::port::{GroveInfo, Groves, PortError};
use groves_kernel::GroveName;
use std::path::Path;

fn check(ok: bool, what: &str) -> Result<(), String> {
    if ok {
        Ok(())
    } else {
        Err(what.to_owned())
    }
}

/// What every implementation promises, whatever groves exist.
///
/// # Errors
///
/// The first broken promise, in words.
pub fn universal(g: &dyn Groves, groves_root: &Path) -> Result<(), String> {
    let list = g.list().map_err(|e| format!("list failed: {e}"))?;
    for info in &list {
        check(
            info.home == groves_root.join(info.name.as_str()),
            "a grove's home is <groves root>/<name>",
        )?;
        check(
            info.monogram == info.name.monogram(),
            "the monogram is the name's first letter, upper-cased",
        )?;
    }
    let defaults: Vec<&GroveInfo> = list.iter().filter(|i| i.is_default).collect();
    check(defaults.len() <= 1, "at most one grove is the default")?;
    let default = g
        .default_grove()
        .map_err(|e| format!("default_grove failed: {e}"))?;
    check(
        default.as_ref().map(|d| &d.name) == defaults.first().map(|d| &d.name),
        "default_grove is the listed default",
    )?;

    let ghost =
        GroveName::parse("no-such-grove-for-conformance").map_err(|e| format!("test name: {e}"))?;
    if list.iter().any(|i| i.name == ghost) {
        return Err("the conformance name must not exist".to_owned());
    }
    for (call, result) in [
        ("start", g.start(&ghost)),
        ("stop", g.stop(&ghost)),
        ("open_terminal", g.open_terminal(&ghost)),
    ] {
        check(
            matches!(result, Err(PortError::NotFound(_))),
            &format!("{call} of an unknown grove is NotFound"),
        )?;
    }

    drop(g.watch(Box::new(|_| {})));
    Ok(())
}

/// What a stopped grove does when started and stopped. For implementations
/// that own their groves (the fake); a real service needs a real stopped grove.
///
/// # Errors
///
/// The first broken promise, in words.
pub fn lifecycle(g: &dyn Groves, name: &GroveName) -> Result<(), String> {
    let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let sink = std::rc::Rc::clone(&seen);
    let sub = g.watch(Box::new(move |c| sink.borrow_mut().push(c.clone())));
    g.start(name).map_err(|e| format!("start failed: {e}"))?;
    g.stop(name).map_err(|e| format!("stop failed: {e}"))?;
    check(
        seen.borrow().len() >= 2,
        "each start and stop is announced to a watcher",
    )?;
    drop(sub);
    let before = seen.borrow().len();
    g.start(name).map_err(|e| format!("start failed: {e}"))?;
    let after = seen.borrow().len();
    check(after == before, "a dropped subscription hears nothing")
}
