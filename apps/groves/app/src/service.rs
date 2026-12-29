//! What `groves enter`, `groves run` and `groves default set` ask of the one service (#960).
//!
//! The command line is a client of `dev.alderlinux.Groves1` version 4 and nothing more: it names
//! a grove, learns from a ready snapshot which container that name is now, asks the service to
//! start it and waits for the job's observed end. It starts nothing itself, writes no definition
//! and falls back to nothing: no service, no start, no host shell. Only after the service has
//! confirmed a running container with the same identity does it use the exec side of Podman, and
//! then addressed by the container's full id, never by name.

use groves_client::{ContextPace, GroveClient};
use groves_core::jobs::{self, Outcome, Pin, Readiness, Selection, Unknown, Waited};
use groves_core::location::Roots;
use groves_core::port::{GroveJobs, GroveState, PortError};
use groves_kernel::GroveName;
use std::process::ExitCode;
use std::time::{Duration, Instant};

/// Exit statuses of the accepted contract.
pub mod status {
    pub const FAILED: u8 = 1;
    pub const USAGE: u8 = 2;
    pub const NOT_FOUND: u8 = 3;
    pub const UNAVAILABLE: u8 = 4;
    pub const REFUSED: u8 = 5;
    pub const CANCELLED: u8 = 130;
}

/// A refusal to go on, with what to print and the status to exit with.
#[derive(Debug)]
pub struct Stop {
    pub words: String,
    pub status: u8,
}

impl Stop {
    fn new(status: u8, words: impl Into<String>) -> Self {
        Self {
            words: words.into(),
            status,
        }
    }

    /// Print the words and become the status.
    pub fn report(self) -> ExitCode {
        eprintln!("groves: {}", self.words);
        ExitCode::from(self.status)
    }
}

fn of_port(e: &PortError) -> Stop {
    match e {
        PortError::Unavailable(_) => Stop::new(
            status::UNAVAILABLE,
            format!("{e}. Use the logged-in user's session; Groves needs its session bus."),
        ),
        PortError::NotFound(_) => Stop::new(status::NOT_FOUND, e.to_string()),
        PortError::NameTaken(_) | PortError::Refused(_) => {
            Stop::new(status::REFUSED, e.to_string())
        }
        PortError::Malformed(_) => Stop::new(status::FAILED, e.to_string()),
    }
}

/// A grove that is running, and which container that is.
#[derive(Debug)]
pub struct Ready {
    /// The target grove's validated name.
    pub grove: GroveName,
    /// Its verified identity pin (including its container's full id).
    pub pin: Pin,
}

/// Whether there is a session bus to join: one is never started for a command.
fn has_session_bus() -> bool {
    std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some_and(|a| !a.is_empty())
        || std::env::var_os("XDG_RUNTIME_DIR")
            .is_some_and(|dir| std::path::Path::new(&dir).join("bus").exists())
}

/// A client on the user's session bus that starts Groves when it is asked something.
///
/// # Errors
///
/// No `HOME`, or no session bus.
pub fn client() -> Result<GroveClient, Stop> {
    if !has_session_bus() {
        return Err(Stop::new(
            status::UNAVAILABLE,
            "there is no session bus. Use the logged-in user's session; Groves needs it.",
        ));
    }
    let paths = groves_backend::engine::Paths::from_env()
        .ok_or_else(|| Stop::new(status::USAGE, "HOME is not set"))?;
    let roots = Roots {
        groves: paths.home.join("Groves"),
        home: paths.home,
    };
    GroveClient::connect(roots)
        .map(|c| c.with_autostart(jobs::COLD))
        .map_err(|e| of_port(&e))
}

/// A snapshot once the service has read Podman: waits through a cold start, never longer than
/// the bound, and says what is wrong when it cannot.
fn ready_snapshot(client: &GroveClient) -> Result<jobs::Snapshot, Stop> {
    let began = Instant::now();
    loop {
        let snapshot = client.snapshot().map_err(|e| of_port(&e))?;
        match &snapshot.readiness {
            Readiness::Ready => return Ok(snapshot),
            Readiness::Failed(why) => {
                return Err(Stop::new(
                    status::UNAVAILABLE,
                    format!("Groves cannot reach Podman: {why}"),
                ));
            }
            Readiness::Starting | Readiness::Other(_) => {
                if began.elapsed() >= jobs::COLD {
                    return Err(Stop::new(
                        status::UNAVAILABLE,
                        "Groves is still starting; try again in a moment",
                    ));
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        }
    }
}

fn pin_expected(expect: Option<&str>) -> Result<Option<Pin>, Stop> {
    expect
        .map(|text| {
            Pin::parse(text).ok_or_else(|| {
                Stop::new(
                    status::USAGE,
                    "--expect wants GROVE_ID:CONTAINER_ID or adopted:CONTAINER_ID",
                )
            })
        })
        .transpose()
}

/// Select `name` from a ready snapshot, have the service start it (one start however many ask)
/// and wait for the observed end. `expect` is the identity an earlier selection saw; a grove made
/// again under the same name is refused.
///
/// # Errors
///
/// No service, an unknown grove, a refusal, a failed or unobserved start.
pub fn start(name: &str, expect: Option<&str>) -> Result<Ready, Stop> {
    let grove = GroveName::parse(name)
        .map_err(|e| Stop::new(status::USAGE, format!("{name} is not a grove name: {e}")))?;
    let expected = pin_expected(expect)?;
    let client = client()?;
    // Subscribe before reading, so no change falls between the two.
    let mut pace = ContextPace::subscribe(&client);
    let snapshot = ready_snapshot(&client)?;
    let row = snapshot.row(&grove).ok_or_else(|| {
        Stop::new(
            status::NOT_FOUND,
            format!("there is no grove called {name}"),
        )
    })?;
    let pin = row.pin.clone().ok_or_else(|| {
        Stop::new(
            status::REFUSED,
            format!("{name} has no container to enter; open Groves to look at it"),
        )
    })?;
    if let Some(expected) = &expected
        && expected != &pin
    {
        return Err(Stop::new(
            status::REFUSED,
            format!("{name} is not the grove that was selected: it was replaced"),
        ));
    }
    let target = Selection {
        name: grove.clone(),
        expect: Some(pin.clone()),
    };
    let handle = client.start_job(&target).map_err(|e| of_port(&e))?;
    match jobs::wait(&client, &handle, jobs::JOB, &mut pace) {
        Waited::Outcome(Outcome::Success) => {}
        Waited::Outcome(Outcome::Failure { step, message, .. }) => {
            return Err(Stop::new(
                status::FAILED,
                format!("could not start {name} ({step}): {message}"),
            ));
        }
        Waited::Outcome(Outcome::Cancelled) => {
            return Err(Stop::new(status::CANCELLED, "the start was cancelled"));
        }
        Waited::Outcome(Outcome::Other(word)) => {
            return Err(Stop::new(
                status::FAILED,
                format!("the start ended: {word}"),
            ));
        }
        Waited::Unknown(why) => {
            return Err(Stop::new(
                status::FAILED,
                format!(
                    "the outcome of starting {name} is not known: {}",
                    unknown(&why)
                ),
            ));
        }
    }
    // Delivery: the grove is the one that was selected, and it is running now.
    let after = ready_snapshot(&client)?;
    let row = after.row(&grove).ok_or_else(|| {
        Stop::new(
            status::REFUSED,
            format!("{name} went away after it started"),
        )
    })?;
    if row.pin.as_ref() != Some(&pin) || row.state != GroveState::Running {
        return Err(Stop::new(
            status::REFUSED,
            format!("{name} is no longer the running grove that was selected"),
        ));
    }
    Ok(Ready { grove, pin })
}

fn unknown(why: &Unknown) -> String {
    match why {
        Unknown::OwnerChanged => "the service restarted".into(),
        Unknown::Expired => "its record expired".into(),
        Unknown::Unreachable(e) => format!("the service cannot be reached ({e})"),
        Unknown::StillRunning => "it was still running when the wait ended".into(),
        Unknown::StillStarting => "the service did not finish starting".into(),
    }
}

/// `groves default set NAME` (`Some`) and `groves default clear` (`None`): the service commits
/// the choice, and the command returns once it has.
///
/// # Errors
///
/// No service, an unknown grove, a refusal.
pub fn set_default(name: Option<&str>) -> Result<(), Stop> {
    let client = client()?;
    let target = match name {
        Some(name) => {
            let grove = GroveName::parse(name).map_err(|e| {
                Stop::new(status::USAGE, format!("{name} is not a grove name: {e}"))
            })?;
            let snapshot = ready_snapshot(&client)?;
            let row = snapshot.row(&grove).ok_or_else(|| {
                Stop::new(
                    status::NOT_FOUND,
                    format!("there is no grove called {name}"),
                )
            })?;
            Some(Selection {
                name: grove,
                expect: row.pin.clone(),
            })
        }
        None => None,
    };
    client.set_default(target.as_ref()).map_err(|e| of_port(&e))
}
