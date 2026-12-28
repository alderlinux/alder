use crate::podman::error::Error;
use crate::podman::http::{Line, Response, encode, request, upgrade};
use groves_core::spec::ContainerSpec;
use groves_core::wire::{
    ApiError, ContainerInspect, ContainerStats, ContainerSummary, Event, ExecInspect, IdResponse,
    ImageSummary, MIN_PODMAN, PullLine, PullProgress, SemVer, StatsReport, VersionInfo,
};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// The oldest API prefix, understood by Podman 4.9, 5.x and 6.x alike.
const API: &str = "/v4.0.0/libpod";

/// Facts about the Podman host that Groves needs (from `GET /libpod/info`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostInfo {
    /// Logical CPUs.
    pub cpus: u32,
    /// Total memory in bytes.
    pub mem_total: u64,
    /// Whether the user is rootless.
    pub rootless: bool,
    /// Cgroup controllers delegated to the user (stats and limits need them).
    pub cgroup_controllers: Vec<String>,
    /// The OCI runtime's name (`runc`, `crun`).
    pub oci_runtime: String,
    /// Podman's version.
    pub podman_version: String,
}

/// An exec to run in a container, without a terminal.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct ExecSpec {
    /// Command and arguments.
    pub cmd: Vec<String>,
    /// Attach stdout.
    pub attach_stdout: bool,
    /// Attach stderr.
    pub attach_stderr: bool,
    /// Allocate a terminal (see [`Client::exec_tty`]).
    pub tty: bool,
    /// Attach stdin (needed for a terminal session).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub attach_stdin: bool,
    /// User to run as.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    /// Working directory.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub working_dir: Option<String>,
    /// `KEY=value` strings.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub env: Vec<String>,
}

impl ExecSpec {
    /// Run `cmd`, capturing stdout and stderr.
    #[must_use]
    pub fn new(cmd: Vec<String>) -> Self {
        Self {
            cmd,
            attach_stdout: true,
            attach_stderr: true,
            tty: false,
            attach_stdin: false,
            user: None,
            working_dir: None,
            env: Vec::new(),
        }
    }
}

/// The captured result of an exec.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExecOutput {
    /// Standard output.
    pub stdout: Vec<u8>,
    /// Standard error.
    pub stderr: Vec<u8>,
    /// Exit code.
    pub exit_code: i64,
}

/// A connection to one Podman socket. Cheap to clone; each call opens its
/// own connection, so a long stream never blocks a short request.
#[derive(Clone, Debug)]
pub struct Client {
    socket: PathBuf,
    version: VersionInfo,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct InfoWire {
    host: InfoHost,
    version: InfoVersion,
}
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct InfoHost {
    cpus: u32,
    mem_total: u64,
    cgroup_controllers: Vec<String>,
    security: InfoSecurity,
    oci_runtime: InfoRuntime,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct InfoSecurity {
    rootless: bool,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct InfoRuntime {
    name: String,
}
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
struct InfoVersion {
    version: String,
}

/// How many times a request that is safe to repeat is sent when Podman keeps closing the
/// connection before any reply.
const ATTEMPTS: u32 = 4;

/// The pause before the next attempt: 100, 200, 400 ms.
fn pause(attempt: u32) -> Duration {
    Duration::from_millis(100_u64.saturating_mul(1_u64 << attempt.min(6)))
}

impl Client {
    /// `$XDG_RUNTIME_DIR/podman/podman.sock`, if the variable is set.
    #[must_use]
    pub fn default_socket() -> Option<PathBuf> {
        let dir = std::env::var_os("XDG_RUNTIME_DIR")?;
        Some(Path::new(&dir).join("podman").join("podman.sock"))
    }

    /// Connect and check the version.
    ///
    /// # Errors
    ///
    /// [`Error::NoSocket`] when the socket is missing, [`Error::TooOld`]
    /// when Podman is older than 4.9, otherwise IO and protocol errors.
    pub fn connect(socket: &Path) -> Result<Self, Error> {
        if !socket.exists() {
            return Err(Error::NoSocket(socket.display().to_string()));
        }
        let mut client = Self {
            socket: socket.to_path_buf(),
            version: VersionInfo::default(),
        };
        let version: VersionInfo = client.get_json("/version")?;
        let found = SemVer::parse(&version.version);
        if found.is_none_or(|v| v < MIN_PODMAN) {
            return Err(Error::too_old(&version.version, MIN_PODMAN));
        }
        client.version = version;
        Ok(client)
    }

    /// Podman's version as reported at connect.
    #[must_use]
    pub fn version(&self) -> &VersionInfo {
        &self.version
    }

    /// Podman's version, parsed (connect refuses one that does not parse).
    #[must_use]
    pub fn podman_semver(&self) -> SemVer {
        SemVer::parse(&self.version.version).unwrap_or(MIN_PODMAN)
    }

    /// One request. A `GET` is safe to repeat, so it is tried again (up to [`ATTEMPTS`] times,
    /// with a growing pause) when the connection was closed before any reply; anything else is
    /// sent once. See [`Self::send_repeating`] and [`Self::create_container`].
    fn send(
        &self,
        method: &str,
        path: &str,
        body: Option<&[u8]>,
        timeout: Option<Duration>,
    ) -> Result<Response, Error> {
        if method == "GET" {
            self.send_repeating(method, path, body, timeout)
        } else {
            self.send_once(method, path, body, timeout)
        }
    }

    /// As [`Self::send_once`], but repeated while Podman closes the connection before any reply,
    /// at most [`ATTEMPTS`] times. Only for requests that are safe to repeat (a `GET`, a start,
    /// a stop). Any other error, and any reply, ends it.
    fn send_repeating(
        &self,
        method: &str,
        path: &str,
        body: Option<&[u8]>,
        timeout: Option<Duration>,
    ) -> Result<Response, Error> {
        let mut attempt = 0;
        loop {
            match self.send_once(method, path, body, timeout) {
                Err(Error::NoResponse) if attempt + 1 < ATTEMPTS => {
                    std::thread::sleep(pause(attempt));
                    attempt += 1;
                }
                other => return other,
            }
        }
    }

    fn send_once(
        &self,
        method: &str,
        path: &str,
        body: Option<&[u8]>,
        timeout: Option<Duration>,
    ) -> Result<Response, Error> {
        let target = format!("{API}{path}");
        let mut response = request(&self.socket, method, &target, body, timeout)?;
        if response.status >= 400 {
            let raw = response.body.read_all()?;
            let message = serde_json::from_slice::<ApiError>(&raw)
                .map(|e| e.message)
                .unwrap_or_else(|_| String::from_utf8_lossy(&raw).into_owned());
            return Err(Error::Api {
                status: response.status,
                message,
            });
        }
        Ok(response)
    }

    fn get_json<T: for<'de> Deserialize<'de>>(&self, path: &str) -> Result<T, Error> {
        let mut r = self.send("GET", path, None, None)?;
        Ok(serde_json::from_slice(&r.body.read_all()?)?)
    }

    /// A `POST` with no body whose repeat is harmless (start and stop of a container).
    fn post_empty(&self, path: &str) -> Result<(), Error> {
        let mut r = self.send_repeating("POST", path, None, None)?;
        r.body.read_all()?;
        Ok(())
    }

    /// `GET /libpod/info`, reduced to what Groves uses.
    ///
    /// # Errors
    ///
    /// IO, API or decoding errors.
    pub fn host_info(&self) -> Result<HostInfo, Error> {
        let w: InfoWire = self.get_json("/info")?;
        Ok(HostInfo {
            cpus: w.host.cpus,
            mem_total: w.host.mem_total,
            rootless: w.host.security.rootless,
            cgroup_controllers: w.host.cgroup_controllers,
            oci_runtime: w.host.oci_runtime.name,
            podman_version: w.version.version,
        })
    }

    /// All containers (running or not) that carry a label, as `key=value`.
    ///
    /// # Errors
    ///
    /// IO, API or decoding errors.
    pub fn list_containers(&self, label: &str) -> Result<Vec<ContainerSummary>, Error> {
        let filters = serde_json::json!({ "label": [label] }).to_string();
        self.get_json(&format!(
            "/containers/json?all=true&filters={}",
            encode(&filters)
        ))
    }

    /// One container, with sizes.
    ///
    /// # Errors
    ///
    /// [`Error::Api`] with 404 if it does not exist.
    pub fn inspect_container(&self, name: &str) -> Result<ContainerInspect, Error> {
        self.get_json(&format!("/containers/{}/json?size=true", encode(name)))
    }

    /// Create a container; returns its ID.
    ///
    /// # Errors
    ///
    /// API errors such as a name already in use (409).
    pub fn create_container(&self, spec: &ContainerSpec) -> Result<String, Error> {
        let body = serde_json::to_vec(spec)?;
        let mut attempt = 0;
        loop {
            match self.send_once("POST", "/containers/create", Some(&body), None) {
                Ok(mut r) => {
                    let id: IdResponse = serde_json::from_slice(&r.body.read_all()?)?;
                    return Ok(id.id);
                }
                // No reply: the create may have been carried out. A create is never repeated
                // blindly (a second one would fail on the name, or worse, make another):
                // look for the container first. The engine has checked the name was free, so
                // a container of this name is the one this call made.
                Err(Error::NoResponse) if attempt + 1 < ATTEMPTS => {
                    std::thread::sleep(pause(attempt));
                    attempt += 1;
                    match self.inspect_container(&spec.name) {
                        Ok(made) => return Ok(made.id),
                        Err(e) if e.is_not_found() => {}
                        Err(e) => return Err(e),
                    }
                }
                Err(e) => return Err(e),
            }
        }
    }

    /// Start. Starting a running container is not an error.
    ///
    /// # Errors
    ///
    /// IO or API errors.
    pub fn start_container(&self, name: &str) -> Result<(), Error> {
        self.post_empty(&format!("/containers/{}/start", encode(name)))
    }

    /// Stop, waiting up to `timeout_secs` before killing.
    ///
    /// # Errors
    ///
    /// IO or API errors.
    pub fn stop_container(&self, name: &str, timeout_secs: u32) -> Result<(), Error> {
        self.post_empty(&format!(
            "/containers/{}/stop?timeout={timeout_secs}",
            encode(name)
        ))
    }

    /// Change a container's resource limits while it exists (Podman 5.0 and
    /// newer; see `groves_model::limits::can_update`).
    ///
    /// # Errors
    ///
    /// IO or API errors.
    pub fn update_container(
        &self,
        name: &str,
        limits: &groves_core::spec::ResourceLimits,
    ) -> Result<(), Error> {
        let body = serde_json::to_vec(limits)?;
        let mut r = self.send(
            "POST",
            &format!("/containers/{}/update", encode(name)),
            Some(&body),
            None,
        )?;
        r.body.read_all()?;
        Ok(())
    }

    /// Remove the container and its anonymous volumes. Never touches a home
    /// directory: that is a bind mount, not a volume.
    ///
    /// # Errors
    ///
    /// IO or API errors.
    pub fn remove_container(&self, name: &str, force: bool) -> Result<(), Error> {
        let mut r = self.send(
            "DELETE",
            &format!("/containers/{}?force={force}&v=true", encode(name)),
            None,
            None,
        )?;
        r.body.read_all()?;
        Ok(())
    }

    /// Local images.
    ///
    /// # Errors
    ///
    /// IO, API or decoding errors.
    pub fn list_images(&self) -> Result<Vec<ImageSummary>, Error> {
        self.get_json("/images/json")
    }

    /// Whether an image is present locally.
    ///
    /// # Errors
    ///
    /// IO or API errors other than 404.
    pub fn image_exists(&self, reference: &str) -> Result<bool, Error> {
        match self.send(
            "GET",
            &format!("/images/{}/exists", encode(reference)),
            None,
            None,
        ) {
            Ok(_) => Ok(true),
            Err(e) if e.is_not_found() => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// Pull an image. `on_progress` is called for each step Podman reports
    /// (Podman's libpod pull reports steps and layers, not byte counts); it
    /// returns `false` to abandon the pull ([`Error::Stopped`]).
    ///
    /// # Errors
    ///
    /// [`Error::Api`] if the pull fails, including failures reported inside
    /// the stream.
    pub fn pull_image(
        &self,
        reference: &str,
        mut on_progress: impl FnMut(&PullProgress) -> bool,
    ) -> Result<String, Error> {
        let mut r = self.send(
            "POST",
            &format!("/images/pull?reference={}", encode(reference)),
            None,
            None,
        )?;
        let mut pending = Vec::new();
        let mut image_id = String::new();
        loop {
            match r.body.read_line_or_tick(&mut pending)? {
                Line::End => break,
                Line::Tick => {}
                Line::Text(text) => {
                    if text.trim().is_empty() {
                        continue;
                    }
                    let line: PullLine = serde_json::from_str(&text)?;
                    if let Some(p) = line.progress() {
                        if !on_progress(&p) {
                            return Err(Error::Stopped);
                        }
                        match p {
                            PullProgress::Done(id) => image_id = id,
                            PullProgress::Failed(message) => {
                                return Err(Error::Api {
                                    status: 500,
                                    message,
                                });
                            }
                            PullProgress::Blob { .. } | PullProgress::Step(_) => {}
                        }
                    }
                }
            }
        }
        Ok(image_id)
    }

    /// Follow container events until `stop` is set or `on_event` returns
    /// `false`. Reconnecting after an error is the caller's job.
    ///
    /// # Errors
    ///
    /// IO and API errors.
    pub fn watch_events(
        &self,
        label: &str,
        stop: &AtomicBool,
        mut on_event: impl FnMut(Event) -> bool,
    ) -> Result<(), Error> {
        let filters = serde_json::json!({ "type": ["container"], "label": [label] }).to_string();
        self.follow(
            &format!("/events?filters={}", encode(&filters)),
            stop,
            |text| {
                let event: Event = serde_json::from_str(text)?;
                Ok(on_event(event))
            },
        )
    }

    /// Follow live stats of the named containers (one JSON report a second).
    ///
    /// # Errors
    ///
    /// IO and API errors.
    pub fn watch_stats(
        &self,
        containers: &[String],
        stop: &AtomicBool,
        mut on_sample: impl FnMut(Vec<ContainerStats>) -> bool,
    ) -> Result<(), Error> {
        let mut query = String::from("/containers/stats?stream=true");
        for c in containers {
            query.push_str("&containers=");
            query.push_str(&encode(c));
        }
        self.follow(&query, stop, |text| {
            let report: StatsReport = serde_json::from_str(text)?;
            if let Some(e) = report.error {
                return Err(Error::Protocol(e.message));
            }
            Ok(on_sample(report.stats))
        })
    }

    /// One sample of stats, no streaming.
    ///
    /// # Errors
    ///
    /// IO and API errors.
    pub fn stats_once(&self, containers: &[String]) -> Result<Vec<ContainerStats>, Error> {
        let mut query = String::from("/containers/stats?stream=false");
        for c in containers {
            query.push_str("&containers=");
            query.push_str(&encode(c));
        }
        let report: StatsReport = self.get_json(&query)?;
        Ok(report.stats)
    }

    fn follow(
        &self,
        path: &str,
        stop: &AtomicBool,
        mut on_line: impl FnMut(&str) -> Result<bool, Error>,
    ) -> Result<(), Error> {
        let mut r = self.send("GET", path, None, Some(Duration::from_millis(500)))?;
        let mut pending = Vec::new();
        while !stop.load(Ordering::Relaxed) {
            match r.body.read_line_or_tick(&mut pending)? {
                Line::End => return Ok(()),
                Line::Tick => {}
                Line::Text(text) => {
                    if !text.trim().is_empty() && !on_line(&text)? {
                        return Ok(());
                    }
                }
            }
        }
        Ok(())
    }

    /// Follow a container's logs (stdout and stderr, from the start) until
    /// `stop` is set, the container's log ends, or `on_text` returns `false`.
    /// Each frame is passed as it arrives, which may not end on a line.
    ///
    /// # Errors
    ///
    /// IO and API errors.
    pub fn watch_logs(
        &self,
        container: &str,
        stop: &AtomicBool,
        mut on_text: impl FnMut(&str) -> bool,
    ) -> Result<(), Error> {
        let mut r = self.send(
            "GET",
            &format!(
                "/containers/{}/logs?follow=true&stdout=true&stderr=true",
                encode(container)
            ),
            None,
            Some(Duration::from_millis(500)),
        )?;
        let keep_going = || !stop.load(Ordering::Relaxed);
        loop {
            let mut header = [0u8; 8];
            match read_full_patient(&mut r.body, &mut header, &keep_going) {
                Ok(0) => return Ok(()),
                Ok(8) => {}
                Ok(_) => return Err(Error::Protocol("truncated log frame header".into())),
                Err(Error::Stopped) => return Ok(()),
                Err(e) => return Err(e),
            }
            let len = checked_frame_len(header, "log")?;
            let mut payload = vec![0u8; len];
            match read_full_patient(&mut r.body, &mut payload, &keep_going) {
                Ok(n) if n == len => {}
                Ok(_) => return Err(Error::Protocol("truncated log frame".into())),
                Err(Error::Stopped) => return Ok(()),
                Err(e) => return Err(e),
            }
            if !on_text(&String::from_utf8_lossy(&payload)) {
                return Ok(());
            }
        }
    }

    /// Run a command in a running container without a terminal. `on_output`
    /// receives each stdout (`true`) or stderr (`false`) frame as it arrives.
    ///
    /// # Errors
    ///
    /// IO and API errors; a non-zero exit is not an error, see the code.
    pub fn exec(
        &self,
        container: &str,
        spec: &ExecSpec,
        mut on_output: impl FnMut(bool, &[u8]),
    ) -> Result<ExecOutput, Error> {
        let body = serde_json::to_vec(spec)?;
        let mut r = self.send(
            "POST",
            &format!("/containers/{}/exec", encode(container)),
            Some(&body),
            None,
        )?;
        let id: IdResponse = serde_json::from_slice(&r.body.read_all()?)?;
        let start = serde_json::json!({ "Detach": false, "Tty": false }).to_string();
        let mut r = self.send(
            "POST",
            &format!("/exec/{}/start", encode(&id.id)),
            Some(start.as_bytes()),
            None,
        )?;
        let mut out = ExecOutput::default();
        // Frames: 1 byte stream (1 stdout, 2 stderr), 3 zero bytes, u32 BE length.
        loop {
            let mut header = [0u8; 8];
            match read_full(&mut r.body, &mut header)? {
                0 => break,
                8 => {}
                _ => return Err(Error::Protocol("truncated exec frame header".into())),
            }
            let kind = header[0];
            let len = checked_frame_len(header, "exec")?;
            let mut payload = vec![0u8; len];
            if read_full(&mut r.body, &mut payload)? != len {
                return Err(Error::Protocol("truncated exec frame".into()));
            }
            let is_out = kind != 2;
            on_output(is_out, &payload);
            if is_out {
                out.stdout.extend_from_slice(&payload);
            } else {
                out.stderr.extend_from_slice(&payload);
            }
        }
        let inspect: ExecInspect = self.get_json(&format!("/exec/{}/json", encode(&id.id)))?;
        out.exit_code = inspect.exit_code;
        Ok(out)
    }
}

/// An interactive exec with a terminal: raw bytes both ways on one socket.
/// Dropping it (or [`TtySession::close`]) hangs the terminal up.
#[derive(Debug)]
pub struct TtySession {
    id: String,
    stream: std::os::unix::net::UnixStream,
    client: Client,
}

impl TtySession {
    /// A handle to read the terminal's output from (another thread's).
    ///
    /// # Errors
    ///
    /// IO errors from duplicating the socket.
    pub fn reader(&self) -> Result<std::os::unix::net::UnixStream, Error> {
        Ok(self.stream.try_clone()?)
    }

    /// A handle to write keystrokes to.
    ///
    /// # Errors
    ///
    /// IO errors from duplicating the socket.
    pub fn writer(&self) -> Result<std::os::unix::net::UnixStream, Error> {
        Ok(self.stream.try_clone()?)
    }

    /// Tell the terminal its size.
    ///
    /// # Errors
    ///
    /// API errors, such as the exec having already ended.
    pub fn resize(&self, cols: u16, rows: u16) -> Result<(), Error> {
        self.client.resize_exec(&self.id, cols, rows)
    }

    /// The exit code, once the process has ended.
    ///
    /// # Errors
    ///
    /// API errors.
    pub fn exit_code(&self) -> Result<i64, Error> {
        let inspect: ExecInspect = self
            .client
            .get_json(&format!("/exec/{}/json", encode(&self.id)))?;
        Ok(inspect.exit_code)
    }

    /// Hang up.
    pub fn close(&self) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "a failure to resize only means the program ended at once"
        )]
        let _ = self.stream.shutdown(std::net::Shutdown::Both);
    }
}

impl Drop for TtySession {
    fn drop(&mut self) {
        self.close();
    }
}

impl Client {
    fn resize_exec(&self, id: &str, cols: u16, rows: u16) -> Result<(), Error> {
        let mut r = self.send(
            "POST",
            &format!("/exec/{}/resize?h={rows}&w={cols}", encode(id)),
            None,
            None,
        )?;
        r.body.read_all()?;
        Ok(())
    }

    /// Run a command in a running container with a terminal and stdin, over
    /// the hijacked connection (what `podman exec -it` does). The caller pumps
    /// bytes: [`TtySession::reader`] for output, [`TtySession::writer`] for input.
    ///
    /// # Errors
    ///
    /// IO and API errors.
    pub fn exec_tty(
        &self,
        container: &str,
        spec: &ExecSpec,
        cols: u16,
        rows: u16,
    ) -> Result<TtySession, Error> {
        let mut spec = spec.clone();
        spec.tty = true;
        spec.attach_stdin = true;
        let body = serde_json::to_vec(&spec)?;
        let mut r = self.send(
            "POST",
            &format!("/containers/{}/exec", encode(container)),
            Some(&body),
            None,
        )?;
        let id: IdResponse = serde_json::from_slice(&r.body.read_all()?)?;
        let start = serde_json::json!({ "Detach": false, "Tty": true }).to_string();
        let stream = upgrade(
            &self.socket,
            &format!("{API}/exec/{}/start", encode(&id.id)),
            start.as_bytes(),
        )?;
        let session = TtySession {
            id: id.id,
            stream,
            client: self.clone(),
        };
        // The exec must be running before it can be resized; a failure here only
        // means the program ended at once, which the output will show.
        #[expect(
            clippy::let_underscore_must_use,
            reason = "hanging up an already closed socket is fine"
        )]
        let _ = session.resize(cols, rows);
        Ok(session)
    }
}

/// Read exactly `buf.len()` bytes, or fewer at EOF. A read timeout is retried
/// while `keep_going` says so, without losing the bytes already read.
fn read_full_patient(
    reader: &mut impl Read,
    buf: &mut [u8],
    keep_going: &dyn Fn() -> bool,
) -> Result<usize, Error> {
    let mut filled = 0;
    while filled < buf.len() {
        match reader.read(buf.get_mut(filled..).unwrap_or(&mut [])) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                if !keep_going() {
                    return Err(Error::Stopped);
                }
            }
            Err(e) => return Err(e.into()),
        }
    }
    Ok(filled)
}

fn read_full(reader: &mut impl Read, buf: &mut [u8]) -> Result<usize, Error> {
    let mut filled = 0;
    while filled < buf.len() {
        let n = reader.read(buf.get_mut(filled..).unwrap_or(&mut []))?;
        if n == 0 {
            break;
        }
        filled += n;
    }
    Ok(filled)
}

/// Hard ceiling for a single multiplexed Podman log or exec frame (16 MiB).
/// Podman emits chunks of a few KiB; refusing anything larger stops a
/// malformed or hostile header from allocating up to 4 GiB.
const MAX_STREAM_FRAME: usize = 16 * 1024 * 1024;

fn checked_frame_len(header: [u8; 8], stream: &str) -> Result<usize, Error> {
    let len = u32::from_be_bytes([header[4], header[5], header[6], header[7]]) as usize;
    if len > MAX_STREAM_FRAME {
        return Err(Error::Protocol(format!(
            "{stream} frame length {len} exceeds maximum {MAX_STREAM_FRAME}"
        )));
    }
    Ok(len)
}

#[cfg(test)]
mod frame_tests {
    use super::{MAX_STREAM_FRAME, checked_frame_len};
    use crate::podman::Error;

    fn header_with_len(len: u32) -> [u8; 8] {
        let b = len.to_be_bytes();
        [1, 0, 0, 0, b[0], b[1], b[2], b[3]]
    }

    #[test]
    fn frame_len_accepts_up_to_cap_and_rejects_oversized() {
        assert_eq!(checked_frame_len(header_with_len(0), "log").unwrap(), 0);
        let cap = u32::try_from(MAX_STREAM_FRAME).unwrap();
        assert_eq!(
            checked_frame_len(header_with_len(cap), "exec").unwrap(),
            MAX_STREAM_FRAME
        );
        assert!(matches!(
            checked_frame_len(header_with_len(cap + 1), "exec"),
            Err(Error::Protocol(_))
        ));
        assert!(matches!(
            checked_frame_len(header_with_len(u32::MAX), "log"),
            Err(Error::Protocol(_))
        ));
    }
}
