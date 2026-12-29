//! `bootc status --format=json`, parsed. The shape is bootc 1.17.1's `Host`
//! (`bootc internals print-json-schema --of host`). Fields this crate does not use are ignored.

use std::fmt;

use alder_domain::ImageDigest;
use serde_json::Value;

const API_VERSION: &str = "org.containers.bootc/v1";
const KIND: &str = "BootcHost";

/// How the update origin's images are checked (`spec.image.signature`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signature {
    /// `containers-policy.json` decides: what Alder installs.
    ContainerPolicy,
    /// Nothing is checked.
    Insecure,
    /// An ostree remote's keys, for an ostree commit, not an image.
    OstreeRemote,
    /// Nothing is recorded, or something this version does not know.
    Unrecorded,
}

/// Where updates come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    /// The image reference, as bootc records it.
    pub image: String,
    /// `registry`, `oci` and so on.
    pub transport: String,
}

/// One deployment's image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Deployment {
    /// What identifies it.
    pub digest: ImageDigest,
    /// The version the image says it is.
    pub version: Option<String>,
}

/// What `bootc status` says.
#[tauten::persisted]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BootcStatus {
    /// The running image.
    pub booted: Deployment,
    /// The image that takes over at the next restart. A deployment held back with
    /// `--download-only` does not, so it is not here.
    pub staged: Option<Deployment>,
    /// The previous image.
    pub rollback: Option<Deployment>,
    /// A rollback waits for a restart.
    pub rollback_queued: bool,
    /// Where updates come from.
    pub origin: Option<Origin>,
    /// How they are checked.
    pub signature: Signature,
}

/// Why a document is not a status this crate acts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusError {
    /// Not JSON.
    NotJson,
    /// JSON, but not `org.containers.bootc/v1` `BootcHost`.
    NotBootcHost,
    /// No booted image: the system was not deployed from one.
    NotBooted,
    /// A field is of the wrong type, or a required one is missing. Carries its name.
    BadField(&'static str),
}

impl fmt::Display for StatusError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotJson => f.write_str("the status is not JSON"),
            Self::NotBootcHost => f.write_str("the document is not a bootc host status"),
            Self::NotBooted => f.write_str("the running system is not a bootc image"),
            Self::BadField(name) => write!(f, "the status has no usable `{name}`"),
        }
    }
}

impl std::error::Error for StatusError {}

/// A member that is present and not `null`.
fn member<'a>(value: &'a Value, name: &str) -> Option<&'a Value> {
    value.get(name).filter(|v| !v.is_null())
}

fn text(value: &Value, name: &'static str) -> Result<String, StatusError> {
    member(value, name)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or(StatusError::BadField(name))
}

/// The image of one boot entry; `None` for no entry, or one that is not from an image.
fn deployment(status: &Value, name: &'static str) -> Result<Option<Deployment>, StatusError> {
    let Some(entry) = member(status, name) else {
        return Ok(None);
    };
    if !entry.is_object() {
        return Err(StatusError::BadField(name));
    }
    let Some(image) = member(entry, "image") else {
        return Ok(None);
    };
    let Ok(digest) = ImageDigest::parse(&text(image, "imageDigest")?) else {
        return Err(StatusError::BadField("imageDigest"));
    };
    let version = member(image, "version")
        .and_then(Value::as_str)
        .map(str::to_owned);
    Ok(Some(Deployment { digest, version }))
}

fn flag(value: &Value, name: &'static str) -> Result<bool, StatusError> {
    match member(value, name) {
        None => Ok(false),
        Some(v) => v.as_bool().ok_or(StatusError::BadField(name)),
    }
}

impl BootcStatus {
    /// Parses a status document. Total over arbitrary bytes.
    ///
    /// # Errors
    ///
    /// [`StatusError`] for anything that is not a bootc host status with a booted image.
    pub fn parse(bytes: &[u8]) -> Result<Self, StatusError> {
        let Ok(document) = serde_json::from_slice::<Value>(bytes) else {
            return Err(StatusError::NotJson);
        };
        let is = |name, want| member(&document, name).and_then(Value::as_str) == Some(want);
        if !is("apiVersion", API_VERSION) || !is("kind", KIND) {
            return Err(StatusError::NotBootcHost);
        }
        let status = member(&document, "status").ok_or(StatusError::BadField("status"))?;
        let booted = deployment(status, "booted")?.ok_or(StatusError::NotBooted)?;
        let held_back = match member(status, "staged") {
            Some(entry) => flag(entry, "downloadOnly")?,
            None => false,
        };
        let staged = deployment(status, "staged")?.filter(|_| !held_back);

        let image = member(&document, "spec").and_then(|spec| member(spec, "image"));
        let origin = match image {
            Some(image) => Some(Origin {
                image: text(image, "image")?,
                transport: text(image, "transport")?,
            }),
            None => None,
        };
        let signature = match image.and_then(|image| member(image, "signature")) {
            Some(Value::String(s)) if s == "containerPolicy" => Signature::ContainerPolicy,
            Some(Value::String(s)) if s == "insecure" => Signature::Insecure,
            Some(v) if member(v, "ostreeRemote").is_some() => Signature::OstreeRemote,
            Some(_) | None => Signature::Unrecorded,
        };
        Ok(Self {
            booted,
            staged,
            rollback: deployment(status, "rollback")?,
            rollback_queued: flag(status, "rollbackQueued")?,
            origin,
            signature,
        })
    }

    /// The staged deployment waiting for the next restart, if any.
    ///
    /// Returns `None` when a rollback is queued or when `staged` matches the already-booted digest
    /// (Claim U8: never treat the running image as a pending update).
    #[must_use]
    pub fn staged_ready(&self) -> Option<&Deployment> {
        if self.rollback_queued {
            return None;
        }
        self.staged
            .as_ref()
            .filter(|staged| staged.digest != self.booted.digest)
    }

    /// The part the machine decides on. `None` cannot happen (see [`crate::to_kernel`]).
    #[must_use]
    pub fn reading(&self) -> Option<alder_update_kernel::Status> {
        let of = |d: &Option<Deployment>| d.as_ref().and_then(|d| crate::to_kernel(&d.digest));
        Some(alder_update_kernel::Status {
            booted: crate::to_kernel(&self.booted.digest)?,
            staged: of(&self.staged),
            rollback: of(&self.rollback),
            rollback_queued: self.rollback_queued,
            policy_enforced: self.signature == Signature::ContainerPolicy,
        })
    }
}
