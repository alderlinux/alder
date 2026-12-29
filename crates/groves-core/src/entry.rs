//! Explicit folder entry for a grove (#1008): typed entry arguments, verified mount-scope
//! checks, and target-namespace working-directory resolution.
//!
//! Pure domain logic (no I/O, no filesystem reads, no shell interpolation). Callers pass the
//! container inspection returned by Podman for the pinned full container ID, plus the exit status
//! and stdout of the target-namespace probe executed as separate positional parameters.

use crate::definition::{LABEL_ID, LABEL_MANAGER, MANAGER_DISTROBOX};
use crate::jobs::Pin;
use crate::wire::{ContainerInspect, InspectMount};
use core::fmt;
use groves_kernel::GroveName;
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

/// Exit codes returned by [`NAMESPACE_PROBE_SCRIPT`] so Groves distinguishes a genuinely missing
/// in-scope folder from link escapes, non-directories, permission errors, and probe failures.
pub mod probe_exit {
    /// Target exists as a directory inside the verified home; stdout carries its canonical path.
    pub const EXISTS: i64 = 0;
    /// Target does not exist inside an accessible verified ancestor (in-grove fallback permitted).
    pub const MISSING: i64 = 10;
    /// Target or an ancestor is a symlink escaping the verified home.
    pub const LINK_ESCAPE: i64 = 11;
    /// Target or an existing ancestor is not a directory.
    pub const NOT_DIRECTORY: i64 = 12;
    /// Target or an existing ancestor cannot be traversed (permission denied or inaccessible).
    pub const PERMISSION_DENIED: i64 = 13;
    /// The verified grove home itself cannot be entered inside the container.
    pub const HOME_UNAVAILABLE: i64 = 14;
}

/// POSIX `sh` script that checks an explicit working directory inside the container's own mount
/// namespace. Receives `$1` = verified home and `$2` = requested absolute path as separate
/// positional arguments (never interpolated).
///
/// Outputs the canonical path via `printf '%s'` on exit 0; never creates directories and never
/// falls back outside `$1`.
pub const NAMESPACE_PROBE_SCRIPT: &str = r#"
set -u
home=$1
target=$2

in_scope() {
  case "$1" in
    "$2"|"$2"/*) return 0 ;;
    *) return 1 ;;
  esac
}

home_real=$(cd -P -- "$home" 2>/dev/null && pwd -P) || exit 14
[ -n "$home_real" ] || exit 14

if [ -L "$target" ] && [ ! -e "$target" ]; then
  exit 11
fi

if [ -e "$target" ]; then
  if [ ! -d "$target" ]; then
    exit 12
  fi
  target_real=$(cd -P -- "$target" 2>/dev/null && pwd -P) || exit 13
  in_scope "$target_real" "$home_real" || exit 11
  printf '%s' "$target_real"
  exit 0
fi

# Target does not exist. Walk existing ancestors up to $home to distinguish a genuinely missing
# descendant from a permission error, non-directory ancestor, or symlink escaping $home.
cur=$target
while [ "$cur" != "$home" ] && [ "$cur" != "/" ] && [ -n "$cur" ]; do
  parent=${cur%/*}
  [ -n "$parent" ] || parent="/"
  if [ -L "$parent" ] && [ ! -e "$parent" ]; then
    exit 11
  fi
  if [ -e "$parent" ]; then
    if [ ! -d "$parent" ]; then
      exit 12
    fi
    if [ ! -x "$parent" ]; then
      exit 13
    fi
    parent_real=$(cd -P -- "$parent" 2>/dev/null && pwd -P) || exit 13
    in_scope "$parent_real" "$home_real" || exit 11
    exit 10
  fi
  cur=$parent
done

exit 10
"#;

/// Why an explicit folder path cannot be formatted into an entry request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FolderError {
    /// Empty path.
    Empty,
    /// Not valid UTF-8 (lossy conversion is refused).
    NonUtf8,
    /// Contains a NUL byte.
    ContainsNul,
    /// Not an absolute path.
    NotAbsolute,
    /// Contains `..` traversal or a non-POSIX prefix.
    Traversal,
}

impl fmt::Display for FolderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("folder path is empty"),
            Self::NonUtf8 => f.write_str("folder path is not valid UTF-8"),
            Self::ContainsNul => f.write_str("folder path contains a NUL byte"),
            Self::NotAbsolute => f.write_str("folder path must be absolute"),
            Self::Traversal => f.write_str("folder path must not contain traversal components"),
        }
    }
}

impl std::error::Error for FolderError {}

/// Validate and normalize an explicit folder path (stripping redundant `/` and `.` components
/// while rejecting relative paths, `..` traversal, non-UTF-8 bytes, and NUL).
///
/// # Errors
///
/// [`FolderError`] when the path is invalid.
pub fn validate_folder_path(path: &Path) -> Result<String, FolderError> {
    let raw = path.to_str().ok_or(FolderError::NonUtf8)?;
    if raw.is_empty() {
        return Err(FolderError::Empty);
    }
    if raw.contains('\0') {
        return Err(FolderError::ContainsNul);
    }
    if !path.is_absolute() {
        return Err(FolderError::NotAbsolute);
    }
    let mut segments: Vec<&str> = Vec::new();
    for component in path.components() {
        match component {
            Component::RootDir | Component::CurDir => {}
            Component::ParentDir | Component::Prefix(_) => return Err(FolderError::Traversal),
            Component::Normal(part) => {
                let s = part.to_str().ok_or(FolderError::NonUtf8)?;
                segments.push(s);
            }
        }
    }
    if segments.is_empty() {
        Ok("/".to_owned())
    } else {
        Ok(format!("/{}", segments.join("/")))
    }
}

/// A typed Groves entry request (`groves enter NAME [--expect PIN] [--folder PATH]`).
///
/// Shared between Terminal, `alder-apps`'s `RunInTerminal` planner, and Groves' CLI so there is
/// no private syntax and no shell interpolation.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct EntryRequest {
    /// The target grove.
    pub grove: GroveName,
    /// Optional pinned container identity (`GROVE_ID:CONTAINER_ID` or `adopted:CONTAINER_ID`).
    pub expect: Option<Pin>,
    /// Optional explicit absolute in-grove directory.
    pub folder: Option<PathBuf>,
}

impl EntryRequest {
    /// Plain entry into `grove`.
    #[must_use]
    pub fn new(grove: GroveName) -> Self {
        Self {
            grove,
            expect: None,
            folder: None,
        }
    }

    /// Pin this entry request to an observed container identity.
    #[must_use]
    pub fn with_expect(mut self, expect: Pin) -> Self {
        self.expect = Some(expect);
        self
    }

    /// Request an explicit working directory inside the grove.
    #[must_use]
    pub fn with_folder(mut self, folder: PathBuf) -> Self {
        self.folder = Some(folder);
        self
    }

    /// Format as arguments after `groves` (`["enter", NAME, ...]`).
    ///
    /// # Errors
    ///
    /// [`FolderError`] when `folder` is present and invalid (non-UTF-8, relative, traversal, NUL).
    pub fn to_subcommand_args(&self) -> Result<Vec<String>, FolderError> {
        let mut args = vec!["enter".to_owned(), self.grove.as_str().to_owned()];
        if let Some(pin) = &self.expect {
            args.push("--expect".to_owned());
            args.push(pin.text());
        }
        if let Some(folder) = &self.folder {
            let clean = validate_folder_path(folder)?;
            args.push("--folder".to_owned());
            args.push(clean);
        }
        Ok(args)
    }

    /// Format as a full command argv (`["groves", "enter", NAME, ...]`) for `RunInTerminal` and
    /// Terminal's child spawn.
    ///
    /// # Errors
    ///
    /// [`FolderError`] when `folder` is present and invalid.
    pub fn to_command_argv(&self) -> Result<Vec<String>, FolderError> {
        let mut argv = vec!["groves".to_owned()];
        argv.extend(self.to_subcommand_args()?);
        Ok(argv)
    }
}

/// Why `groves enter ...` arguments failed to parse.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EntryParseError {
    /// Missing grove name.
    MissingGrove,
    /// Invalid grove name.
    BadGrove(String),
    /// Unknown flag or unexpected positional argument.
    UnknownArg(String),
    /// Flag without its required value.
    MissingValue(&'static str),
    /// Flag given more than once.
    DuplicateFlag(&'static str),
    /// Non-UTF-8 argument.
    NonUtf8,
    /// Malformed `--expect` value.
    BadExpect,
    /// Invalid `--folder` value.
    BadFolder(FolderError),
}

impl fmt::Display for EntryParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingGrove => f.write_str("enter requires a grove name"),
            Self::BadGrove(e) => write!(f, "invalid grove name: {e}"),
            Self::UnknownArg(a) => write!(f, "unexpected argument {a}"),
            Self::MissingValue(flag) => write!(f, "{flag} requires a value"),
            Self::DuplicateFlag(flag) => write!(f, "{flag} may only be specified once"),
            Self::NonUtf8 => f.write_str("arguments must be valid UTF-8"),
            Self::BadExpect => {
                f.write_str("--expect wants GROVE_ID:CONTAINER_ID or adopted:CONTAINER_ID")
            }
            Self::BadFolder(e) => write!(f, "--folder: {e}"),
        }
    }
}

impl std::error::Error for EntryParseError {}

/// Parse the arguments after `enter` (`[NAME, (--expect PIN)?, (--folder PATH)?]`), accepting
/// `--expect` and `--folder` in either order.
///
/// # Errors
///
/// [`EntryParseError`] for malformed names, flags, duplicates, missing values, non-UTF-8 or
/// invalid folder paths.
pub fn parse_enter_args(args: &[OsString]) -> Result<EntryRequest, EntryParseError> {
    let mut it = args.iter();
    let name_raw = it.next().ok_or(EntryParseError::MissingGrove)?;
    let name_str = name_raw.to_str().ok_or(EntryParseError::NonUtf8)?;
    let grove = GroveName::parse(name_str).map_err(|e| EntryParseError::BadGrove(e.to_string()))?;
    let mut expect: Option<Pin> = None;
    let mut folder: Option<PathBuf> = None;
    while let Some(flag_raw) = it.next() {
        let flag = flag_raw.to_str().ok_or(EntryParseError::NonUtf8)?;
        match flag {
            "--expect" => {
                if expect.is_some() {
                    return Err(EntryParseError::DuplicateFlag("--expect"));
                }
                let val = it
                    .next()
                    .ok_or(EntryParseError::MissingValue("--expect"))?
                    .to_str()
                    .ok_or(EntryParseError::NonUtf8)?;
                expect = Some(Pin::parse(val).ok_or(EntryParseError::BadExpect)?);
            }
            "--folder" => {
                if folder.is_some() {
                    return Err(EntryParseError::DuplicateFlag("--folder"));
                }
                let val = it.next().ok_or(EntryParseError::MissingValue("--folder"))?;
                let clean =
                    validate_folder_path(Path::new(val)).map_err(EntryParseError::BadFolder)?;
                folder = Some(PathBuf::from(clean));
            }
            other => return Err(EntryParseError::UnknownArg(other.to_owned())),
        }
    }
    Ok(EntryRequest {
        grove,
        expect,
        folder,
    })
}

/// Which verified bind mount backs a validated explicit folder inside the container (#1074).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MountBacking {
    /// Backed by the grove's own verified home bind mount.
    Home {
        /// Verified host source path of the home mount.
        source: String,
    },
    /// Backed by the shared `Projects` bind mount overlaid at `<home>/Projects` (never the hidden
    /// host shadow directory).
    SharedProjects {
        /// Verified host source path of the shared `Projects` mount.
        source: String,
        /// Container destination path (`<home>/Projects`).
        mount_dest: String,
    },
}

/// An explicit folder that passed container-identity and mount-table verification before probing
/// the target namespace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedExplicitFolder {
    /// Container's verified `HOME` directory.
    pub home: String,
    /// Normalized absolute in-grove directory requested by the caller.
    pub requested: String,
    /// Verified mount backing `requested` inside the container.
    pub backing: MountBacking,
}

impl VerifiedExplicitFolder {
    /// Build the positional argv for executing [`NAMESPACE_PROBE_SCRIPT`] inside the container.
    #[must_use]
    pub fn probe_argv(&self) -> Vec<String> {
        vec![
            "sh".to_owned(),
            "-c".to_owned(),
            NAMESPACE_PROBE_SCRIPT.to_owned(),
            "--".to_owned(),
            self.home.clone(),
            self.requested.clone(),
        ]
    }
}

/// Final working-directory decision for explicit-folder entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResolvedWorkdir {
    /// The requested folder exists in scope inside the container's namespace.
    Explicit(String),
    /// The requested folder is missing in scope; fall back strictly inside the same grove's
    /// verified home with a visible notice on stderr.
    FallbackHome {
        /// Verified home of the same grove.
        home: String,
        /// Missing folder that was requested.
        missing: String,
        /// Visible notice for stderr (never retargets to host).
        notice: String,
    },
}

impl ResolvedWorkdir {
    /// The working directory to pass as `ExecSpec::working_dir`.
    #[must_use]
    pub fn dir(&self) -> &str {
        match self {
            Self::Explicit(d) => d,
            Self::FallbackHome { home, .. } => home,
        }
    }

    /// Notice to print to stderr before opening the shell, if fallback occurred.
    #[must_use]
    pub fn notice(&self) -> Option<&str> {
        match self {
            Self::Explicit(_) => None,
            Self::FallbackHome { notice, .. } => Some(notice),
        }
    }
}

/// Why an explicit folder entry was refused rather than opening a different directory or host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EntryRefusal {
    /// Folder path syntax is invalid (relative, traversal, NUL, non-UTF-8).
    InvalidFolder(FolderError),
    /// Container could not be inspected or identity labels do not match the pinned selection.
    UnverifiableIdentity,
    /// Container `HOME` or its bind mount could not be verified (never falls back to host home).
    UnverifiableHome,
    /// Requested directory lies outside the grove's verified home (e.g. another grove or host).
    OutOfScope,
    /// An unexpected mount overlays the requested directory inside the container.
    UnexpectedMount,
    /// Symlink escape detected inside the target container namespace.
    LinkEscape,
    /// Target path (or an ancestor) is not a directory.
    NotDirectory,
    /// Target path (or an ancestor) cannot be accessed due to permissions.
    PermissionDenied,
    /// Target-namespace probe failed or returned an ambiguous result.
    ProbeFailed,
}

impl fmt::Display for EntryRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidFolder(e) => write!(f, "refusing invalid folder: {e}"),
            Self::UnverifiableIdentity => {
                f.write_str("refusing folder entry: container identity could not be verified")
            }
            Self::UnverifiableHome => {
                f.write_str("refusing folder entry: grove home mount could not be verified")
            }
            Self::OutOfScope => {
                f.write_str("refusing folder entry: folder is outside this grove's verified home")
            }
            Self::UnexpectedMount => {
                f.write_str("refusing folder entry: unexpected mount covers the requested folder")
            }
            Self::LinkEscape => f.write_str(
                "refusing folder entry: folder resolves outside this grove's verified home",
            ),
            Self::NotDirectory => f.write_str("refusing folder entry: path is not a directory"),
            Self::PermissionDenied => {
                f.write_str("refusing folder entry: permission denied accessing folder")
            }
            Self::ProbeFailed => {
                f.write_str("refusing folder entry: could not verify folder inside the grove")
            }
        }
    }
}

impl std::error::Error for EntryRefusal {}

fn path_is_within(path: &str, base: &str) -> bool {
    if base == "/" {
        path.starts_with('/')
    } else {
        path == base
            || path
                .strip_prefix(base)
                .is_some_and(|rest| rest.starts_with('/'))
    }
}

fn clean_mount_path(raw: &str) -> Option<String> {
    validate_folder_path(Path::new(raw)).ok()
}

fn verify_identity(inspect: &ContainerInspect, expected: &Pin) -> bool {
    if inspect.id.is_empty() || inspect.id != expected.container {
        return false;
    }
    let Some(labels) = inspect.config.labels.as_ref() else {
        return false;
    };
    if labels.get(LABEL_MANAGER).map(String::as_str) != Some(MANAGER_DISTROBOX) {
        return false;
    }
    match &expected.grove {
        Some(grove_id) => labels.get(LABEL_ID).map(String::as_str) == Some(grove_id.as_str()),
        None => !labels.contains_key(LABEL_ID),
    }
}

fn verified_bind_mount<'a>(
    mounts: &'a [InspectMount],
    dest: &str,
) -> Option<(&'a InspectMount, String)> {
    mounts.iter().find_map(|m| {
        if m.kind != "bind" {
            return None;
        }
        let m_dest = clean_mount_path(&m.destination)?;
        let m_src = clean_mount_path(&m.source)?;
        (m_dest == dest && m_src != "/").then_some((m, m_src))
    })
}

/// Verify `requested` against the container's inspected identity, actual `HOME`, and bind mounts.
///
/// Allows only the grove's verified `HOME` and its descendants, including the `Projects` subtree
/// when backed by a verified `bind` mount at `<HOME>/Projects`. Refuses unverifiable identity,
/// missing or unmounted `HOME` (never assumes the host home), another grove, relative paths,
/// traversal, non-UTF-8 paths, and unexpected mounts.
///
/// # Errors
///
/// [`EntryRefusal`] explaining why entry must not proceed.
pub fn verify_explicit_folder(
    inspect: &ContainerInspect,
    expected: &Pin,
    requested: &Path,
) -> Result<VerifiedExplicitFolder, EntryRefusal> {
    let clean_requested = validate_folder_path(requested).map_err(EntryRefusal::InvalidFolder)?;
    if !verify_identity(inspect, expected) {
        return Err(EntryRefusal::UnverifiableIdentity);
    }
    let home_raw = inspect
        .config
        .env
        .as_ref()
        .and_then(|env| env.iter().find_map(|e| e.strip_prefix("HOME=")))
        .ok_or(EntryRefusal::UnverifiableHome)?;
    let home =
        validate_folder_path(Path::new(home_raw)).map_err(|_| EntryRefusal::UnverifiableHome)?;
    if home == "/" {
        return Err(EntryRefusal::UnverifiableHome);
    }
    let (_, home_source) =
        verified_bind_mount(&inspect.mounts, &home).ok_or(EntryRefusal::UnverifiableHome)?;
    if !path_is_within(&clean_requested, &home) {
        return Err(EntryRefusal::OutOfScope);
    }

    let projects_dest = format!("{home}/Projects");
    let projects_mount = verified_bind_mount(&inspect.mounts, &projects_dest);

    // Check every mount in the container that covers `clean_requested` below `home`: only the
    // home mount itself and an optional verified bind mount at `<home>/Projects` are allowed.
    let mut best_covering: Option<(String, String, bool)> = None;
    for m in &inspect.mounts {
        let Some(m_dest) = clean_mount_path(&m.destination) else {
            continue;
        };
        if !path_is_within(&clean_requested, &m_dest) {
            continue;
        }
        // Ignore ancestor mounts above `home` (e.g. `/` or `/run/host`); only inspect mounts at
        // or below `home`.
        if !path_is_within(&m_dest, &home) {
            continue;
        }
        let is_home = m_dest == home && m.kind == "bind";
        let is_projects = m_dest == projects_dest && m.kind == "bind" && projects_mount.is_some();
        if !is_home && !is_projects {
            return Err(EntryRefusal::UnexpectedMount);
        }
        let Some(m_src) = clean_mount_path(&m.source) else {
            return Err(EntryRefusal::UnexpectedMount);
        };
        if best_covering
            .as_ref()
            .is_none_or(|(prev_dest, _, _)| m_dest.len() > prev_dest.len())
        {
            best_covering = Some((m_dest, m_src, is_projects));
        }
    }

    let backing = match best_covering {
        Some((mount_dest, source, true)) => MountBacking::SharedProjects { source, mount_dest },
        Some((_, source, false)) => MountBacking::Home { source },
        None => MountBacking::Home {
            source: home_source,
        },
    };

    Ok(VerifiedExplicitFolder {
        home,
        requested: clean_requested,
        backing,
    })
}

/// Interpret the target-namespace probe outcome for a verified explicit folder.
///
/// Only a genuinely missing in-scope folder falls back to the same grove's verified home with a
/// visible notice; link escapes, non-directories, permission errors, and unexpected probe exits
/// are refused.
///
/// # Errors
///
/// [`EntryRefusal`] for any refusal condition.
pub fn decide_namespace_outcome(
    grove: &GroveName,
    verified: &VerifiedExplicitFolder,
    probe_exit: i64,
    probe_stdout: &[u8],
) -> Result<ResolvedWorkdir, EntryRefusal> {
    match probe_exit {
        probe_exit::EXISTS => {
            let text = std::str::from_utf8(probe_stdout).map_err(|_| EntryRefusal::ProbeFailed)?;
            let canonical =
                validate_folder_path(Path::new(text)).map_err(|_| EntryRefusal::ProbeFailed)?;
            if !path_is_within(&canonical, &verified.home) {
                return Err(EntryRefusal::LinkEscape);
            }
            Ok(ResolvedWorkdir::Explicit(canonical))
        }
        probe_exit::MISSING => Ok(ResolvedWorkdir::FallbackHome {
            home: verified.home.clone(),
            missing: verified.requested.clone(),
            notice: format!(
                "groves: folder {} does not exist in {grove}; opening {}",
                verified.requested, verified.home
            ),
        }),
        probe_exit::LINK_ESCAPE => Err(EntryRefusal::LinkEscape),
        probe_exit::NOT_DIRECTORY => Err(EntryRefusal::NotDirectory),
        probe_exit::PERMISSION_DENIED => Err(EntryRefusal::PermissionDenied),
        probe_exit::HOME_UNAVAILABLE => Err(EntryRefusal::UnverifiableHome),
        _ => Err(EntryRefusal::ProbeFailed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::{InspectConfig, InspectMount};
    use std::collections::BTreeMap;

    const GID: &str = "0123456789abcdef0123456789abcdef";
    const CID: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    fn managed_pin() -> Pin {
        Pin {
            grove: Some(GID.to_owned()),
            container: CID.to_owned(),
        }
    }

    fn adopted_pin() -> Pin {
        Pin {
            grove: None,
            container: CID.to_owned(),
        }
    }

    fn mount(kind: &str, source: &str, destination: &str) -> InspectMount {
        InspectMount {
            kind: kind.to_owned(),
            source: source.to_owned(),
            destination: destination.to_owned(),
            rw: true,
        }
    }

    fn inspect_for(pin: &Pin, home: Option<&str>, mounts: Vec<InspectMount>) -> ContainerInspect {
        let mut labels = BTreeMap::new();
        labels.insert(LABEL_MANAGER.to_owned(), MANAGER_DISTROBOX.to_owned());
        if let Some(gid) = &pin.grove {
            labels.insert(LABEL_ID.to_owned(), gid.as_str().to_owned());
        }
        let env = home.map(|h| vec![format!("HOME={h}")]);
        ContainerInspect {
            id: pin.container.clone(),
            name: "work".to_owned(),
            mounts,
            config: InspectConfig {
                labels: Some(labels),
                env,
                ..InspectConfig::default()
            },
            ..ContainerInspect::default()
        }
    }

    #[test]
    fn entry_request_round_trips_with_spaces_non_ascii_and_flag_orders() {
        let grove = GroveName::parse("work").expect("name");
        let pin = managed_pin();
        let folder = PathBuf::from("/home/u/Groves/work/my project/café 日本語");
        let req = EntryRequest::new(grove.clone())
            .with_expect(pin.clone())
            .with_folder(folder.clone());
        let sub = req.to_subcommand_args().expect("sub");
        assert_eq!(
            sub,
            vec![
                "enter",
                "work",
                "--expect",
                &pin.text(),
                "--folder",
                "/home/u/Groves/work/my project/café 日本語",
            ]
        );
        let argv = req.to_command_argv().expect("argv");
        assert_eq!(argv[0], "groves");
        assert_eq!(&argv[1..], sub.as_slice());

        // Parse back in canonical order.
        let os_args: Vec<OsString> = sub[1..].iter().map(OsString::from).collect();
        assert_eq!(parse_enter_args(&os_args), Ok(req.clone()));

        // Parse back with --folder before --expect.
        let reversed: Vec<OsString> = vec![
            "work".into(),
            "--folder".into(),
            folder.as_os_str().to_owned(),
            "--expect".into(),
            pin.text().into(),
        ];
        assert_eq!(parse_enter_args(&reversed), Ok(req));
    }

    #[test]
    fn parse_enter_args_rejects_relative_traversal_duplicates_and_bad_expect() {
        let cases: &[&[&str]] = &[
            &[],
            &["../bad"],
            &["work", "--folder"],
            &["work", "--folder", "relative/dir"],
            &["work", "--folder", "/home/u/Groves/work/../other"],
            &["work", "--folder", "/a", "--folder", "/b"],
            &["work", "--expect", "nonsense"],
            &["work", "--expect", "adopted:abc", "--expect", "adopted:def"],
            &["work", "--unknown", "x"],
        ];
        for case in cases {
            let os: Vec<OsString> = case.iter().map(OsString::from).collect();
            assert!(parse_enter_args(&os).is_err(), "{case:?}");
        }
    }

    #[test]
    fn shared_projects_overlay_and_unshared_shadow_are_verified_from_mounts() {
        let pin = managed_pin();
        let home = "/home/u/Groves/work";
        // With shared Projects overlay mount.
        let shared_inspect = inspect_for(
            &pin,
            Some(home),
            vec![
                mount("bind", home, home),
                mount("bind", "/home/u/Projects", "/home/u/Groves/work/Projects"),
            ],
        );
        let verified = verify_explicit_folder(
            &shared_inspect,
            &pin,
            Path::new("/home/u/Groves/work/Projects/alder"),
        )
        .expect("shared Projects path allowed");
        assert_eq!(
            verified.backing,
            MountBacking::SharedProjects {
                source: "/home/u/Projects".to_owned(),
                mount_dest: "/home/u/Groves/work/Projects".to_owned(),
            }
        );

        // Similar sibling name `Projects2` stays under the home mount, not Projects.
        let sibling = verify_explicit_folder(
            &shared_inspect,
            &pin,
            Path::new("/home/u/Groves/work/Projects2/sub"),
        )
        .expect("sibling allowed under home");
        assert_eq!(
            sibling.backing,
            MountBacking::Home {
                source: home.to_owned()
            }
        );

        // Without shared Projects mount, `<home>/Projects` is backed by the grove's own home.
        let unshared_inspect = inspect_for(&pin, Some(home), vec![mount("bind", home, home)]);
        let unshared = verify_explicit_folder(
            &unshared_inspect,
            &pin,
            Path::new("/home/u/Groves/work/Projects/local"),
        )
        .expect("unshared Projects allowed under home");
        assert_eq!(
            unshared.backing,
            MountBacking::Home {
                source: home.to_owned()
            }
        );
    }

    #[test]
    fn adopted_and_shared_home_require_verified_mounts_and_never_assume_host_home() {
        let pin = adopted_pin();
        let inspect = inspect_for(
            &pin,
            Some("/home/u"),
            vec![mount("bind", "/home/u", "/home/u")],
        );
        let verified =
            verify_explicit_folder(&inspect, &pin, Path::new("/home/u/src")).expect("adopted ok");
        assert_eq!(verified.home, "/home/u");
        assert_eq!(verified.requested, "/home/u/src");

        // Missing bind mount for HOME is refused even when HOME env exists.
        let unmounted = inspect_for(&pin, Some("/home/u"), vec![]);
        assert_eq!(
            verify_explicit_folder(&unmounted, &pin, Path::new("/home/u/src")),
            Err(EntryRefusal::UnverifiableHome)
        );

        // Missing HOME env is refused (never assumes host home).
        let no_env = inspect_for(&pin, None, vec![mount("bind", "/home/u", "/home/u")]);
        assert_eq!(
            verify_explicit_folder(&no_env, &pin, Path::new("/home/u/src")),
            Err(EntryRefusal::UnverifiableHome)
        );
    }

    #[test]
    fn unverifiable_identity_out_of_scope_traversal_and_unexpected_mounts_are_refused() {
        let pin = managed_pin();
        let home = "/home/u/Groves/work";
        let inspect = inspect_for(&pin, Some(home), vec![mount("bind", home, home)]);

        // Wrong container ID (stale/replaced container).
        let mut stale = inspect.clone();
        stale.id = "b".repeat(64);
        assert_eq!(
            verify_explicit_folder(&stale, &pin, Path::new(home)),
            Err(EntryRefusal::UnverifiableIdentity)
        );

        // Missing Groves ID label on a managed pin.
        let mut unlabeled = inspect.clone();
        unlabeled
            .config
            .labels
            .as_mut()
            .expect("labels")
            .remove(LABEL_ID);
        assert_eq!(
            verify_explicit_folder(&unlabeled, &pin, Path::new(home)),
            Err(EntryRefusal::UnverifiableIdentity)
        );

        // Adopted pin must refuse a container carrying a Groves ID label.
        assert_eq!(
            verify_explicit_folder(&inspect, &adopted_pin(), Path::new(home)),
            Err(EntryRefusal::UnverifiableIdentity)
        );

        // Another grove, host home, system path -> OutOfScope.
        for outside in [
            "/home/u/Groves/other/src",
            "/home/u/Documents",
            "/home/u/Projects/alder",
            "/etc",
            "/home/u/Groves/work2",
        ] {
            assert_eq!(
                verify_explicit_folder(&inspect, &pin, Path::new(outside)),
                Err(EntryRefusal::OutOfScope),
                "{outside}"
            );
        }

        // Relative and traversal paths -> InvalidFolder.
        assert_eq!(
            verify_explicit_folder(&inspect, &pin, Path::new("src")),
            Err(EntryRefusal::InvalidFolder(FolderError::NotAbsolute))
        );
        assert_eq!(
            verify_explicit_folder(&inspect, &pin, Path::new("/home/u/Groves/work/../other")),
            Err(EntryRefusal::InvalidFolder(FolderError::Traversal))
        );

        // Unexpected nested mount covering requested path -> UnexpectedMount.
        let unexpected = inspect_for(
            &pin,
            Some(home),
            vec![
                mount("bind", home, home),
                mount("bind", "/etc", "/home/u/Groves/work/secret"),
            ],
        );
        assert_eq!(
            verify_explicit_folder(
                &unexpected,
                &pin,
                Path::new("/home/u/Groves/work/secret/sub")
            ),
            Err(EntryRefusal::UnexpectedMount)
        );
    }

    #[test]
    fn namespace_outcomes_distinguish_exists_missing_fallback_and_refusals() {
        let grove = GroveName::parse("work").expect("name");
        let verified = VerifiedExplicitFolder {
            home: "/home/u/Groves/work".to_owned(),
            requested: "/home/u/Groves/work/my dir/café".to_owned(),
            backing: MountBacking::Home {
                source: "/home/u/Groves/work".to_owned(),
            },
        };
        assert_eq!(
            decide_namespace_outcome(
                &grove,
                &verified,
                probe_exit::EXISTS,
                b"/home/u/Groves/work/my dir/caf\xc3\xa9",
            ),
            Ok(ResolvedWorkdir::Explicit(
                "/home/u/Groves/work/my dir/café".to_owned()
            ))
        );

        // Even if probe exits 0, a canonical path outside verified home is refused as LinkEscape.
        assert_eq!(
            decide_namespace_outcome(&grove, &verified, probe_exit::EXISTS, b"/etc"),
            Err(EntryRefusal::LinkEscape)
        );

        // Missing folder falls back to the SAME grove's verified home with a visible notice.
        let fallback = decide_namespace_outcome(&grove, &verified, probe_exit::MISSING, b"")
            .expect("missing falls back in-grove");
        assert_eq!(fallback.dir(), "/home/u/Groves/work");
        let notice = fallback.notice().expect("visible notice");
        assert!(notice.contains("work"), "{notice}");
        assert!(
            notice.contains("/home/u/Groves/work/my dir/café"),
            "{notice}"
        );

        // Link escape, non-directory, permission denied, home unavailable, unexpected exit -> refuse.
        assert_eq!(
            decide_namespace_outcome(&grove, &verified, probe_exit::LINK_ESCAPE, b""),
            Err(EntryRefusal::LinkEscape)
        );
        assert_eq!(
            decide_namespace_outcome(&grove, &verified, probe_exit::NOT_DIRECTORY, b""),
            Err(EntryRefusal::NotDirectory)
        );
        assert_eq!(
            decide_namespace_outcome(&grove, &verified, probe_exit::PERMISSION_DENIED, b""),
            Err(EntryRefusal::PermissionDenied)
        );
        assert_eq!(
            decide_namespace_outcome(&grove, &verified, probe_exit::HOME_UNAVAILABLE, b""),
            Err(EntryRefusal::UnverifiableHome)
        );
        assert_eq!(
            decide_namespace_outcome(&grove, &verified, 1, b""),
            Err(EntryRefusal::ProbeFailed)
        );
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_folder_is_refused_without_lossy_conversion() {
        use std::os::unix::ffi::OsStrExt;
        let bad = std::ffi::OsStr::from_bytes(b"/home/u/Groves/work/\xff");
        assert_eq!(
            validate_folder_path(Path::new(bad)),
            Err(FolderError::NonUtf8)
        );
    }
}
