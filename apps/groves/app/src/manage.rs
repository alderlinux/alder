//! `groves list`, `groves show NAME` and `groves doctor`: the commands that only read.
//!
//! `list` and `show` are one `Snapshot` of `dev.alderlinux.Groves1`, which the bus starts Groves
//! for when it is not running. `doctor` starts nothing: it looks at the bus, at whether Groves is
//! or can be started, reads Groves' files and asks Podman its version. Neither enables a socket,
//! installs a script, checks for updates or repairs anything.
//!
//! Results go to stdout and everything else to stderr, in plain text with no terminal controls.
//! Nothing that came from an engine, a file or the bus is echoed as it is: errors are said in
//! fixed words with a stable code.

use crate::args::Query;
use crate::service::{self, status};
use groves_backend::engine::{Exec, Paths};
use groves_client::GroveClient;
use groves_core::jobs::{self, Readiness, Snapshot, SnapshotRow};
use groves_core::port::{GroveJobs, PortError};
use groves_kernel::GroveName;
use groves_model::diagnosis::Condition;
use serde_json::{Value, json};
use std::io::Write;
use std::process::ExitCode;
use std::time::{Duration, Instant};

/// The version of the JSON result.
const JSON_VERSION: u32 = 1;

/// Why a read has no result.
#[derive(Debug)]
struct Failure {
    /// Stable, for scripts.
    code: &'static str,
    /// The step that failed: `bus`, `service`, `store`, `engine` or `select`.
    step: &'static str,
    status: u8,
    words: String,
}

impl Failure {
    fn new(code: &'static str, step: &'static str, status: u8, words: impl Into<String>) -> Self {
        Self {
            code,
            step,
            status,
            words: words.into(),
        }
    }
}

/// Write to stdout. A pipe the reader closed is not a failure.
pub fn out(text: &str) -> ExitCode {
    let mut stdout = std::io::stdout().lock();
    match stdout
        .write_all(text.as_bytes())
        .and_then(|()| stdout.flush())
    {
        Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => ExitCode::from(status::FAILED),
        _ => ExitCode::SUCCESS,
    }
}

/// Write one line to stderr; a closed stderr has nobody to tell.
fn note(text: &str) {
    drop(writeln!(std::io::stderr().lock(), "{text}"));
}

fn envelope(command: &str, result: Value, error: Value) -> String {
    format!(
        "{}\n",
        json!({"version": JSON_VERSION, "command": command, "result": result, "error": error})
    )
}

/// Run one read and say how it went.
pub fn run(query: &Query, json: bool) -> ExitCode {
    match query {
        Query::Doctor => doctor(json),
        Query::List => finish(query, json, list(json)),
        Query::Show(name) => finish(query, json, show(name, json)),
    }
}

fn finish(query: &Query, json: bool, done: Result<ExitCode, Failure>) -> ExitCode {
    done.unwrap_or_else(|f| {
        note(&format!("groves: {}", f.words));
        if json {
            // The exit status says it failed, whatever becomes of this write.
            let _written = out(&envelope(
                query.word(),
                Value::Null,
                json!({"code": f.code, "step": f.step}),
            ));
        }
        ExitCode::from(f.status)
    })
}

/// A ready snapshot, waiting through a cold start for no longer than the contract's bound.
fn snapshot() -> Result<Snapshot, Failure> {
    let client = service::client().map_err(|stop| {
        let code = if stop.status == status::USAGE {
            "environment"
        } else {
            "unavailable"
        };
        Failure::new(code, "bus", stop.status, stop.words)
    })?;
    let began = Instant::now();
    loop {
        let snapshot = client
            .snapshot()
            .map_err(|e| unreachable_service(&client, &e))?;
        match &snapshot.readiness {
            Readiness::Ready => return Ok(snapshot),
            Readiness::Failed(_) => {
                return Err(Failure::new(
                    "engine",
                    "engine",
                    status::FAILED,
                    "Groves cannot reach Podman; `groves doctor` says why",
                ));
            }
            Readiness::Starting | Readiness::Other(_) => {
                // A store that cannot be read keeps the service from ever becoming ready.
                if Paths::from_env()
                    .is_some_and(|p| groves_backend::engine::load_definitions(&p).is_err())
                {
                    return Err(Failure::new(
                        "store",
                        "store",
                        status::FAILED,
                        "Groves' list of groves (groves.json) cannot be read",
                    ));
                }
                if began.elapsed() >= jobs::COLD {
                    return Err(Failure::new(
                        "starting",
                        "service",
                        status::UNAVAILABLE,
                        "Groves is still starting; try again in a moment",
                    ));
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        }
    }
}

fn unreachable_service(client: &GroveClient, error: &PortError) -> Failure {
    if client
        .served_version()
        .is_ok_and(|version| version < jobs::SINCE)
    {
        return Failure::new(
            "incompatible",
            "service",
            status::UNAVAILABLE,
            "the running Groves is too old for this command; close it and try again",
        );
    }
    match error {
        PortError::Malformed(_) => Failure::new(
            "malformed",
            "service",
            status::FAILED,
            "Groves answered with something this command does not understand",
        ),
        _ => Failure::new(
            "unavailable",
            "service",
            status::UNAVAILABLE,
            "Groves cannot be reached or started; `groves doctor` says why",
        ),
    }
}

/// A word from the bus, fit to print: a later version may add words, never controls.
fn word(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(24)
        .collect()
}

fn row_json(row: &SnapshotRow) -> Value {
    json!({
        "name": row.name.as_str(),
        "kind": word(row.kind.word()),
        "state": word(row.state.word()),
        "default": row.is_default,
    })
}

fn yes(default: bool) -> &'static str {
    if default { "yes" } else { "-" }
}

fn table(rows: &[SnapshotRow]) -> String {
    let widest = rows
        .iter()
        .map(|r| r.name.as_str().len())
        .max()
        .unwrap_or(0)
        .max("NAME".len());
    let line = |name: &str, kind: &str, state: &str, default: &str| {
        format!("{name:<widest$}  {kind:<8}  {state:<13}  {default}\n")
    };
    let mut text = line("NAME", "KIND", "STATE", "DEFAULT");
    for r in rows {
        text.push_str(&line(
            r.name.as_str(),
            &word(r.kind.word()),
            &word(r.state.word()),
            yes(r.is_default),
        ));
    }
    text
}

fn list(json: bool) -> Result<ExitCode, Failure> {
    let snapshot = snapshot()?;
    if json {
        let rows: Vec<Value> = snapshot.rows.iter().map(row_json).collect();
        return Ok(out(&envelope("list", Value::from(rows), Value::Null)));
    }
    if snapshot.rows.is_empty() {
        note("No groves yet. Make one in Groves.");
        return Ok(ExitCode::SUCCESS);
    }
    Ok(out(&table(&snapshot.rows)))
}

fn show(name: &GroveName, json: bool) -> Result<ExitCode, Failure> {
    let snapshot = snapshot()?;
    let row = snapshot.row(name).ok_or_else(|| {
        Failure::new(
            "not-found",
            "select",
            status::NOT_FOUND,
            format!("there is no grove called {name}"),
        )
    })?;
    if json {
        return Ok(out(&envelope("show", row_json(row), Value::Null)));
    }
    Ok(out(&format!(
        "name     {}\nkind     {}\nstate    {}\ndefault  {}\n",
        row.name,
        word(row.kind.word()),
        word(row.state.word()),
        yes(row.is_default),
    )))
}

/// What `doctor` found about one part.
#[derive(Debug)]
struct Component {
    name: &'static str,
    /// Stable, for scripts: `ok` or what is wrong.
    status: &'static str,
    /// The exit status this part asks for; 0 when it is well.
    exit: u8,
    detail: String,
    /// What the user could run or do next.
    next: Option<String>,
}

impl Component {
    fn ok(name: &'static str, detail: impl Into<String>) -> Self {
        Self {
            name,
            status: "ok",
            exit: 0,
            detail: detail.into(),
            next: None,
        }
    }

    fn problem(
        name: &'static str,
        status: &'static str,
        exit: u8,
        detail: impl Into<String>,
    ) -> Self {
        Self {
            name,
            status,
            exit,
            detail: detail.into(),
            next: None,
        }
    }
}

fn check_service(client: &GroveClient) -> Component {
    const NAME: &str = "service";
    // Asking who owns the name never starts Groves.
    match client.pinned() {
        Ok(running) => match running.served_version() {
            Ok(version) if version < jobs::SINCE => Component::problem(
                NAME,
                "incompatible",
                status::UNAVAILABLE,
                format!("running, interface {version}, older than this command"),
            ),
            Ok(version) => match running.snapshot().map(|s| s.readiness) {
                Ok(Readiness::Ready) => {
                    Component::ok(NAME, format!("running, interface {version}"))
                }
                Ok(Readiness::Failed(_)) => Component::problem(
                    NAME,
                    "failed",
                    status::FAILED,
                    "running, and it cannot reach Podman",
                ),
                Ok(_) => Component::ok(NAME, format!("starting, interface {version}")),
                Err(_) => Component::problem(
                    NAME,
                    "not-answering",
                    status::UNAVAILABLE,
                    "running, and it does not answer",
                ),
            },
            Err(_) => Component::problem(
                NAME,
                "not-answering",
                status::UNAVAILABLE,
                "running, and it does not answer",
            ),
        },
        Err(_) => match client.activatable() {
            Ok(true) => Component::ok(NAME, "not running; the bus starts it when asked"),
            _ => Component::problem(
                NAME,
                "missing",
                status::UNAVAILABLE,
                "not running, and the bus has no way to start it",
            ),
        },
    }
}

fn check_store(paths: &Paths) -> Component {
    match groves_backend::engine::load_definitions(paths) {
        Ok(groves) => Component::ok(
            "store",
            match groves.len() {
                1 => "1 grove".to_owned(),
                n => format!("{n} groves"),
            },
        ),
        Err(_) => Component::problem(
            "store",
            "unreadable",
            status::FAILED,
            "Groves' list of groves (groves.json) cannot be read",
        ),
    }
}

fn check_engine(paths: &Paths) -> Component {
    // The exec side of the engine reads Podman's version and writes nothing.
    match Exec::connect(paths, None) {
        Ok(engine) => Component::ok(
            "engine",
            format!("Podman {}", word_dots(engine.podman_version())),
        ),
        Err(e) => {
            let diagnosis = groves_backend::engine::diagnose(&e);
            let (code, detail) = match diagnosis.condition {
                Condition::DockerOnly => ("docker-only", diagnosis.title),
                Condition::NotInstalled => ("not-installed", diagnosis.title),
                Condition::TooOld => ("too-old", diagnosis.title),
                Condition::SocketOff => ("socket-off", diagnosis.title),
                Condition::MissingSubids => ("missing-subids", diagnosis.title),
                // Its text is the engine's own error: not shown.
                Condition::Other => ("unreachable", "Could not reach Podman".to_owned()),
            };
            Component {
                name: "engine",
                status: code,
                exit: status::FAILED,
                detail,
                next: diagnosis.command,
            }
        }
    }
}

fn word_dots(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
        .take(24)
        .collect()
}

fn doctor(json: bool) -> ExitCode {
    let Some(paths) = Paths::from_env() else {
        note("groves: HOME is not set");
        return ExitCode::from(status::USAGE);
    };
    let (bus, service) = match service::client() {
        // A client that never asks the bus to start anything.
        Ok(client) => (
            Component::ok("bus", "the session bus"),
            check_service(&client.without_autostart()),
        ),
        Err(_) => (
            Component::problem(
                "bus",
                "unavailable",
                status::UNAVAILABLE,
                "there is no session bus; use the logged-in user's session",
            ),
            Component::problem("service", "unknown", status::UNAVAILABLE, "needs the bus"),
        ),
    };
    let parts = [bus, service, check_store(&paths), check_engine(&paths)];
    // No bus or service (4) comes before what is wrong behind it (1).
    let exit = parts.iter().map(|c| c.exit).max().unwrap_or(0);
    let written = if json {
        let components: serde_json::Map<String, Value> = parts
            .iter()
            .map(|c| {
                (
                    c.name.to_owned(),
                    json!({"status": c.status, "detail": c.detail}),
                )
            })
            .collect();
        out(&envelope(
            "doctor",
            json!({"components": components}),
            Value::Null,
        ))
    } else {
        let text: String = parts
            .iter()
            .map(|c| format!("{:<8}  {:<14}  {}\n", c.name, c.status, c.detail))
            .collect();
        out(&text)
    };
    for c in &parts {
        if let Some(next) = &c.next {
            note(&format!("groves: for the {}, run: {next}", c.name));
        }
    }
    if exit == 0 {
        written
    } else {
        ExitCode::from(exit)
    }
}
