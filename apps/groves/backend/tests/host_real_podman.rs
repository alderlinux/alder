//! The jobs contract against a real rootless Podman, with the real engine: create a grove from a
//! catalogue key, stop it, start it, stop it, each ended by a fresh reading, then remove it.
//!
//! Not part of any CI job: it needs Podman's API socket, network for the first pull, and a
//! directory that the host and the process see at the same absolute path.
//!
//! ```text
//! GROVES_REAL_PODMAN_SOCKET=/path/to/podman.sock GROVES_REAL_PODMAN_DIR=/path/to/dir \
//!   cargo test -p groves-host --test real_podman -- --ignored --nocapture
//! ```

use groves_backend::host::iface::{Call, Reply};
use groves_backend::host::server::{Config, Event, Host};
use groves_core::jobs::{JobHandle, Outcome, Readiness, Snapshot, wire};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

struct Rig {
    host: Host<Sender<Event>>,
    rx: Receiver<Event>,
    base: Instant,
}

impl Rig {
    fn step(&mut self) {
        if let Ok(event) = self.rx.recv_timeout(Duration::from_millis(50)) {
            self.host.handle(event, Instant::now());
        }
    }

    fn until(&mut self, what: &str, secs: u64, mut done: impl FnMut(&mut Rig) -> bool) {
        let end = Instant::now() + Duration::from_secs(secs);
        while !done(self) {
            assert!(Instant::now() < end, "timed out waiting for {what}");
            self.step();
        }
    }

    fn snapshot(&mut self) -> Snapshot {
        let now = Instant::now();
        let _ = self.base;
        self.host.snapshot(now)
    }

    fn call(&mut self, call: Call) -> Result<Reply, groves_backend::host::iface::Fault> {
        self.host
            .call(call, Instant::now(), groves_backend::host::server::new_id)
    }

    fn job(&mut self, call: Call) -> JobHandle {
        let end = Instant::now() + Duration::from_secs(30);
        loop {
            match self.call(call.clone()) {
                Ok(Reply::Job(epoch, serial)) => return JobHandle { epoch, serial },
                Err(f) if f.name.ends_with("NotReady") && Instant::now() < end => self.step(),
                other => panic!("a job was expected: {other:?}"),
            }
        }
    }

    fn outcome(&mut self, h: &JobHandle, secs: u64) -> Outcome {
        self.until("the outcome", secs, |r| {
            r.snapshot().outcome(h.serial).is_some()
        });
        self.snapshot()
            .outcome(h.serial)
            .map(|f| f.outcome.clone())
            .expect("a record")
    }

    fn state(&mut self, name: &str) -> Option<String> {
        self.snapshot()
            .rows
            .iter()
            .find(|r| r.name.as_str() == name)
            .map(|r| r.state.word().to_owned())
    }

    fn pin(&mut self, name: &str) -> String {
        self.snapshot()
            .rows
            .iter()
            .find(|r| r.name.as_str() == name)
            .and_then(|r| r.pin.as_ref().map(groves_core::jobs::Pin::text))
            .expect("a pin")
    }
}

#[test]
#[ignore = "needs a real rootless Podman socket and network"]
fn a_real_grove_is_created_stopped_and_started_by_jobs_each_ended_by_a_reading() {
    let (Some(socket), Some(dir)) = (
        std::env::var_os("GROVES_REAL_PODMAN_SOCKET"),
        std::env::var_os("GROVES_REAL_PODMAN_DIR"),
    ) else {
        panic!("GROVES_REAL_PODMAN_SOCKET and GROVES_REAL_PODMAN_DIR are needed");
    };
    let root = std::path::Path::new(&dir).join(format!("jobs-{}", std::process::id()));
    let home = root.join("home");
    std::fs::create_dir_all(&home).expect("home");
    let paths = groves_backend::engine::Paths {
        data_dir: root.join("data/groves"),
        host_data_dir: root.join("data/groves"),
        config_dir: root.join("config/groves"),
        home,
    };
    let (tx, rx) = channel();
    let host = Host::new(
        tx,
        Config {
            paths: paths.clone(),
            epoch: 1,
            socket: Some(socket.into()),
            idle: Duration::from_secs(300),
            retry: Duration::from_secs(2),
        },
        Instant::now(),
    );
    let mut rig = Rig {
        host,
        rx,
        base: Instant::now(),
    };
    rig.host.connect();
    rig.until("Podman to be read", 60, |r| {
        r.snapshot().readiness == Readiness::Ready
    });

    let name = format!("groves-jobs-{}", std::process::id());
    let created = rig.job(Call::CreateCurated(name.clone(), "alpine".into()));
    let mut seen_steps = Vec::new();
    let end = Instant::now() + Duration::from_secs(600);
    while rig.snapshot().outcome(created.serial).is_none() {
        assert!(Instant::now() < end, "creation did not end");
        if let Some(j) = rig.snapshot().job(created.serial)
            && seen_steps.last() != Some(&j.step)
        {
            println!("create: {} / {} ({:?})", j.step, j.detail, j.phase);
            seen_steps.push(j.step.clone());
        }
        rig.step();
    }
    let outcome = rig
        .snapshot()
        .outcome(created.serial)
        .map(|f| f.outcome.clone());
    println!("create outcome: {outcome:?}");
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        assert_eq!(outcome, Some(Outcome::Success));
        assert_eq!(
            rig.state(&name).as_deref(),
            Some("running"),
            "observed running"
        );
        let pin = rig.pin(&name);
        let stopped = rig.job(Call::StopJob(name.clone(), pin.clone()));
        assert_eq!(rig.outcome(&stopped, 120), Outcome::Success);
        assert_eq!(rig.state(&name).as_deref(), Some("stopped"));
        let started = rig.job(Call::StartJob(name.clone(), pin.clone()));
        assert_eq!(rig.outcome(&started, 120), Outcome::Success);
        assert_eq!(rig.state(&name).as_deref(), Some("running"));
        // A name in use is not made again.
        assert!(matches!(
            rig.call(Call::CreateCurated(name.clone(), "alpine".into())),
            Err(f) if f.name.ends_with("NameTaken")
        ));
        let again = rig.job(Call::StopJob(name.clone(), pin));
        assert_eq!(rig.outcome(&again, 120), Outcome::Success);
        let Ok(Reply::Snapshot(w)) = rig.call(Call::Snapshot) else {
            panic!("a snapshot")
        };
        assert!(wire::decode(w).is_ok());
    }));
    // Whatever happened, remove what was made.
    if let Ok(engine) = groves_backend::engine::Engine::connect(paths, None) {
        drop(engine);
    }
    let cleanup = std::process::Command::new("podman")
        .args(["rm", "-f", &name])
        .output();
    println!("cleanup: {cleanup:?}");
    std::fs::remove_dir_all(&root).ok();
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}

#[test]
#[ignore = "needs a real rootless Podman socket and network"]
fn a_real_creation_cancelled_at_a_safe_step_leaves_nothing_behind() {
    let (Some(socket), Some(dir)) = (
        std::env::var_os("GROVES_REAL_PODMAN_SOCKET"),
        std::env::var_os("GROVES_REAL_PODMAN_DIR"),
    ) else {
        panic!("GROVES_REAL_PODMAN_SOCKET and GROVES_REAL_PODMAN_DIR are needed");
    };
    let root = std::path::Path::new(&dir).join(format!("cancel-{}", std::process::id()));
    let home = root.join("home");
    std::fs::create_dir_all(&home).expect("home");
    let paths = groves_backend::engine::Paths {
        data_dir: root.join("data/groves"),
        host_data_dir: root.join("data/groves"),
        config_dir: root.join("config/groves"),
        home,
    };
    let (tx, rx) = channel();
    let host = Host::new(
        tx,
        Config {
            paths,
            epoch: 1,
            socket: Some(socket.into()),
            idle: Duration::from_secs(300),
            retry: Duration::from_secs(2),
        },
        Instant::now(),
    );
    let mut rig = Rig {
        host,
        rx,
        base: Instant::now(),
    };
    rig.host.connect();
    rig.until("Podman to be read", 60, |r| {
        r.snapshot().readiness == Readiness::Ready
    });
    let name = format!("groves-cancel-{}", std::process::id());
    let h = rig.job(Call::CreateCurated(name.clone(), "alpine".into()));
    // Ask as soon as the job is seen: a request, not a completion.
    assert!(rig.snapshot().job(h.serial).is_some_and(|j| j.cancellable));
    assert_eq!(rig.call(Call::Cancel(h.epoch, h.serial)), Ok(Reply::Unit));
    assert!(
        rig.snapshot()
            .job(h.serial)
            .is_some_and(|j| j.cancel_requested)
    );
    let outcome = rig.outcome(&h, 300);
    println!("cancel outcome: {outcome:?}");
    let listed = std::process::Command::new("podman")
        .args([
            "ps",
            "-a",
            "--filter",
            &format!("name={name}"),
            "--format",
            "{{.Names}}",
        ])
        .output()
        .expect("podman ps");
    let left = String::from_utf8_lossy(&listed.stdout).trim().to_owned();
    std::process::Command::new("podman")
        .args(["rm", "-f", &name])
        .output()
        .ok();
    std::fs::remove_dir_all(&root).ok();
    assert_eq!(outcome, Outcome::Cancelled, "cancelled at a safe step");
    assert_eq!(left, "", "its own partial container is cleaned up");
}
