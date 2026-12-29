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
}

impl<R> BootcDeployments<R> {
    /// Creates a new adapter wrapping `runner`.
    #[must_use]
    pub const fn new(runner: R) -> Self {
        Self {
            runner,
            origin: None,
            announced: Vec::new(),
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

fn classify_failure(stderr: &[u8]) -> PortError {
    let text = String::from_utf8_lossy(stderr).to_ascii_lowercase();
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

impl<R: CommandRunner> BootcDeployments<R> {
    fn read_status_raw(&mut self) -> Result<(BootcStatus, Vec<u8>), PortError> {
        let out = self
            .runner
            .run("bootc", &["status", "--format=json"])
            .map_err(|e| {
                tracing::warn!(error = %e, "bootc status failed to run");
                map_io_error(&e)
            })?;
        if !out.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            tracing::warn!(code = out.code, stderr = %stderr.trim(), "bootc status failed");
            return Err(classify_failure(&out.stderr));
        }
        let parsed = BootcStatus::parse(&out.stdout).map_err(|e| {
            tracing::warn!(error = %e, "could not parse bootc status");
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
                tracing::warn!(error = %e, "bootc upgrade --download-only failed to run");
                map_io_error(&e)
            })?;
        if !out.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            tracing::warn!(
                code = out.code,
                stderr = %stderr.trim(),
                "bootc upgrade --download-only failed"
            );
            return Err(classify_failure(&out.stderr));
        }
        Ok(())
    }

    fn verify(&mut self, image: &ImageDigest) -> Result<(), PortError> {
        let (status, raw) = self.read_status_raw()?;
        if status.signature != Signature::ContainerPolicy {
            tracing::warn!(
                signature = ?status.signature,
                "refusing image because signature policy is not containerPolicy"
            );
            return Err(PortError::Refused);
        }
        // After `bootc upgrade --download-only`, the verified deployment appears under
        // `status.staged` (with `downloadOnly: true` or `false`). Ensure its digest matches.
        let downloaded = raw_staged_digest(&raw);
        if downloaded.as_deref() != Some(image.as_str()) {
            tracing::warn!(
                expected = %image,
                found = ?downloaded,
                "downloaded deployment digest did not match expected digest"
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
                tracing::warn!(error = %e, "bootc upgrade failed to run");
                map_io_error(&e)
            })?;
        if !out.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            tracing::warn!(code = out.code, stderr = %stderr.trim(), "bootc upgrade failed");
            return Err(classify_failure(&out.stderr));
        }
        Ok(())
    }

    fn roll_back(&mut self) -> Result<(), PortError> {
        tracing::info!("queuing bootc rollback for next reboot");
        let out = self.runner.run("bootc", &["rollback"]).map_err(|e| {
            tracing::warn!(error = %e, "bootc rollback failed to run");
            map_io_error(&e)
        })?;
        if !out.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            tracing::warn!(code = out.code, stderr = %stderr.trim(), "bootc rollback failed");
            return Err(classify_failure(&out.stderr));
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
            tracing::warn!(
                transport = %origin.transport,
                "cannot inspect newest digest for non-registry transport"
            );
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
                tracing::warn!(error = %e, "skopeo inspect failed to run");
                map_io_error(&e)
            })?;
        if !out.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            tracing::warn!(code = out.code, stderr = %stderr.trim(), "skopeo inspect failed");
            return Err(classify_failure(&out.stderr));
        }
        let text = std::str::from_utf8(&out.stdout)
            .map_err(|_| PortError::Refused)?
            .trim();
        ImageDigest::parse(text).map_err(|_| {
            tracing::warn!(digest = %text, "skopeo returned invalid digest");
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
