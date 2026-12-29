//! Service orchestration over [`alder_update_core::Driver`], download conditions, and Polkit.

use std::fmt;

use alder_domain::ImageDigest;
use alder_fileops::{FsError, Tree};
use alder_update_core::{
    Announce, BootcStatus, Deployment, Deployments, Driver, DriverError, Input, Loaded, Origin,
    Phase, RecordFile, Registry, Signature,
};
use alder_update_kernel::welcome;
use serde::{Deserialize, Serialize};

use crate::POLKIT_ACTION_MANAGE;
use crate::conditions::{ConditionsSource, skip_reason};
use crate::polkit::{Authority, Caller};

/// Serializable deployment entry exposed by `dev.alderlinux.Update1.Status()`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeploymentSummary {
    /// Image digest (`sha256:...`).
    pub digest: String,
    /// Human-readable version string reported by the image, if any.
    pub version: Option<String>,
}

impl From<&Deployment> for DeploymentSummary {
    fn from(dep: &Deployment) -> Self {
        Self {
            digest: dep.digest.as_str().to_owned(),
            version: dep.version.clone(),
        }
    }
}

/// Serializable update origin exposed by `dev.alderlinux.Update1.Status()`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OriginSummary {
    /// Container image reference.
    pub image: String,
    /// Transport (`registry`, `oci`, etc.).
    pub transport: String,
}

impl From<&Origin> for OriginSummary {
    fn from(origin: &Origin) -> Self {
        Self {
            image: origin.image.clone(),
            transport: origin.transport.clone(),
        }
    }
}

/// JSON summary returned by `dev.alderlinux.Update1.Status()` and emitted on `Changed`.
#[tauten::persisted]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusSummary {
    /// Current state-machine phase name.
    pub state: String,
    /// Currently running deployment.
    pub booted: Option<DeploymentSummary>,
    /// Deployment staged for the next restart, if any.
    pub staged: Option<DeploymentSummary>,
    /// Previous deployment kept for rollback, if any.
    pub rollback: Option<DeploymentSummary>,
    /// Whether a rollback is queued for the next restart.
    pub rollback_queued: bool,
    /// Whether the origin enforces container signature policy.
    pub policy_enforced: bool,
    /// True only when a staged deployment distinct from `booted` waits for restart and no
    /// rollback is queued.
    pub ready_for_reboot: bool,
    /// Configured update origin, if known.
    pub origin: Option<OriginSummary>,
    /// Human-readable diagnostic from the latest check, skip, or refusal, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl StatusSummary {
    /// Builds a summary from the state machine's phase and the latest `bootc status` reading.
    #[must_use]
    pub fn from_parts(phase: Phase, status: Option<&BootcStatus>) -> Self {
        let state = phase_name(phase).to_owned();
        match status {
            Some(s) => {
                let ready_for_reboot = s.staged_ready().is_some();
                Self {
                    state,
                    booted: Some(DeploymentSummary::from(&s.booted)),
                    staged: s.staged.as_ref().map(DeploymentSummary::from),
                    rollback: s.rollback.as_ref().map(DeploymentSummary::from),
                    rollback_queued: s.rollback_queued,
                    policy_enforced: s.signature == Signature::ContainerPolicy,
                    ready_for_reboot,
                    origin: s.origin.as_ref().map(OriginSummary::from),
                    detail: None,
                }
            }
            None => Self {
                state,
                booted: None,
                staged: None,
                rollback: None,
                rollback_queued: false,
                policy_enforced: false,
                ready_for_reboot: false,
                origin: None,
                detail: None,
            },
        }
    }

    /// Converts back into a [`BootcStatus`] when `booted` is present and valid, so the session
    /// notifier can run `alder_update_core::NoticeState::reconcile` directly.
    #[must_use]
    pub fn to_bootc_status(&self) -> Option<BootcStatus> {
        let parse_dep = |d: &DeploymentSummary| -> Option<Deployment> {
            Some(Deployment {
                digest: ImageDigest::parse(&d.digest).ok()?,
                version: d.version.clone(),
            })
        };
        let booted = parse_dep(self.booted.as_ref()?)?;
        let staged = match &self.staged {
            Some(s) => Some(parse_dep(s)?),
            None => None,
        };
        let rollback = match &self.rollback {
            Some(r) => Some(parse_dep(r)?),
            None => None,
        };
        Some(BootcStatus {
            booted,
            staged,
            rollback,
            rollback_queued: self.rollback_queued,
            origin: self.origin.as_ref().map(|o| Origin {
                image: o.image.clone(),
                transport: o.transport.clone(),
            }),
            signature: if self.policy_enforced {
                Signature::ContainerPolicy
            } else {
                Signature::Unrecorded
            },
        })
    }

    /// Encodes as JSON.
    ///
    /// # Errors
    ///
    /// Serialization error (cannot occur for these plain data types).
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }

    /// Decodes from JSON.
    ///
    /// # Errors
    ///
    /// Deserialization error for malformed JSON.
    pub fn from_json(text: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(text)
    }
}

/// Stable lowercase string name for an [`alder_update_core::Phase`].
#[must_use]
pub const fn phase_name(phase: Phase) -> &'static str {
    match phase {
        Phase::Idle => "idle",
        Phase::Checking => "checking",
        Phase::Downloading(_) => "downloading",
        Phase::Verifying(_) => "verifying",
        Phase::Ready(_) => "ready",
        Phase::Staging(_) => "staging",
        Phase::AwaitingFirstBoot(_) => "awaiting_first_boot",
        Phase::AskedToRollBack => "asked_to_roll_back",
        Phase::AutoRollingBack(_) => "auto_rolling_back",
        Phase::RollingBack(_) => "rolling_back",
        Phase::RolledBack(_) => "rolled_back",
        Phase::Failed(_) => "failed",
    }
}

/// Errors returned by [`ServiceBackend`] methods.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServiceError {
    /// Polkit denied the operation.
    NotAuthorized,
    /// Download skipped because `alder-download-rules` conditions were not met.
    ConditionsNotMet(&'static str),
    /// Rollback requested when no rollback deployment exists.
    NoRollback,
    /// Internal or system failure.
    Failed(String),
}

impl fmt::Display for ServiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAuthorized => f.write_str("not authorized"),
            Self::ConditionsNotMet(why) => write!(f, "download conditions not met: {why}"),
            Self::NoRollback => f.write_str("no previous deployment is available for rollback"),
            Self::Failed(msg) => f.write_str(msg),
        }
    }
}

impl std::error::Error for ServiceError {}

impl From<DriverError> for ServiceError {
    fn from(err: DriverError) -> Self {
        Self::Failed(err.to_string())
    }
}

/// Dyn-compatible interface served over `dev.alderlinux.Update1`.
pub trait ServiceBackend {
    /// Read-only deployment status (unprivileged). Returns `(summary, changed)`.
    ///
    /// # Errors
    ///
    /// [`ServiceError`] on failure.
    fn status(&mut self) -> Result<(StatusSummary, bool), ServiceError>;

    /// Polkit-gated update check (respecting `alder-download-rules`). Returns `(summary, changed)`.
    ///
    /// # Errors
    ///
    /// [`ServiceError`] on refusal or failure.
    fn check_now(&mut self, caller: &Caller) -> Result<(StatusSummary, bool), ServiceError>;

    /// Polkit-gated stage request (respecting `alder-download-rules`). Returns `(summary, changed)`.
    ///
    /// # Errors
    ///
    /// [`ServiceError`] on refusal, unmet download conditions, or failure.
    fn stage(&mut self, caller: &Caller) -> Result<(StatusSummary, bool), ServiceError>;

    /// Polkit-gated rollback request. Returns `(summary, changed)`.
    ///
    /// # Errors
    ///
    /// [`ServiceError`] on refusal, missing rollback deployment, or failure.
    fn rollback(&mut self, caller: &Caller) -> Result<(StatusSummary, bool), ServiceError>;

    /// Polkit-gated cancellation of a queued rollback. Returns `(summary, changed)`.
    ///
    /// # Errors
    ///
    /// [`ServiceError`] on refusal or failure.
    fn cancel_rollback(&mut self, caller: &Caller) -> Result<(StatusSummary, bool), ServiceError>;
}

/// Optional diagnostic detail surfaced from the deployment and registry ports.
pub trait DiagnosticPort {
    /// Clears any previously recorded diagnostic before starting a new operation.
    fn clear_diagnostic(&mut self) {}

    /// Returns the latest human-readable diagnostic from a failed or refused command.
    fn last_diagnostic(&self) -> Option<&str> {
        None
    }
}

/// The update service combining [`Driver`], [`ConditionsSource`], and [`Authority`].
pub struct UpdateService<P, T, C, A> {
    driver: Driver<P, T>,
    conditions: C,
    authority: A,
    last_summary: Option<StatusSummary>,
    last_detail: Option<String>,
}

impl<P, T, C, A> UpdateService<P, T, C, A>
where
    P: Deployments + Registry + Announce + DiagnosticPort,
    T: Tree,
    C: ConditionsSource,
    A: Authority,
{
    /// Starts the service from `file`, loading persisted state and performing an initial
    /// read-only status refresh so `Status()` is immediately populated.
    ///
    /// # Errors
    ///
    /// Returns [`FsError`] if the persisted record exists and cannot be read.
    pub fn start(
        ports: P,
        file: RecordFile<T>,
        conditions: C,
        authority: A,
    ) -> Result<(Self, Loaded), FsError> {
        let (mut driver, loaded) = Driver::start(ports, file)?;
        if let Err(e) = driver.send(Input::Look).and_then(|_| driver.run()) {
            tracing::warn!(error = %e, "initial deployment status refresh failed: {e}");
        }
        let initial = StatusSummary::from_parts(driver.state().phase(), driver.last_status());
        let service = Self {
            driver,
            conditions,
            authority,
            last_summary: Some(initial),
            last_detail: None,
        };
        Ok((service, loaded))
    }

    /// Access to the underlying driver (for tests).
    #[must_use]
    pub const fn driver(&self) -> &Driver<P, T> {
        &self.driver
    }

    /// Mutable access to the underlying driver (for tests).
    pub const fn driver_mut(&mut self) -> &mut Driver<P, T> {
        &mut self.driver
    }

    /// Mutable access to the conditions source (for tests).
    pub const fn conditions_mut(&mut self) -> &mut C {
        &mut self.conditions
    }

    /// Mutable access to the Polkit authority (for tests).
    pub const fn authority_mut(&mut self) -> &mut A {
        &mut self.authority
    }

    /// Consumes the service and returns its driver parts, to simulate a reboot in tests.
    pub fn into_parts(self) -> (P, RecordFile<T>, C, A) {
        let (ports, file) = self.driver.into_parts();
        (ports, file, self.conditions, self.authority)
    }

    fn require_auth(&mut self, caller: &Caller, message: &str) -> Result<(), ServiceError> {
        match self
            .authority
            .authorize(caller, POLKIT_ACTION_MANAGE, message)
        {
            Ok(true) => Ok(()),
            Ok(false) => Err(ServiceError::NotAuthorized),
            Err(e) => {
                tracing::warn!(error = %e, "polkit check failed");
                Err(ServiceError::Failed(e))
            }
        }
    }

    fn refresh_summary(&mut self) -> Result<(StatusSummary, bool), ServiceError> {
        self.driver.send(Input::Look)?;
        self.driver.run()?;
        let mut summary =
            StatusSummary::from_parts(self.driver.state().phase(), self.driver.last_status());
        summary.detail = self.last_detail.clone();
        let changed = self.last_summary.as_ref() != Some(&summary);
        self.last_summary = Some(summary.clone());
        Ok((summary, changed))
    }
}

impl<P, T, C, A> ServiceBackend for UpdateService<P, T, C, A>
where
    P: Deployments + Registry + Announce + DiagnosticPort,
    T: Tree,
    C: ConditionsSource,
    A: Authority,
{
    fn status(&mut self) -> Result<(StatusSummary, bool), ServiceError> {
        self.refresh_summary()
    }

    fn check_now(&mut self, caller: &Caller) -> Result<(StatusSummary, bool), ServiceError> {
        self.require_auth(
            caller,
            "Authentication is required to check for system updates",
        )?;
        self.driver.ports_mut().clear_diagnostic();
        self.last_detail = None;
        let conditions = self.conditions.read();
        if let Some(why) = skip_reason(conditions) {
            tracing::info!(
                reason = why,
                "skipping update download under download rules: {why}"
            );
            self.last_detail = Some(why.to_owned());
            return self.refresh_summary();
        }
        self.driver.send(Input::Tick(conditions))?;
        self.driver.run()?;
        self.last_detail = self.driver.ports().last_diagnostic().map(str::to_owned);
        self.refresh_summary()
    }

    fn stage(&mut self, caller: &Caller) -> Result<(StatusSummary, bool), ServiceError> {
        self.require_auth(
            caller,
            "Authentication is required to download and stage a system update",
        )?;
        self.driver.ports_mut().clear_diagnostic();
        self.last_detail = None;
        let conditions = self.conditions.read();
        if !welcome(conditions) {
            let why = skip_reason(conditions).unwrap_or("download conditions are not met");
            tracing::info!(reason = why, "refusing stage under download rules: {why}");
            return Err(ServiceError::ConditionsNotMet(why));
        }
        self.driver.send(Input::Tick(conditions))?;
        self.driver.run()?;
        self.last_detail = self.driver.ports().last_diagnostic().map(str::to_owned);
        self.refresh_summary()
    }

    fn rollback(&mut self, caller: &Caller) -> Result<(StatusSummary, bool), ServiceError> {
        self.require_auth(
            caller,
            "Authentication is required to roll back to the previous system image",
        )?;
        self.driver.ports_mut().clear_diagnostic();
        self.last_detail = None;
        self.driver.send(Input::Look)?;
        self.driver.run()?;
        if self
            .driver
            .last_status()
            .is_none_or(|s| s.rollback.is_none())
        {
            return Err(ServiceError::NoRollback);
        }
        self.driver.send(Input::RollBack)?;
        self.driver.run()?;
        self.last_detail = self.driver.ports().last_diagnostic().map(str::to_owned);
        let (summary, changed) = self.refresh_summary()?;
        if !summary.rollback_queued {
            let msg = self
                .last_detail
                .clone()
                .unwrap_or_else(|| "rollback could not be queued".to_owned());
            return Err(ServiceError::Failed(msg));
        }
        Ok((summary, changed))
    }

    fn cancel_rollback(&mut self, caller: &Caller) -> Result<(StatusSummary, bool), ServiceError> {
        self.require_auth(
            caller,
            "Authentication is required to cancel the queued system rollback",
        )?;
        self.driver.ports_mut().clear_diagnostic();
        self.last_detail = None;
        let (before, before_changed) = self.refresh_summary()?;
        if !before.rollback_queued {
            return Ok((before, before_changed));
        }
        self.driver.ports_mut().roll_back().map_err(|e| {
            let msg = self
                .driver
                .ports()
                .last_diagnostic()
                .map(str::to_owned)
                .unwrap_or_else(|| format!("rollback cancellation failed: {e:?}"));
            ServiceError::Failed(msg)
        })?;
        self.last_detail = self.driver.ports().last_diagnostic().map(str::to_owned);
        let (summary, changed) = self.refresh_summary()?;
        if summary.rollback_queued {
            let msg = self
                .last_detail
                .clone()
                .unwrap_or_else(|| "queued rollback could not be cancelled".to_owned());
            return Err(ServiceError::Failed(msg));
        }
        Ok((summary, changed))
    }
}
