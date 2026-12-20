//! One conformance suite for every implementation of [`Groves`].
//!
//! It runs against the scripted fake in this crate's tests and against a real
//! Groves service in the `groves-e2e` job. It states only what the interface
//! promises (`data/dev.alderlinux.Groves1.xml`), and reports the first broken
//! promise as text, so a core crate needs no assertion.

use crate::jobs::{self, Outcome, Pace, Pin, Readiness, Selection, Unknown, Waited};
use crate::port::{GroveInfo, GroveJobs, GroveResources, GroveState, Groves, PortError};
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

/// What `Resources` promises (#349, claims GR1, GR2 and the encoding half of GR4): one row for
/// each listed grove, in order, each once; a cgroup only while the container runs, and then an
/// absolute path; a limit is never zero (no limit is none, never the computer's size).
///
/// # Errors
///
/// The first broken promise, in words.
pub fn resources<T: Groves + GroveResources>(g: &T) -> Result<(), String> {
    let list = g.list().map_err(|e| format!("list failed: {e}"))?;
    let rows = g
        .resources()
        .map_err(|e| format!("resources failed: {e}"))?;
    // GR1.
    check(
        list.iter()
            .map(|i| &i.name)
            .eq(rows.iter().map(|r| &r.name)),
        "Resources names exactly the groves List names, in the same order, each once",
    )?;
    for (info, row) in list.iter().zip(&rows) {
        // GR2. A grove that is stopped, missing or being deleted has no cgroup.
        if matches!(
            info.state,
            GroveState::Stopped | GroveState::ImageMissing | GroveState::Deleting
        ) {
            check(
                row.cgroup.is_none(),
                "a grove that is stopped, image-missing or deleting has no cgroup",
            )?;
        }
        if let Some(cgroup) = &row.cgroup {
            check(
                cgroup.as_str().starts_with('/')
                    && !cgroup.as_str().contains("//")
                    && !cgroup.as_str().ends_with('/'),
                "a cgroup is an absolute path with no empty segment",
            )?;
        }
        // GR4, the encoding: zero on the wire is none here, so a present limit is not zero.
        check(
            row.cpu_limit.is_none_or(|c| c.get() > 0),
            "a processor limit is never zero",
        )?;
        check(
            row.memory_limit.is_none_or(|m| m.get() > 0),
            "a memory limit is never zero",
        )?;
    }
    drop(g.watch_resources(Box::new(|_| {})));
    Ok(())
}

/// How the scripted environment's engine answers the next starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartScript {
    /// It starts the container.
    Works,
    /// It acknowledges and nothing runs.
    Noop,
    /// The connection is hung up before it answers.
    HangsUp,
}

/// What [`jobs_trace`] needs from the world behind the port: the fake scripts it, a real service
/// over a bus with a scripted Podman does it with the Podman's switches and a restart.
pub trait JobsEnv {
    /// Hold every effect (a start) until released, or release them.
    fn hold(&self, on: bool);
    /// How the next starts end.
    fn script_start(&self, how: StartScript);
    /// The service ends and a new owner takes over, which reads the world afresh.
    fn restart(&self);
}

/// The transcript [`jobs_trace`] must produce, whatever is behind the port. The fake and a real
/// service on a private bus with a scripted Podman are both held to exactly these lines.
pub const JOBS_TRACE: [&str; 20] = [
    "snapshot: ready-with-data rows=1 state=stopped kind=managed pinned=true",
    "start asked: new job",
    "start asked twice: same job",
    "stop of a grove that is starting: refused",
    "snapshot: start job active, revision advanced",
    "start: success",
    "snapshot: running",
    "start of a running grove: new job, success (reality checked)",
    "stop: success",
    "snapshot: stopped",
    "start with another container's identity: refused",
    "start of an unknown grove: not found",
    "start acknowledged and nothing runs: failure start/engine",
    "snapshot: stopped, the failure is recorded",
    "start interrupted: failure start/unknown",
    "start after an unknown outcome: unavailable",
    "restart: another owner, readiness ready",
    "the old job after a restart: owner changed, not success",
    "start after the restart: success",
    "snapshot: running, one record",
];

fn pause_until<T>(
    pace: &mut dyn Pace,
    within: std::time::Duration,
    mut f: impl FnMut() -> Option<T>,
) -> Option<T> {
    let began = pace.elapsed();
    loop {
        if let Some(v) = f() {
            return Some(v);
        }
        if pace.elapsed().saturating_sub(began) >= within {
            return None;
        }
        pace.pause(std::time::Duration::from_millis(100));
    }
}

/// Run the jobs contract's trace (duplicate requests, stopped to running, a failed and an
/// interrupted job, a restart) against any implementation, on one managed stopped grove, and
/// return what was observed, one line per observation, for a test to compare with [`JOBS_TRACE`].
///
/// # Errors
///
/// The first observation that cannot even be made, in words.
pub fn jobs_trace(
    g: &dyn GroveJobs,
    env: &dyn JobsEnv,
    pace: &mut dyn Pace,
    grove: &GroveName,
) -> Result<Vec<String>, String> {
    use std::time::Duration;
    let mut out: Vec<String> = Vec::new();
    let say = |out: &mut Vec<String>, line: &str| out.push(line.to_owned());
    let sel = |pin: Option<&Pin>| Selection {
        name: grove.clone(),
        expect: pin.cloned(),
    };
    let long = Duration::from_secs(30);
    let state_of = |s: &jobs::Snapshot| s.row(grove).map(|r| r.state.word().to_owned());
    // A request is admitted once the service has read the world quietly: asked again until then.
    let admitted = |pace: &mut dyn Pace, f: &dyn Fn() -> Result<jobs::JobHandle, PortError>| {
        let mut last = None;
        let got = pause_until(pace, Duration::from_secs(10), || match f() {
            Err(PortError::Unavailable(_)) => None,
            other => {
                last = Some(other);
                Some(())
            }
        });
        got.and(last)
    };

    // Readiness first: a cold service is not an empty one.
    let first = pause_until(pace, Duration::from_secs(30), || {
        g.snapshot()
            .ok()
            .filter(|s| s.readiness == Readiness::Ready)
    })
    .ok_or("the service never became ready")?;
    let row = first.row(grove).ok_or("the grove is not in the snapshot")?;
    say(
        &mut out,
        &format!(
            "snapshot: {} rows={} state={} kind={} pinned={}",
            match first.availability() {
                jobs::Availability::ReadyWithData => "ready-with-data",
                jobs::Availability::Unavailable(_)
                | jobs::Availability::Cold
                | jobs::Availability::ReadyEmpty
                | jobs::Availability::Unknown(_) => "other",
            },
            first.rows.len(),
            row.state.word(),
            row.kind.word(),
            row.pin.is_some()
        ),
    );
    let pin = row.pin.clone();
    let before = first.revision;

    env.hold(true);
    let h1 = admitted(pace, &|| g.start_job(&sel(pin.as_ref())))
        .ok_or("start was never admitted")?
        .map_err(|e| format!("start: {e}"))?;
    say(&mut out, "start asked: new job");
    let again = g
        .start_job(&sel(pin.as_ref()))
        .map_err(|e| format!("start again: {e}"))?;
    say(
        &mut out,
        if again == h1 {
            "start asked twice: same job"
        } else {
            "start asked twice: DIFFERENT job"
        },
    );
    say(
        &mut out,
        if matches!(g.stop_job(&sel(pin.as_ref())), Err(PortError::Refused(_))) {
            "stop of a grove that is starting: refused"
        } else {
            "stop of a grove that is starting: ADMITTED"
        },
    );
    let held = g.snapshot().map_err(|e| e.to_string())?;
    say(
        &mut out,
        if held
            .job(h1.serial)
            .is_some_and(|j| j.operation == jobs::Operation::Start)
            && held.revision > before
        {
            "snapshot: start job active, revision advanced"
        } else {
            "snapshot: NO active start job or revision did not advance"
        },
    );
    env.hold(false);
    let outcome = |w: Waited| match w {
        Waited::Outcome(Outcome::Success) => "success".to_owned(),
        Waited::Outcome(Outcome::Failure { step, code, .. }) => format!("failure {step}/{code}"),
        Waited::Outcome(other) => format!("{other:?}"),
        Waited::Unknown(Unknown::OwnerChanged) => "owner changed".to_owned(),
        Waited::Unknown(other) => format!("unknown {other:?}"),
    };
    say(
        &mut out,
        &format!("start: {}", outcome(jobs::wait(g, &h1, long, pace))),
    );
    let s = g.snapshot().map_err(|e| e.to_string())?;
    say(
        &mut out,
        &format!("snapshot: {}", state_of(&s).unwrap_or_default()),
    );

    // Already satisfied: still a job, still a reading.
    let h2 = admitted(pace, &|| g.start_job(&sel(pin.as_ref())))
        .ok_or("second start was never admitted")?
        .map_err(|e| format!("start of a running grove: {e}"))?;
    say(
        &mut out,
        &format!(
            "start of a running grove: {} job, {} (reality checked)",
            if h2 == h1 { "same" } else { "new" },
            outcome(jobs::wait(g, &h2, long, pace))
        ),
    );
    let h3 = admitted(pace, &|| g.stop_job(&sel(pin.as_ref())))
        .ok_or("stop was never admitted")?
        .map_err(|e| format!("stop: {e}"))?;
    say(
        &mut out,
        &format!("stop: {}", outcome(jobs::wait(g, &h3, long, pace))),
    );
    let s = g.snapshot().map_err(|e| e.to_string())?;
    say(
        &mut out,
        &format!("snapshot: {}", state_of(&s).unwrap_or_default()),
    );

    // Identity: another container under the same name is not the selected one.
    let other = Pin::parse(&format!("{}:{}", "ee".repeat(16), "ee".repeat(32)));
    say(
        &mut out,
        if matches!(
            g.start_job(&sel(other.as_ref())),
            Err(PortError::Refused(_))
        ) {
            "start with another container's identity: refused"
        } else {
            "start with another container's identity: ADMITTED"
        },
    );
    let ghost = GroveName::parse("no-such-grove-for-conformance").map_err(|e| e.to_string())?;
    say(
        &mut out,
        if matches!(
            g.start_job(&Selection {
                name: ghost,
                expect: None
            }),
            Err(PortError::NotFound(_))
        ) {
            "start of an unknown grove: not found"
        } else {
            "start of an unknown grove: ADMITTED"
        },
    );

    // The engine acknowledges and nothing runs: an acknowledgement is not success.
    env.script_start(StartScript::Noop);
    let h4 = admitted(pace, &|| g.start_job(&sel(pin.as_ref())))
        .ok_or("start was never admitted")?
        .map_err(|e| format!("start: {e}"))?;
    say(
        &mut out,
        &format!(
            "start acknowledged and nothing runs: {}",
            outcome(jobs::wait(g, &h4, long, pace))
        ),
    );
    let s = g.snapshot().map_err(|e| e.to_string())?;
    say(
        &mut out,
        &format!(
            "snapshot: {}, the failure is {}",
            state_of(&s).unwrap_or_default(),
            if s.outcome(h4.serial).is_some() {
                "recorded"
            } else {
                "MISSING"
            }
        ),
    );

    // The answer never comes: the outcome is unknown, and stays so for this owner.
    env.script_start(StartScript::HangsUp);
    let h5 = admitted(pace, &|| g.start_job(&sel(pin.as_ref())))
        .ok_or("start was never admitted")?
        .map_err(|e| format!("start: {e}"))?;
    say(
        &mut out,
        &format!(
            "start interrupted: {}",
            outcome(jobs::wait(g, &h5, long, pace))
        ),
    );
    let stays = pause_until(pace, Duration::from_secs(2), || {
        match g.start_job(&sel(pin.as_ref())) {
            Err(PortError::Unavailable(_)) => None,
            other => Some(other),
        }
    });
    say(
        &mut out,
        if stays.is_none() {
            "start after an unknown outcome: unavailable"
        } else {
            "start after an unknown outcome: ADMITTED"
        },
    );

    // Another owner: the old job is unknown, never success.
    let epoch = g.snapshot().map(|s| s.epoch).ok();
    env.restart();
    let after = pause_until(pace, Duration::from_secs(30), || {
        g.snapshot()
            .ok()
            .filter(|s| s.readiness == Readiness::Ready)
    })
    .ok_or("the successor never became ready")?;
    say(
        &mut out,
        &format!(
            "restart: {}, readiness ready",
            if Some(after.epoch) != epoch {
                "another owner"
            } else {
                "the SAME owner"
            }
        ),
    );
    say(
        &mut out,
        &format!(
            "the old job after a restart: {}, not success",
            outcome(jobs::wait(g, &h5, long, pace))
        ),
    );
    let pin = after.row(grove).and_then(|r| r.pin.clone());
    let h6 = admitted(pace, &|| g.start_job(&sel(pin.as_ref())))
        .ok_or("start after the restart was never admitted")?
        .map_err(|e| format!("start after the restart: {e}"))?;
    say(
        &mut out,
        &format!(
            "start after the restart: {}",
            outcome(jobs::wait(g, &h6, long, pace))
        ),
    );
    let s = g.snapshot().map_err(|e| e.to_string())?;
    say(
        &mut out,
        &format!(
            "snapshot: {}, {} record",
            state_of(&s).unwrap_or_default(),
            match s.finished.len() {
                1 => "one",
                _ => "NOT ONE",
            }
        ),
    );
    Ok(out)
}
