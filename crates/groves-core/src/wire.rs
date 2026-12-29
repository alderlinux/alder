//! Podman's libpod response types, as recorded in
//! `crates/adapters/groves-podman/tests/fixtures`. Fields Groves does not use are not
//! declared; fields Podman may omit have defaults, so a newer or older Podman
//! (4.9, 5.x, 6.x) still parses.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// `GET /libpod/containers/json` element.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "PascalCase", default)]
pub struct ContainerSummary {
    /// Full container ID.
    pub id: String,
    /// Names (Podman gives one).
    pub names: Vec<String>,
    /// Image reference as created.
    pub image: String,
    /// Image ID.
    #[serde(rename = "ImageID")]
    pub image_id: String,
    /// `running`, `exited`, `created`, `configured`, `paused`, `stopping`...
    pub state: String,
    /// Labels.
    pub labels: Option<BTreeMap<String, String>>,
    /// Creation time (RFC 3339).
    pub created: String,
    /// Start time, Unix seconds.
    pub started_at: i64,
}

impl ContainerSummary {
    /// The first name.
    #[must_use]
    pub fn name(&self) -> &str {
        self.names.first().map_or("", String::as_str)
    }

    /// A label's value.
    #[must_use]
    pub fn label(&self, key: &str) -> Option<&str> {
        self.labels
            .as_ref()
            .and_then(|m| m.get(key))
            .map(String::as_str)
    }

    /// Whether the container is running.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.state == "running"
    }
}

/// One mount reported by `GET /libpod/containers/{id}/json`.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "PascalCase", default)]
pub struct InspectMount {
    /// Mount type, e.g. `bind`, `tmpfs`, `volume`.
    #[serde(rename = "Type")]
    pub kind: String,
    /// Host source path for bind mounts.
    pub source: String,
    /// Container destination path.
    pub destination: String,
    /// Whether mounted read-write.
    #[serde(rename = "RW")]
    pub rw: bool,
}

/// `GET /libpod/containers/{name}/json?size=true`.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "PascalCase", default)]
pub struct ContainerInspect {
    /// Full ID.
    pub id: String,
    /// Name.
    pub name: String,
    /// The image the container was made from, by name.
    pub image_name: String,
    /// Digest of that image.
    pub image_digest: String,
    /// Size of the container's writable layer.
    pub size_rw: Option<i64>,
    /// Size of the whole root filesystem.
    pub size_root_fs: Option<i64>,
    /// Active mounts inside the container.
    pub mounts: Vec<InspectMount>,
    /// State.
    pub state: InspectState,
    /// Configuration.
    pub config: InspectConfig,
    /// What the container was made to use.
    pub host_config: InspectHostConfig,
}

/// The host-config block of an inspect: the limits the container runs under.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "PascalCase", default)]
pub struct InspectHostConfig {
    /// Processor limit in billionths of a core; `0` is no limit.
    pub nano_cpus: i64,
    /// Memory limit in bytes; `0` is no limit.
    pub memory: i64,
}

/// The state block of an inspect.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "PascalCase", default)]
pub struct InspectState {
    /// `running`, `exited`...
    pub status: String,
    /// Whether it is running.
    pub running: bool,
    /// Exit code of the last run.
    pub exit_code: i64,
    /// Error text, when it failed to start.
    pub error: String,
    /// RFC 3339.
    pub started_at: String,
    /// RFC 3339.
    pub finished_at: String,
    /// The cgroup v2 path of the running container, relative to the cgroup mount (`State.CgroupPath`).
    /// Empty when it is not running. Its processes are at it or below it; conmon is not.
    pub cgroup_path: String,
}

/// The config block of an inspect.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "PascalCase", default)]
pub struct InspectConfig {
    /// Labels.
    pub labels: Option<BTreeMap<String, String>>,
    /// `KEY=value` strings.
    pub env: Option<Vec<String>>,
    /// Entrypoint.
    pub entrypoint: Option<StringOrList>,
    /// Command.
    pub cmd: Option<Vec<String>>,
}

/// Podman gives some fields as a string and some as a list.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(untagged)]
pub enum StringOrList {
    /// A list.
    List(Vec<String>),
    /// A string.
    Text(String),
}

/// `GET /libpod/containers/stats` envelope.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "PascalCase", default)]
pub struct StatsReport {
    /// Podman's error, if any.
    pub error: Option<StatsError>,
    /// One entry per container.
    pub stats: Vec<ContainerStats>,
}

/// An error inside a stats report.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "PascalCase", default)]
pub struct StatsError {
    /// Message.
    pub message: String,
}

/// One container's counters at one instant. All integers: CPU in
/// nanoseconds, memory in bytes.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "PascalCase", default)]
pub struct ContainerStats {
    /// Full ID.
    #[serde(rename = "ContainerID")]
    pub container_id: String,
    /// Name.
    pub name: String,
    /// Cumulative CPU time used.
    #[serde(rename = "CPUNano")]
    pub cpu_nano: u64,
    /// Host clock at the sample.
    pub system_nano: u64,
    /// Resident memory.
    pub mem_usage: u64,
    /// The limit; the host's memory when there is none.
    pub mem_limit: u64,
}

/// `GET /libpod/images/json` element.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "PascalCase", default)]
pub struct ImageSummary {
    /// ID.
    pub id: String,
    /// Names (`repo:tag`).
    pub names: Option<Vec<String>>,
    /// Size in bytes, when Podman reported it (`None` when omitted or `null`).
    pub size: Option<u64>,
    /// Digest.
    pub digest: String,
    /// Containers using it.
    pub containers: i64,
}

/// One line of `GET /libpod/events`.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct Event {
    /// `container`, `image`...
    #[serde(rename = "Type")]
    pub kind: String,
    /// `start`, `died`, `remove`...
    #[serde(rename = "Action")]
    pub action: String,
    /// Who.
    #[serde(rename = "Actor")]
    pub actor: EventActor,
    /// Unix nanoseconds.
    #[serde(rename = "timeNano")]
    pub time_nano: i64,
}

/// The subject of an event.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct EventActor {
    /// Container or image ID.
    #[serde(rename = "ID")]
    pub id: String,
    /// Attributes, including `name` and the labels.
    #[serde(rename = "Attributes")]
    pub attributes: BTreeMap<String, String>,
}

/// One line of a pull stream.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct PullLine {
    /// Human text from the puller, such as `Copying blob sha256:...`.
    pub stream: Option<String>,
    /// An error.
    pub error: Option<String>,
    /// The final line: the image ID.
    pub id: Option<String>,
}

/// What a pull line means.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PullProgress {
    /// A layer started copying.
    Blob {
        /// Short digest.
        short: String,
    },
    /// Another step the puller reported, such as "Getting image source signatures".
    Step(String),
    /// Finished; the image ID.
    Done(String),
    /// Failed.
    Failed(String),
}

impl PullLine {
    /// Interpret the line.
    #[must_use]
    pub fn progress(&self) -> Option<PullProgress> {
        if let Some(e) = &self.error {
            return Some(PullProgress::Failed(e.clone()));
        }
        if let Some(id) = &self.id {
            return Some(PullProgress::Done(id.clone()));
        }
        let text = self.stream.as_deref()?.trim();
        if text.is_empty() {
            return None;
        }
        if let Some(rest) = text.strip_prefix("Copying blob ") {
            let digest = rest.trim_start_matches("sha256:");
            let short: String = digest.chars().take(12).collect();
            return Some(PullProgress::Blob { short });
        }
        Some(PullProgress::Step(text.to_owned()))
    }
}

/// Podman's error body.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct ApiError {
    /// Go error chain.
    pub cause: String,
    /// Text.
    pub message: String,
    /// HTTP status.
    pub response: u16,
}

/// `GET /libpod/version`, `Components` omitted.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "PascalCase", default)]
pub struct VersionInfo {
    /// Podman's version, e.g. `5.7.0`.
    pub version: String,
    /// The API version.
    #[serde(rename = "ApiVersion")]
    pub api_version: String,
    /// The oldest API version it speaks.
    pub min_api_version: String,
}

/// `GET /libpod/exec/{id}/json`.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "PascalCase", default)]
pub struct ExecInspect {
    /// Exit code.
    pub exit_code: i64,
    /// Still running.
    pub running: bool,
}

/// Body of an exec creation that answers `{ "Id": ... }`.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "PascalCase", default)]
pub struct IdResponse {
    /// ID.
    pub id: String,
}

/// A parsed `major.minor.patch`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemVer {
    /// Major.
    pub major: u32,
    /// Minor.
    pub minor: u32,
    /// Patch.
    pub patch: u32,
}

impl SemVer {
    /// Parse `5.7.0` (extra suffixes such as `-dev` are ignored).
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let mut it = text.trim().split('.');
        let major = it.next()?.parse().ok()?;
        let minor = it.next()?.parse().ok()?;
        let patch_text = it.next().unwrap_or("0");
        let digits: String = patch_text
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        let patch = digits.parse().unwrap_or(0);
        Some(Self {
            major,
            minor,
            patch,
        })
    }
}

/// Oldest Podman Groves supports. Podman 4.9 is supported by leaving `size` out of the
/// user namespace (see [`KeepId`]).
pub const MIN_PODMAN: SemVer = SemVer {
    major: 4,
    minor: 9,
    patch: 0,
};

/// First Podman release whose `--userns=keep-id` accepts the `size=` option. Podman's
/// release notes, <https://github.com/containers/podman/blob/main/RELEASE_NOTES.md>, section
/// `## 5.4.0`, Features: "The `--userns=keep-id` option for the `podman run`, `podman
/// create`, and `podman pod create` commands now supports a new option,
/// `--userns=keep-id:size=`, to configure the size of the user namespace" (containers/podman
/// #24837). Releases 4.3 to 5.3 take `keep-id:uid=,gid=` only, so 4.9 answers "unknown
/// option specified: size" (groves#16, closed).
pub const KEEP_ID_SIZE_SINCE: SemVer = SemVer {
    major: 5,
    minor: 4,
    patch: 0,
};

/// How the user namespace of a grove is requested from the Podman at hand: a Podman
/// capability, decided once from its version and carried as a value, never as a flag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeepId {
    /// Plain `keep-id`: Podman before [`KEEP_ID_SIZE_SINCE`].
    Plain,
    /// `keep-id:size=65536`, as Distrobox asks for it.
    Sized,
}

impl KeepId {
    /// The mode a Podman of this version accepts. Total and monotone in the version.
    #[must_use]
    pub fn for_podman(version: SemVer) -> Self {
        if version >= KEEP_ID_SIZE_SINCE {
            Self::Sized
        } else {
            Self::Plain
        }
    }

    /// The same, from the text of `/version`; `None` when it does not parse.
    #[must_use]
    pub fn for_podman_text(version: &str) -> Option<Self> {
        SemVer::parse(version).map(Self::for_podman)
    }

    /// The `value` of the `keep-id` namespace in the create request.
    #[must_use]
    pub fn option(self) -> Option<&'static str> {
        match self {
            Self::Plain => None,
            Self::Sized => Some("size=65536"),
        }
    }
}

#[cfg(test)]
mod keep_id_tests {
    use super::*;

    #[test]
    fn boundary_is_5_4() {
        for (v, want) in [
            ("4.9.3", KeepId::Plain),
            ("4.9.5", KeepId::Plain),
            ("5.0.0", KeepId::Plain),
            ("5.3.2", KeepId::Plain),
            ("5.4.0", KeepId::Sized),
            ("5.4.0-dev", KeepId::Sized),
            ("5.7.0", KeepId::Sized),
            ("6.0.0", KeepId::Sized),
        ] {
            assert_eq!(KeepId::for_podman_text(v), Some(want), "{v}");
        }
        assert_eq!(KeepId::for_podman_text("garbage"), None);
        assert_eq!(KeepId::for_podman_text(""), None);
    }

    #[test]
    fn options() {
        assert_eq!(KeepId::Plain.option(), None);
        assert_eq!(KeepId::Sized.option(), Some("size=65536"));
    }

    #[test]
    fn image_summary_distinguishes_omitted_null_zero_and_positive_size() {
        let missing: ImageSummary = serde_json::from_str(r#"{"Id":"a"}"#).expect("missing Size");
        let explicit_null: ImageSummary =
            serde_json::from_str(r#"{"Id":"b","Size":null}"#).expect("null Size");
        let explicit_zero: ImageSummary =
            serde_json::from_str(r#"{"Id":"c","Size":0}"#).expect("zero Size");
        let positive: ImageSummary =
            serde_json::from_str(r#"{"Id":"d","Size":16174700}"#).expect("positive Size");

        assert_eq!(missing.size, None);
        assert_eq!(explicit_null.size, None);
        assert_eq!(explicit_zero.size, Some(0));
        assert_eq!(positive.size, Some(16_174_700));
    }
}
