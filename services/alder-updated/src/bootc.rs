//! System adapters for `alder-update-core`'s [`Deployments`], [`Registry`], and [`Announce`]
//! ports backed by `bootc` and `skopeo`.
//!
//! Never calls `fwupdmgr` (Claim U9) and never touches groves (Claim U10).

use std::io;
use std::process::Command;

use alder_domain::ImageDigest;
use alder_update_core::{
    Announce, BootcStatus, Deployments, Origin, PortError, Registry, Signature,
};
use serde_json::Value;

/// Captured output of a subprocess execution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandOutput {
    /// Exit code, or `-1` if terminated by signal.
    pub code: i32,
    /// Raw stdout bytes.
    pub stdout: Vec<u8>,
    /// Raw stderr bytes.
    pub stderr: Vec<u8>,
}

impl CommandOutput {
    /// Whether the process exited with status `0`.
    #[must_use]
    pub const fn success(&self) -> bool {
        self.code == 0
    }
}

/// Runs external system tools (`bootc`, `skopeo`). Abstracted for deterministic tests.
pub trait CommandRunner {
    /// Runs `program` with `args` and returns its captured output.
    ///
    /// # Errors
    ///
    /// Returns an I/O error if the program cannot be spawned or waited on.
    fn run(&mut self, program: &str, args: &[&str]) -> io::Result<CommandOutput>;
}

/// Real subprocess runner executing host binaries directly without a shell.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemRunner;

impl CommandRunner for SystemRunner {
    fn run(&mut self, program: &str, args: &[&str]) -> io::Result<CommandOutput> {
        let output = Command::new(program).args(args).output()?;
        Ok(CommandOutput {
            code: output.status.code().unwrap_or(-1),
            stdout: output.stdout,
            stderr: output.stderr,
        })
    }
}

/// Real `bootc` + `skopeo` adapter implementing `alder-update-core`'s ports.
#[derive(Debug)]
pub struct BootcDeployments<R> {
    runner: R,
    origin: Option<Origin>,
    announced: Vec<ImageDigest>,
    last_diagnostic: Option<String>,
}

impl<R> BootcDeployments<R> {
    /// Creates a new adapter wrapping `runner`.
    #[must_use]
    pub const fn new(runner: R) -> Self {
        Self {
            runner,
            origin: None,
            announced: Vec::new(),
            last_diagnostic: None,
        }
    }

    /// Digests announced via [`Announce::update_ready`] since startup.
    #[must_use]
    pub fn announced(&self) -> &[ImageDigest] {
        &self.announced
    }

    /// Access to the underlying runner (for tests).
    #[must_use]
    pub const fn runner(&self) -> &R {
        &self.runner
    }

    /// Mutable access to the underlying runner (for tests).
    pub const fn runner_mut(&mut self) -> &mut R {
        &mut self.runner
    }
}

fn failure_detail(out: &CommandOutput) -> String {
    let stderr = String::from_utf8_lossy(&out.stderr);
    let stderr = stderr.trim();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stdout = stdout.trim();
    match (stderr.is_empty(), stdout.is_empty()) {
        (false, true) => stderr.to_owned(),
        (true, false) => stdout.to_owned(),
        (false, false) => format!("{stderr} | {stdout}"),
        (true, true) => format!("exit code {}", out.code),
    }
}

fn classify_failure(detail: &str) -> PortError {
    let text = detail.to_ascii_lowercase();
    if text.contains("timeout")
        || text.contains("timed out")
        || text.contains("connection reset")
        || text.contains("network is unreachable")
        || text.contains("temporary failure")
        || text.contains("interrupted")
        || text.contains("broken pipe")
    {
        PortError::Interrupted
    } else {
        PortError::Refused
    }
}

fn map_io_error(err: &io::Error) -> PortError {
    match err.kind() {
        io::ErrorKind::Interrupted
        | io::ErrorKind::TimedOut
        | io::ErrorKind::ConnectionReset
        | io::ErrorKind::ConnectionAborted
        | io::ErrorKind::BrokenPipe => PortError::Interrupted,
        _ => PortError::Refused,
    }
}

/// Extracts `status.staged.image.imageDigest` from raw `bootc status --format=json`, even when
/// `downloadOnly` is `true` (which `BootcStatus::parse` intentionally hides from `staged`).
fn raw_staged_digest(bytes: &[u8]) -> Option<String> {
    let doc: Value = serde_json::from_slice(bytes).ok()?;
    doc.pointer("/status/staged/image/imageDigest")
        .and_then(Value::as_str)
        .map(str::to_owned)
}

impl<R> crate::service::DiagnosticPort for BootcDeployments<R> {
    fn clear_diagnostic(&mut self) {
        self.last_diagnostic = None;
    }

    fn last_diagnostic(&self) -> Option<&str> {
        self.last_diagnostic.as_deref()
    }
}

impl<R: CommandRunner> BootcDeployments<R> {
    fn read_status_raw(&mut self) -> Result<(BootcStatus, Vec<u8>), PortError> {
        let out = self
            .runner
            .run("bootc", &["status", "--format=json"])
            .map_err(|e| {
                let detail = e.to_string();
                self.last_diagnostic = Some(detail.clone());
                tracing::warn!(error = %detail, "bootc status failed to run: {detail}");
                map_io_error(&e)
            })?;
        if !out.success() {
            let detail = failure_detail(&out);
            self.last_diagnostic = Some(detail.clone());
            tracing::warn!(code = out.code, stderr = %detail, "bootc status failed: {detail}");
            return Err(classify_failure(&detail));
        }
        let parsed = BootcStatus::parse(&out.stdout).map_err(|e| {
            let detail = e.to_string();
            self.last_diagnostic = Some(detail.clone());
            tracing::warn!(error = %detail, "could not parse bootc status: {detail}");
            PortError::Refused
        })?;
        self.origin = parsed.origin.clone();
        Ok((parsed, out.stdout))
    }
}

impl<R: CommandRunner> Deployments for BootcDeployments<R> {
    fn status(&mut self) -> Result<BootcStatus, PortError> {
        self.read_status_raw().map(|(status, _)| status)
    }

    fn fetch(&mut self, image: &ImageDigest) -> Result<(), PortError> {
        tracing::info!(digest = %image, "downloading system image with bootc");
        let out = self
            .runner
            .run("bootc", &["upgrade", "--download-only", "--quiet"])
            .map_err(|e| {
                let detail = e.to_string();
                self.last_diagnostic = Some(detail.clone());
                tracing::warn!(
                    error = %detail,
                    "bootc upgrade --download-only failed to run: {detail}"
                );
                map_io_error(&e)
            })?;
        if !out.success() {
            let detail = failure_detail(&out);
            self.last_diagnostic = Some(detail.clone());
            tracing::warn!(
                code = out.code,
                stderr = %detail,
                "bootc upgrade --download-only failed: {detail}"
            );
            return Err(classify_failure(&detail));
        }
        Ok(())
    }

    fn verify(&mut self, image: &ImageDigest) -> Result<(), PortError> {
        let (status, raw) = self.read_status_raw()?;
        if status.signature != Signature::ContainerPolicy {
            let detail = "refusing image because signature policy is not containerPolicy";
            self.last_diagnostic = Some(detail.to_owned());
            tracing::warn!(signature = ?status.signature, "{detail}");
            return Err(PortError::Refused);
        }
        // After `bootc upgrade --download-only`, the verified deployment appears under
        // `status.staged` (with `downloadOnly: true` or `false`). Ensure its digest matches.
        let downloaded = raw_staged_digest(&raw);
        if downloaded.as_deref() != Some(image.as_str()) {
            let detail = "downloaded deployment digest did not match expected digest";
            self.last_diagnostic = Some(detail.to_owned());
            tracing::warn!(
                expected = %image,
                found = ?downloaded,
                "{detail}"
            );
            return Err(PortError::Refused);
        }
        tracing::info!(digest = %image, "verified signed deployment under containerPolicy");
        Ok(())
    }

    fn stage(&mut self, image: &ImageDigest) -> Result<(), PortError> {
        tracing::info!(digest = %image, "staging verified system image for next reboot");
        let out = self
            .runner
            .run("bootc", &["upgrade", "--quiet"])
            .map_err(|e| {
                let detail = e.to_string();
                self.last_diagnostic = Some(detail.clone());
                tracing::warn!(error = %detail, "bootc upgrade failed to run: {detail}");
                map_io_error(&e)
            })?;
        if !out.success() {
            let detail = failure_detail(&out);
            self.last_diagnostic = Some(detail.clone());
            tracing::warn!(code = out.code, stderr = %detail, "bootc upgrade failed: {detail}");
            return Err(classify_failure(&detail));
        }
        Ok(())
    }

    fn roll_back(&mut self) -> Result<(), PortError> {
        tracing::info!("queuing bootc rollback for next reboot");
        let out = self.runner.run("bootc", &["rollback"]).map_err(|e| {
            let detail = e.to_string();
            self.last_diagnostic = Some(detail.clone());
            tracing::warn!(error = %detail, "bootc rollback failed to run: {detail}");
            map_io_error(&e)
        })?;
        if !out.success() {
            let detail = failure_detail(&out);
            self.last_diagnostic = Some(detail.clone());
            tracing::warn!(code = out.code, stderr = %detail, "bootc rollback failed: {detail}");
            return Err(classify_failure(&detail));
        }
        Ok(())
    }
}

impl<R: CommandRunner> Registry for BootcDeployments<R> {
    fn newest(&mut self) -> Result<ImageDigest, PortError> {
        let origin = match &self.origin {
            Some(o) => o.clone(),
            None => {
                let status = self.status()?;
                status.origin.ok_or(PortError::Refused)?
            }
        };
        if origin.transport != "registry" {
            let detail = format!(
                "cannot inspect newest digest for non-registry transport {}",
                origin.transport
            );
            self.last_diagnostic = Some(detail.clone());
            tracing::warn!(transport = %origin.transport, "{detail}");
            return Err(PortError::Refused);
        }
        let target = format!("docker://{}", origin.image);
        let out = self
            .runner
            .run(
                "skopeo",
                &["inspect", "--no-tags", "--format", "{{.Digest}}", &target],
            )
            .map_err(|e| {
                let detail = e.to_string();
                self.last_diagnostic = Some(detail.clone());
                tracing::warn!(error = %detail, "skopeo inspect failed to run: {detail}");
                map_io_error(&e)
            })?;
        if !out.success() {
            let detail = failure_detail(&out);
            self.last_diagnostic = Some(detail.clone());
            tracing::warn!(code = out.code, stderr = %detail, "skopeo inspect failed: {detail}");
            return Err(classify_failure(&detail));
        }
        let text = std::str::from_utf8(&out.stdout)
            .map_err(|_| PortError::Refused)?
            .trim();
        ImageDigest::parse(text).map_err(|_| {
            let detail = format!("skopeo returned invalid digest: {text}");
            self.last_diagnostic = Some(detail.clone());
            tracing::warn!(digest = %text, "{detail}");
            PortError::Refused
        })
    }
}

impl<R> Announce for BootcDeployments<R> {
    fn update_ready(&mut self, image: &ImageDigest) -> Result<(), PortError> {
        tracing::info!(digest = %image, "staged system image ready for next reboot");
        self.announced.push(image.clone());
        Ok(())
    }

    fn rolled_back(&mut self, failed: &ImageDigest) -> Result<(), PortError> {
        tracing::info!(
            digest = %failed,
            "automatic rollback from failed system image announced"
        );
        Ok(())
    }
}
