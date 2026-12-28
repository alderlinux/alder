//! Pure decision, parsing, and synthesis logic for `groves-init` (RFC 2026-12-27).
//!
//! Everything in this module is sans-IO (`effects = []`): no filesystem reads,
//! no syscalls, no environment variables, and no panics on untrusted input.
//! The `groves-init` edge binary executes the syscalls driven by these pure
//! functions.

use std::collections::BTreeSet;

/// The line `groves-init` writes to stdout once container setup is complete.
/// Shared with `distrobox-init` so `Engine::wait_ready` works uniformly.
pub const SETUP_COMPLETE_MARKER: &str = "container_setup_done";

/// Privileged groups to which the grove user is added when present in the guest.
pub const PRIVILEGED_GROUPS: [&str; 3] = ["sudo", "wheel", "root"];

/// Host paths bind-mounted read-only (with hard-copy fallback for files).
pub const HOST_MOUNTS_RO: [&str; 3] = [
    "/etc/localtime",
    "/var/lib/systemd/coredump",
    "/var/log/journal",
];

/// Host paths bind-mounted read-write (`rbind` + `rslave`).
pub const HOST_MOUNTS_RW: [&str; 15] = [
    "/etc/host.conf",
    "/etc/machine-id",
    "/media",
    "/mnt",
    "/run/libvirt",
    "/run/media",
    "/run/netconfig",
    "/run/systemd/journal",
    "/run/systemd/resolve",
    "/run/systemd/seats",
    "/run/systemd/sessions",
    "/run/systemd/users",
    "/run/udev",
    "/var/lib/libvirt",
    "/var/mnt",
];

/// Host desktop assets bind-mounted into `/usr/local/share/...`.
pub const HOST_DESKTOP_ASSETS: [(&str, &str); 3] = [
    ("/run/host/usr/share/themes", "/usr/local/share/themes"),
    ("/run/host/usr/share/icons", "/usr/local/share/icons"),
    ("/run/host/usr/share/fonts", "/usr/local/share/fonts"),
];

/// Host files synced into the container during the PID 1 event loop.
pub const HOST_SYNC_FILES: [&str; 4] = [
    "/etc/hostname",
    "/etc/hosts",
    "/etc/localtime",
    "/etc/resolv.conf",
];

/// Linux `MS_RDONLY` bit.
pub const MS_RDONLY: u32 = 1 << 0;
/// Linux `MS_NOSUID` bit.
pub const MS_NOSUID: u32 = 1 << 1;
/// Linux `MS_NODEV` bit.
pub const MS_NODEV: u32 = 1 << 2;
/// Linux `MS_NOEXEC` bit.
pub const MS_NOEXEC: u32 = 1 << 3;
/// Linux `MS_NOATIME` bit.
pub const MS_NOATIME: u32 = 1 << 10;
/// Linux `MS_NODIRATIME` bit.
pub const MS_NODIRATIME: u32 = 1 << 11;
/// Linux `MS_RELATIME` bit.
pub const MS_RELATIME: u32 = 1 << 21;

/// Why a user record or configuration file could not be synthesized.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RecordError {
    /// The login name is empty or contains characters forbidden in passwd/group/sudoers.
    #[error("invalid user name: {0:?}")]
    InvalidUserName(String),
    /// A record field (such as home directory or shell path) is invalid.
    #[error("invalid {field}: {value:?}")]
    InvalidField {
        /// Which field failed validation.
        field: &'static str,
        /// The rejected value.
        value: String,
    },
}

/// Target user attributes to synthesize in `/etc/{passwd,group,shadow,gshadow}`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UserSpec<'a> {
    /// Login name (e.g. `"alice"`).
    pub name: &'a str,
    /// User ID.
    pub uid: u32,
    /// Primary group ID.
    pub gid: u32,
    /// Home directory inside the container.
    pub home: &'a str,
    /// Login shell path inside the container.
    pub shell: &'a str,
}

fn validate_user_name(name: &str) -> Result<(), RecordError> {
    if name.is_empty()
        || name.bytes().any(|b| {
            matches!(
                b,
                b':' | b'\n' | b'\r' | b'\0' | b',' | b'"' | b'\'' | b' ' | b'\t'
            ) || b.is_ascii_control()
        })
    {
        return Err(RecordError::InvalidUserName(name.to_owned()));
    }
    Ok(())
}

fn validate_abs_field(field: &'static str, value: &str) -> Result<(), RecordError> {
    if !value.starts_with('/')
        || value
            .bytes()
            .any(|b| matches!(b, b':' | b'\n' | b'\r' | b'\0') || b.is_ascii_control())
    {
        return Err(RecordError::InvalidField {
            field,
            value: value.to_owned(),
        });
    }
    Ok(())
}

fn validate_user_spec(user: &UserSpec<'_>) -> Result<(), RecordError> {
    validate_user_name(user.name)?;
    validate_abs_field("home", user.home)?;
    validate_abs_field("shell", user.shell)?;
    Ok(())
}

fn has_forbidden_record_chars(s: &str) -> bool {
    s.bytes().any(|b| matches!(b, b'\n' | b'\r' | b'\0'))
}

fn format_members(existing: &str, add_user: Option<&str>) -> String {
    let mut members: Vec<&str> = Vec::new();
    for raw in existing.split(',') {
        let member = raw.trim();
        if !member.is_empty() && !members.contains(&member) {
            members.push(member);
        }
    }
    if let Some(user) = add_user
        && !members.contains(&user)
    {
        members.push(user);
    }
    members.join(",")
}

/// Update `/etc/passwd` content for `user` (Claim GI1).
///
/// Preserves all valid unrelated entries, drops malformed lines, eliminates any
/// username or UID collision with `user` (such as Ubuntu's default `ubuntu`
/// account at UID 1000), and deduplicates any pre-existing collisions so every
/// output line is a valid 7-field colon-delimited record.
///
/// # Errors
///
/// Returns [`RecordError`] if `user` has an invalid name, home, or shell.
pub fn update_passwd(existing: &str, user: &UserSpec<'_>) -> Result<String, RecordError> {
    validate_user_spec(user)?;
    let mut out = Vec::new();
    let mut seen_names: BTreeSet<&str> = BTreeSet::new();
    let mut seen_uids: BTreeSet<u32> = BTreeSet::new();

    for line in existing.lines() {
        if line.is_empty() || has_forbidden_record_chars(line) {
            continue;
        }
        let mut fields = line.split(':');
        let (
            Some(name),
            Some(pw),
            Some(uid_s),
            Some(gid_s),
            Some(gecos),
            Some(home),
            Some(shell),
            None,
        ) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        )
        else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        let (Ok(uid), Ok(gid)) = (uid_s.parse::<u32>(), gid_s.parse::<u32>()) else {
            continue;
        };
        if name == user.name || uid == user.uid {
            continue;
        }
        if !seen_names.insert(name) || !seen_uids.insert(uid) {
            continue;
        }
        out.push(format!("{name}:{pw}:{uid}:{gid}:{gecos}:{home}:{shell}"));
    }

    out.push(format!(
        "{}:x:{}:{}:{}:{}:{}",
        user.name, user.uid, user.gid, user.name, user.home, user.shell
    ));
    let mut rendered = out.join("\n");
    rendered.push('\n');
    Ok(rendered)
}

#[derive(Clone, Debug)]
struct GroupRecord {
    name: String,
    passwd: String,
    gid: u32,
    members: String,
}

fn parse_valid_groups(existing: &str) -> Vec<GroupRecord> {
    let mut records = Vec::new();
    let mut seen_names: BTreeSet<String> = BTreeSet::new();
    let mut seen_gids: BTreeSet<u32> = BTreeSet::new();

    for line in existing.lines() {
        if line.is_empty() || has_forbidden_record_chars(line) {
            continue;
        }
        let mut fields = line.split(':');
        let (Some(name), Some(passwd), Some(gid_s), Some(members), None) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        let Ok(gid) = gid_s.parse::<u32>() else {
            continue;
        };
        if !seen_names.insert(name.to_owned()) || !seen_gids.insert(gid) {
            continue;
        }
        records.push(GroupRecord {
            name: name.to_owned(),
            passwd: passwd.to_owned(),
            gid,
            members: format_members(members, None),
        });
    }
    records
}

fn render_groups(records: &[GroupRecord]) -> String {
    let mut out = String::new();
    for g in records {
        out.push_str(&g.name);
        out.push(':');
        out.push_str(&g.passwd);
        out.push(':');
        out.push_str(&g.gid.to_string());
        out.push(':');
        out.push_str(&g.members);
        out.push('\n');
    }
    out
}

/// Look up the GID of `group_name` in `/etc/group` text.
#[must_use]
pub fn find_group_gid(group_content: &str, group_name: &str) -> Option<u32> {
    parse_valid_groups(group_content)
        .into_iter()
        .find(|g| g.name == group_name)
        .map(|g| g.gid)
}

/// Ensure the `tty` group exists in `/etc/group` (needed to mount `/dev/pts` with `gid=<tty>`).
/// Returns `(updated_content, tty_gid)`.
#[must_use]
pub fn ensure_tty_group(existing: &str) -> (String, u32) {
    let mut groups = parse_valid_groups(existing);
    if let Some(tty) = groups.iter().find(|g| g.name == "tty") {
        let gid = tty.gid;
        return (render_groups(&groups), gid);
    }
    let used_gids: BTreeSet<u32> = groups.iter().map(|g| g.gid).collect();
    let tty_gid = (5u32..u32::MAX)
        .find(|gid| !used_gids.contains(gid))
        .unwrap_or(5);
    groups.push(GroupRecord {
        name: "tty".to_owned(),
        passwd: "x".to_owned(),
        gid: tty_gid,
        members: String::new(),
    });
    (render_groups(&groups), tty_gid)
}

/// Update `/etc/group` content for `user` (Claim GI1).
///
/// Preserves all valid unrelated groups, prevents duplicate group-name and GID
/// collisions, ensures a group with `user.gid` exists (renaming a non-system
/// group `>= 1000` occupying `user.gid` to `user.name`), and adds `user.name`
/// to `sudo`, `wheel`, and `root` groups whenever present.
///
/// # Errors
///
/// Returns [`RecordError`] if `user` has an invalid name, home, or shell.
pub fn update_group(existing: &str, user: &UserSpec<'_>) -> Result<String, RecordError> {
    validate_user_spec(user)?;
    let mut groups = parse_valid_groups(existing);

    let has_gid = groups.iter().any(|g| g.gid == user.gid);
    if has_gid {
        // If a non-system group occupies `user.gid` under another name (e.g. `ubuntu:x:1000:`),
        // drop any separate stale group named `user.name` and rename the GID-matching group.
        if user.gid >= 1000 {
            groups.retain(|g| g.gid == user.gid || g.name != user.name);
            if let Some(entry) = groups.iter_mut().find(|g| g.gid == user.gid) {
                entry.name = user.name.to_owned();
            }
        }
    } else {
        // Avoid duplicate group name if a stale entry had a different GID.
        groups.retain(|g| g.name != user.name);
        groups.push(GroupRecord {
            name: user.name.to_owned(),
            passwd: "x".to_owned(),
            gid: user.gid,
            members: String::new(),
        });
    }

    for g in &mut groups {
        if PRIVILEGED_GROUPS.contains(&g.name.as_str()) {
            g.members = format_members(&g.members, Some(user.name));
        }
    }

    Ok(render_groups(&groups))
}

/// Update `/etc/shadow` content for `user` (Claim GI1).
///
/// Preserves all valid unrelated entries, eliminates duplicate usernames, and
/// writes valid 9-field colon-delimited records. When `rootless` is true, both
/// `user.name` and an existing `root` entry have an empty password hash so
/// `su`/`sudo` work without a container password.
///
/// # Errors
///
/// Returns [`RecordError`] if `user` has an invalid name, home, or shell.
pub fn update_shadow(
    existing: &str,
    user: &UserSpec<'_>,
    rootless: bool,
) -> Result<String, RecordError> {
    validate_user_spec(user)?;
    let mut out = Vec::new();
    let mut seen_names: BTreeSet<String> = BTreeSet::new();
    let mut saw_user = false;

    for line in existing.lines() {
        if line.is_empty() || has_forbidden_record_chars(line) {
            continue;
        }
        let fields: Vec<&str> = line.split(':').collect();
        if fields.len() != 9 {
            continue;
        }
        let Some(&name) = fields.first() else {
            continue;
        };
        if name.is_empty() || !seen_names.insert(name.to_owned()) {
            continue;
        }
        if name == user.name {
            saw_user = true;
            if rootless {
                out.push(format!("{name}::19000:0:99999:7:::"));
            } else {
                out.push(line.to_owned());
            }
        } else if rootless && name == "root" {
            let tail = fields.get(2..9).unwrap_or(&[]).join(":");
            out.push(format!("root::{tail}"));
        } else {
            out.push(line.to_owned());
        }
    }

    if !saw_user {
        let pw = if rootless { "" } else { "!" };
        out.push(format!("{}:{pw}:19000:0:99999:7:::", user.name));
    }

    let mut rendered = out.join("\n");
    rendered.push('\n');
    Ok(rendered)
}

/// Update `/etc/gshadow` content for `user` (Claim GI1).
///
/// Preserves all valid unrelated entries, eliminates duplicate group names,
/// ensures an entry exists for `user.name`, adds `user.name` to `sudo`/`wheel`/
/// `root` member lists when present, and writes valid 4-field colon-delimited
/// records.
///
/// # Errors
///
/// Returns [`RecordError`] if `user` has an invalid name, home, or shell.
pub fn update_gshadow(existing: &str, user: &UserSpec<'_>) -> Result<String, RecordError> {
    validate_user_spec(user)?;
    let mut out = Vec::new();
    let mut seen_names: BTreeSet<String> = BTreeSet::new();
    let mut saw_user = false;

    for line in existing.lines() {
        if line.is_empty() || has_forbidden_record_chars(line) {
            continue;
        }
        let mut fields = line.split(':');
        let (Some(name), Some(pw), Some(admins), Some(members), None) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            continue;
        };
        if name.is_empty() || !seen_names.insert(name.to_owned()) {
            continue;
        }
        if name == user.name {
            saw_user = true;
        }
        let add = PRIVILEGED_GROUPS.contains(&name).then_some(user.name);
        let merged_members = format_members(members, add);
        out.push(format!("{name}:{pw}:{admins}:{merged_members}"));
    }

    if !saw_user {
        out.push(format!("{}:!::", user.name));
    }

    let mut rendered = out.join("\n");
    rendered.push('\n');
    Ok(rendered)
}

/// Mount flags decoded from `/proc/self/mountinfo` (Claim GI2).
///
/// In a rootless user namespace, Linux locks `MS_RDONLY`, `MS_NOSUID`,
/// `MS_NODEV`, `MS_NOEXEC`, and atime flags inherited from the parent
/// namespace. Any `MS_REMOUNT` call that drops a locked flag fails with
/// `EPERM`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MountFlags {
    /// `ro` / `MS_RDONLY`.
    pub rdonly: bool,
    /// `nosuid` / `MS_NOSUID`.
    pub nosuid: bool,
    /// `nodev` / `MS_NODEV`.
    pub nodev: bool,
    /// `noexec` / `MS_NOEXEC`.
    pub noexec: bool,
    /// `noatime` / `MS_NOATIME`.
    pub noatime: bool,
    /// `nodiratime` / `MS_NODIRATIME`.
    pub nodiratime: bool,
    /// `relatime` / `MS_RELATIME`.
    pub relatime: bool,
}

impl MountFlags {
    /// No flags set.
    pub const EMPTY: Self = Self {
        rdonly: false,
        nosuid: false,
        nodev: false,
        noexec: false,
        noatime: false,
        nodiratime: false,
        relatime: false,
    };

    /// Parse a comma-separated mount option string from `/proc/self/mountinfo`.
    #[must_use]
    pub fn parse_options(options: &str) -> Self {
        let mut flags = Self::EMPTY;
        for opt in options.split(',') {
            match opt {
                "ro" => flags.rdonly = true,
                "nosuid" => flags.nosuid = true,
                "nodev" => flags.nodev = true,
                "noexec" => flags.noexec = true,
                "noatime" => flags.noatime = true,
                "nodiratime" => flags.nodiratime = true,
                "relatime" => flags.relatime = true,
                _ => {}
            }
        }
        flags
    }

    /// Combine two flag sets (bitwise union).
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self {
            rdonly: self.rdonly || other.rdonly,
            nosuid: self.nosuid || other.nosuid,
            nodev: self.nodev || other.nodev,
            noexec: self.noexec || other.noexec,
            noatime: self.noatime || other.noatime,
            nodiratime: self.nodiratime || other.nodiratime,
            relatime: self.relatime || other.relatime,
        }
    }

    /// Compute flags for a read-only bind remount while preserving every locked flag.
    #[must_use]
    pub const fn for_remount_ro(self) -> Self {
        Self {
            rdonly: true,
            ..self
        }
    }

    /// Whether `self` preserves every flag present in `required`.
    #[must_use]
    pub const fn preserves(self, required: Self) -> bool {
        (!required.rdonly || self.rdonly)
            && (!required.nosuid || self.nosuid)
            && (!required.nodev || self.nodev)
            && (!required.noexec || self.noexec)
            && (!required.noatime || self.noatime)
            && (!required.nodiratime || self.nodiratime)
            && (!required.relatime || self.relatime)
    }

    /// Convert to standard Linux `MS_*` bitmask constants.
    #[must_use]
    pub const fn to_ms_bits(self) -> u32 {
        let mut bits = 0u32;
        if self.rdonly {
            bits |= MS_RDONLY;
        }
        if self.nosuid {
            bits |= MS_NOSUID;
        }
        if self.nodev {
            bits |= MS_NODEV;
        }
        if self.noexec {
            bits |= MS_NOEXEC;
        }
        if self.noatime {
            bits |= MS_NOATIME;
        }
        if self.nodiratime {
            bits |= MS_NODIRATIME;
        }
        if self.relatime {
            bits |= MS_RELATIME;
        }
        bits
    }
}

/// One parsed line from `/proc/self/mountinfo`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MountEntry {
    /// Mount ID (field 1).
    pub mount_id: u32,
    /// Parent mount ID (field 2).
    pub parent_id: u32,
    /// Unescaped mount point path (field 5).
    pub mount_point: String,
    /// Per-mount flags (field 6).
    pub mount_options: MountFlags,
    /// Filesystem type (first field after `-`).
    pub fs_type: String,
    /// Mount source (second field after `-`).
    pub source: String,
    /// Superblock flags (third field after `-`).
    pub super_options: MountFlags,
}

/// Decode octal escape sequences (`\040`, `\011`, `\012`, `\134`) used in `/proc/self/mountinfo`.
#[must_use]
pub fn unescape_mount_path(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        if b == b'\\'
            && let (Some(&d1), Some(&d2), Some(&d3)) =
                (bytes.get(i + 1), bytes.get(i + 2), bytes.get(i + 3))
            && (b'0'..=b'3').contains(&d1)
            && (b'0'..=b'7').contains(&d2)
            && (b'0'..=b'7').contains(&d3)
        {
            let val = ((d1 - b'0') << 6) | ((d2 - b'0') << 3) | (d3 - b'0');
            out.push(val);
            i += 4;
            continue;
        }
        out.push(b);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

/// Parse `/proc/self/mountinfo` text, skipping malformed lines safely.
#[must_use]
pub fn parse_mountinfo(content: &str) -> Vec<MountEntry> {
    let mut entries = Vec::new();
    for line in content.lines() {
        let fields: Vec<&str> = line.split(' ').filter(|s| !s.is_empty()).collect();
        let Some(sep) = fields.iter().position(|f| *f == "-") else {
            continue;
        };
        if sep < 6 {
            continue;
        }
        let (
            Some(&id_s),
            Some(&parent_s),
            Some(&mount_point_raw),
            Some(&mount_opts_s),
            Some(&fs_type),
            Some(&source),
            Some(&super_opts_s),
        ) = (
            fields.first(),
            fields.get(1),
            fields.get(4),
            fields.get(5),
            fields.get(sep + 1),
            fields.get(sep + 2),
            fields.get(sep + 3),
        )
        else {
            continue;
        };
        let (Ok(mount_id), Ok(parent_id)) = (id_s.parse::<u32>(), parent_s.parse::<u32>()) else {
            continue;
        };
        entries.push(MountEntry {
            mount_id,
            parent_id,
            mount_point: unescape_mount_path(mount_point_raw),
            mount_options: MountFlags::parse_options(mount_opts_s),
            fs_type: fs_type.to_owned(),
            source: source.to_owned(),
            super_options: MountFlags::parse_options(super_opts_s),
        });
    }
    entries
}

fn normalize_mount_path(path: &str) -> &str {
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() { "/" } else { trimmed }
}

fn mount_covers(mount_point: &str, path: &str) -> bool {
    let mp = normalize_mount_path(mount_point);
    let target = normalize_mount_path(path);
    if mp == "/" {
        return target.starts_with('/');
    }
    target == mp
        || target
            .strip_prefix(mp)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// Find the kernel-locked mount flags active on `path` from parsed `/proc/self/mountinfo`
/// entries (Claim GI2).
///
/// Selects the deepest covering mountpoint (and the topmost entry when mounts
/// are stacked at the same path), combining per-mount flags with a read-only
/// superblock flag when present.
#[must_use]
pub fn locked_flags_for_path(entries: &[MountEntry], path: &str) -> MountFlags {
    let mut best: Option<(usize, MountFlags)> = None;
    for entry in entries {
        if !mount_covers(&entry.mount_point, path) {
            continue;
        }
        let len = normalize_mount_path(&entry.mount_point).len();
        if best.is_none_or(|(best_len, _)| len >= best_len) {
            let mut flags = entry.mount_options;
            if entry.super_options.rdonly {
                flags.rdonly = true;
            }
            best = Some((len, flags));
        }
    }
    best.map_or(MountFlags::EMPTY, |(_, flags)| flags)
}

/// Whether `path` is itself a mountpoint in `entries`.
#[must_use]
pub fn is_mountpoint(entries: &[MountEntry], path: &str) -> bool {
    let target = normalize_mount_path(path);
    entries
        .iter()
        .any(|e| normalize_mount_path(&e.mount_point) == target)
}

/// Resolve a symlink target read from under `/run/host`, keeping the result
/// rooted inside `/run/host` without path traversal outside it.
#[must_use]
pub fn resolve_host_symlink_target(link_path: &str, raw_target: &str) -> String {
    let joined = if raw_target.starts_with("/run/host/") || raw_target == "/run/host" {
        raw_target.to_owned()
    } else if raw_target.starts_with('/') {
        format!("/run/host{raw_target}")
    } else {
        let parent = link_path
            .rsplit_once('/')
            .map_or("/run/host", |(dir, _)| dir);
        format!("{parent}/{raw_target}")
    };

    let rel = joined
        .strip_prefix("/run/host")
        .unwrap_or(&joined)
        .trim_start_matches('/');
    let mut parts: Vec<&str> = Vec::new();
    for seg in rel.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            normal => parts.push(normal),
        }
    }
    if parts.is_empty() {
        "/run/host".to_owned()
    } else {
        format!("/run/host/{}", parts.join("/"))
    }
}

/// Whether an entry discovered while walking `/run/host/run` should be pruned.
///
/// Mirrors Distrobox's exclusions so container services do not accidentally
/// talk to host system D-Bus, `nscd`, `systemd-userdbd`, or host media mounts.
#[must_use]
pub fn should_prune_host_run_entry(rel_path: &str, name: &str) -> bool {
    let rel = rel_path.trim_start_matches('/');
    matches!(rel, "media" | "timeshift")
        || matches!(
            name,
            "user" | "bees" | "nscd" | "schroot" | "system_bus_socket"
        )
        || name.starts_with("io.systemd.")
}

/// Resolve the user's login shell inside the guest container.
///
/// Tries `requested` (if an absolute path, checks it directly; if a basename
/// like `"zsh"`, checks `/usr/bin/<name>` and `/bin/<name>`), then falls back
/// to `/bin/bash`, `/usr/bin/bash`, and finally `/bin/sh`.
#[must_use]
pub fn resolve_shell<F>(requested: Option<&str>, exists_in_guest: F) -> String
where
    F: Fn(&str) -> bool,
{
    if let Some(req) = requested.map(str::trim).filter(|s| !s.is_empty()) {
        if req.starts_with('/') {
            if !has_forbidden_record_chars(req) && !req.contains(':') && exists_in_guest(req) {
                return req.to_owned();
            }
        } else if !req.contains('/') && !req.contains(':') && !has_forbidden_record_chars(req) {
            let usr_bin = format!("/usr/bin/{req}");
            if exists_in_guest(&usr_bin) {
                return usr_bin;
            }
            let bin = format!("/bin/{req}");
            if exists_in_guest(&bin) {
                return bin;
            }
        }
    }

    for candidate in ["/bin/bash", "/usr/bin/bash", "/bin/sh"] {
        if exists_in_guest(candidate) {
            return candidate.to_owned();
        }
    }
    "/bin/sh".to_owned()
}

/// Render `/etc/sudoers.d/groves` granting passwordless `sudo` to `user_name`.
///
/// # Errors
///
/// Returns [`RecordError::InvalidUserName`] if `user_name` is invalid.
pub fn render_sudoers(user_name: &str) -> Result<String, RecordError> {
    validate_user_name(user_name)?;
    Ok(format!(
        "# Generated by groves-init\n\
         Defaults !targetpw\n\
         Defaults !fqdn\n\
         %wheel ALL=(ALL:ALL) ALL\n\
         %sudo ALL=(ALL:ALL) ALL\n\
         %root ALL=(ALL:ALL) ALL\n\
         \"{user_name}\" ALL=(root) NOPASSWD:ALL\n"
    ))
}

/// Render `/etc/doas.conf` granting passwordless `doas` to `user_name`.
///
/// # Errors
///
/// Returns [`RecordError::InvalidUserName`] if `user_name` is invalid.
pub fn render_doas_conf(user_name: &str) -> Result<String, RecordError> {
    validate_user_name(user_name)?;
    Ok(format!(
        "# Generated by groves-init\n\
         permit persist :root\n\
         permit persist :wheel\n\
         permit nopass root\n\
         permit nopass keepenv setenv {{ PATH }} root as root\n\
         permit nopass {user_name}\n"
    ))
}

/// Ensure `/etc/pam.d/su` includes `-session optional pam_systemd.so` (idempotent).
#[must_use]
pub fn update_pam_su(existing: Option<&str>) -> String {
    match existing {
        None => "auth            sufficient      pam_rootok.so\n\
                 auth            required        pam_unix.so\n\
                 account         required        pam_unix.so\n\
                 session         required        pam_unix.so\n\
                 -session        optional        pam_systemd.so\n"
            .to_owned(),
        Some(text) if text.contains("pam_systemd.so") => text.to_owned(),
        Some(text) => {
            let mut out = text.to_owned();
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str("-session        optional        pam_systemd.so\n");
            out
        }
    }
}

/// Render `/etc/krb5.conf.d/kcm_default_ccache` for host Kerberos KCM integration.
#[must_use]
pub fn render_krb5_kcm() -> &'static str {
    "# Generated by groves-init\n\
     [libdefaults]\n\
         default_ccache_name = KCM:\n"
}

/// Render `/etc/profile.d/groves.sh`.
///
/// Sets core user/runtime environment variables offline (never calling
/// `host-spawn` or accessing the network) and leaves `zz-alder-prompt.sh` free
/// to override `PS1` since `groves.sh` sorts lexicographically earlier.
#[must_use]
pub fn render_profile_sh() -> &'static str {
    "# Generated by groves-init\n\
     [ -z \"${USER:-}\" ] && export USER=\"$(id -un 2>/dev/null)\"\n\
     [ -z \"${UID:-}\" ] && UID=\"$(id -ur 2>/dev/null)\" && export UID\n\
     [ -z \"${EUID:-}\" ] && EUID=\"$(id -u 2>/dev/null)\" && export EUID\n\
     [ -z \"${XDG_RUNTIME_DIR:-}\" ] && export XDG_RUNTIME_DIR=\"/run/user/$(id -ru 2>/dev/null)\"\n\
     [ -z \"${DBUS_SESSION_BUS_ADDRESS:-}\" ] && export DBUS_SESSION_BUS_ADDRESS=\"unix:path=/run/user/$(id -ru 2>/dev/null)/bus\"\n\
     if [ -f /run/.toolboxenv ] && [ -n \"${CONTAINER_ID:-}\" ]; then\n\
         if [ -n \"${BASH_VERSION:-}\" ]; then\n\
             export PS1=\"[\\u@${CONTAINER_ID} \\W]\\$ \"\n\
         elif [ -n \"${ZSH_VERSION:-}\" ]; then\n\
             export PS1=\"[%n@${CONTAINER_ID} %1~]%# \"\n\
         fi\n\
     fi\n"
}

/// Render `/etc/dpkg/dpkg.cfg.d/99-groves-exclusions` so `apt`/`dpkg` upgrades
/// skip bind-mounted host paths without hitting `EBUSY`.
#[must_use]
pub fn render_dpkg_exclusions() -> String {
    let mut out = String::from("# Generated by groves-init\n");
    for path in HOST_MOUNTS_RO.iter().chain(HOST_MOUNTS_RW.iter()) {
        out.push_str("path-exclude ");
        out.push_str(path);
        out.push('\n');
        out.push_str("path-exclude ");
        out.push_str(path);
        out.push_str("/*\n");
    }
    out
}

/// Render `/etc/pacman.d/hooks/99-groves-pre.hook`.
#[must_use]
pub fn render_pacman_pre_hook() -> &'static str {
    "[Trigger]\n\
     Operation = Install\n\
     Operation = Upgrade\n\
     Type = Package\n\
     Target = *\n\
     [Action]\n\
     Description = Detaching host read-only mounts before pacman transaction...\n\
     When = PreTransaction\n\
     Exec = /etc/groves-pacman-pre.sh\n"
}

/// Render `/etc/pacman.d/hooks/99-groves-post.hook`.
#[must_use]
pub fn render_pacman_post_hook() -> &'static str {
    "[Trigger]\n\
     Operation = Install\n\
     Operation = Upgrade\n\
     Type = Package\n\
     Target = *\n\
     [Action]\n\
     Description = Restoring host read-only mounts after pacman transaction...\n\
     When = PostTransaction\n\
     Exec = /etc/groves-pacman-post.sh\n"
}

/// Render `/etc/groves-pacman-pre.sh` (detaches RO bind mounts before upgrade).
#[must_use]
pub fn render_pacman_pre_script() -> String {
    let mounts = HOST_MOUNTS_RO.join(" ");
    format!(
        "#!/bin/sh\n\
         for m in {mounts}; do\n\
             umount -l \"$m\" 2>/dev/null || true\n\
         done\n"
    )
}

/// Render `/etc/groves-pacman-post.sh` (re-binds RO host paths after upgrade).
#[must_use]
pub fn render_pacman_post_script() -> String {
    let mounts = HOST_MOUNTS_RO.join(" ");
    format!(
        "#!/bin/sh\n\
         for m in {mounts}; do\n\
             src=\"/run/host$m\"\n\
             if [ -e \"$src\" ]; then\n\
                 if [ -d \"$src\" ]; then\n\
                     mkdir -p \"$m\" 2>/dev/null || true\n\
                 else\n\
                     rm -f \"$m\" 2>/dev/null || true\n\
                     touch \"$m\" 2>/dev/null || true\n\
                 fi\n\
                 mount --rbind -o ro \"$src\" \"$m\" 2>/dev/null || true\n\
             fi\n\
         done\n"
    )
}

/// Render `/etc/rpm/macros.groves` (`%_netsharedpath`) so `dnf`/`rpm`/`zypper`
/// upgrades never fail with `EBUSY` on bind-mounted host files and directories.
#[must_use]
pub fn render_rpm_macros() -> String {
    let mut paths: Vec<&str> = Vec::new();
    paths.extend_from_slice(&HOST_MOUNTS_RO);
    paths.extend_from_slice(&HOST_MOUNTS_RW);
    paths.extend_from_slice(&[
        "/dev",
        "/proc",
        "/sys",
        "/tmp",
        "/etc/hosts",
        "/etc/hostname",
        "/etc/resolv.conf",
        "/etc/passwd",
        "/etc/shadow",
    ]);
    format!(
        "# Generated by groves-init\n%_netsharedpath {}\n",
        paths.join(":")
    )
}

/// Format a structured progress line emitted by `groves-init`.
#[must_use]
pub fn format_phase_line(phase: &str) -> String {
    format!("groves-init: phase={phase}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn sample_user() -> UserSpec<'static> {
        UserSpec {
            name: "alice",
            uid: 1000,
            gid: 1000,
            home: "/home/alice/Groves/work",
            shell: "/bin/bash",
        }
    }

    #[test]
    fn init_passwd_replaces_uid_collision_and_preserves_unrelated() {
        let existing = "\
root:x:0:0:root:/root:/bin/bash
daemon:x:1:1:daemon:/usr/sbin:/usr/sbin/nologin
ubuntu:x:1000:1000:Ubuntu:/home/ubuntu:/bin/bash
nobody:x:65534:65534:nobody:/nonexistent:/usr/sbin/nologin
";
        let updated = update_passwd(existing, &sample_user()).expect("valid user");
        assert!(updated.contains("root:x:0:0:root:/root:/bin/bash\n"));
        assert!(updated.contains("nobody:x:65534:65534:nobody:/nonexistent:/usr/sbin/nologin\n"));
        assert!(!updated.contains("ubuntu:x:1000:"));
        assert!(updated.contains("alice:x:1000:1000:alice:/home/alice/Groves/work:/bin/bash\n"));
        // Idempotent across restarts.
        assert_eq!(
            update_passwd(&updated, &sample_user()).expect("idempotent"),
            updated
        );
    }

    #[test]
    fn init_group_renames_conflicting_user_gid_and_grants_privileged_groups() {
        let existing = "\
root:x:0:
tty:x:5:
sudo:x:27:other
wheel:x:10:
ubuntu:x:1000:
";
        let updated = update_group(existing, &sample_user()).expect("valid group");
        assert!(updated.contains("root:x:0:alice\n"));
        assert!(updated.contains("sudo:x:27:other,alice\n"));
        assert!(updated.contains("wheel:x:10:alice\n"));
        assert!(updated.contains("alice:x:1000:\n"));
        assert!(!updated.contains("ubuntu:x:1000:"));
        assert_eq!(
            update_group(&updated, &sample_user()).expect("idempotent"),
            updated
        );
    }

    #[test]
    fn init_group_preserves_system_gid_like_users() {
        let existing = "root:x:0:\nusers:x:100:\nwheel:x:10:\n";
        let user = UserSpec {
            gid: 100,
            ..sample_user()
        };
        let updated = update_group(existing, &user).expect("valid group");
        assert!(updated.contains("users:x:100:\n"));
        assert!(updated.contains("wheel:x:10:alice\n"));
        assert_eq!(updated.lines().filter(|l| l.contains(":100:")).count(), 1);
    }

    #[test]
    fn init_ensure_tty_group_creates_or_preserves() {
        let (out, gid) = ensure_tty_group("root:x:0:\n");
        assert_eq!(gid, 5);
        assert!(out.contains("tty:x:5:\n"));

        let (out2, gid2) = ensure_tty_group("root:x:0:\ntty:x:42:\n");
        assert_eq!(gid2, 42);
        assert_eq!(out2, "root:x:0:\ntty:x:42:\n");
    }

    #[test]
    fn init_shadow_and_gshadow_valid_and_idempotent() {
        let shadow = "root:*:19000:0:99999:7:::\ndaemon:*:19000:0:99999:7:::\n";
        let updated = update_shadow(shadow, &sample_user(), true).expect("valid shadow");
        assert!(updated.contains("root::19000:0:99999:7:::\n"));
        assert!(updated.contains("daemon:*:19000:0:99999:7:::\n"));
        assert!(updated.contains("alice::19000:0:99999:7:::\n"));
        assert_eq!(
            update_shadow(&updated, &sample_user(), true).expect("idempotent"),
            updated
        );

        let gshadow = "root:*::\nsudo:*::other\n";
        let gs_out = update_gshadow(gshadow, &sample_user()).expect("valid gshadow");
        assert!(gs_out.contains("root:*::alice\n"));
        assert!(gs_out.contains("sudo:*::other,alice\n"));
        assert!(gs_out.contains("alice:!::\n"));
        assert_eq!(
            update_gshadow(&gs_out, &sample_user()).expect("idempotent"),
            gs_out
        );
    }

    #[test]
    fn init_rejects_invalid_user_spec() {
        let bad = UserSpec {
            name: "bad:name",
            ..sample_user()
        };
        assert!(update_passwd("", &bad).is_err());
        assert!(render_sudoers("bad\nname").is_err());
        assert!(render_doas_conf("bad name").is_err());
    }

    #[test]
    fn init_mountinfo_decodes_escapes_and_stacked_mounts() {
        let info = "\
22 1 0:20 / / rw,relatime shared:1 - overlay overlay rw
45 22 0:30 / /run/host rw,nosuid,nodev,relatime master:2 - tmpfs tmpfs rw
46 45 8:1 /etc /run/host/etc ro,nosuid,nodev,noexec shared:3 - ext4 /dev/sda1 ro
47 46 8:2 /etc /run/host/etc rw,nosuid,nodev shared:4 - ext4 /dev/sdb1 ro
48 45 0:40 / /run/host/my\\040dir rw,noexec,nodev - tmpfs tmpfs rw
";
        let entries = parse_mountinfo(info);
        assert_eq!(entries.len(), 5);
        assert_eq!(entries[4].mount_point, "/run/host/my dir");

        // Stacked mount: entry 47 (later) shadows 46, and its superblock is `ro`.
        let etc_flags = locked_flags_for_path(&entries, "/run/host/etc/localtime");
        assert!(etc_flags.rdonly);
        assert!(etc_flags.nosuid);
        assert!(etc_flags.nodev);
        assert!(!etc_flags.noexec);

        let dir_flags = locked_flags_for_path(&entries, "/run/host/my dir/file");
        assert!(dir_flags.noexec);
        assert!(dir_flags.nodev);
        assert!(!dir_flags.nosuid);
        assert!(dir_flags.for_remount_ro().rdonly);
        assert!(dir_flags.for_remount_ro().preserves(dir_flags));
    }

    #[test]
    fn init_resolve_host_symlink_stays_under_run_host() {
        assert_eq!(
            resolve_host_symlink_target("/run/host/etc/localtime", "../usr/share/zoneinfo/UTC"),
            "/run/host/usr/share/zoneinfo/UTC"
        );
        assert_eq!(
            resolve_host_symlink_target("/run/host/etc/localtime", "/usr/share/zoneinfo/UTC"),
            "/run/host/usr/share/zoneinfo/UTC"
        );
        assert_eq!(
            resolve_host_symlink_target("/run/host/etc/a", "../../../../etc/passwd"),
            "/run/host/etc/passwd"
        );
    }

    #[test]
    fn init_shell_resolution_fallbacks() {
        let only_bash = |p: &str| p == "/bin/bash" || p == "/bin/sh";
        assert_eq!(resolve_shell(Some("zsh"), only_bash), "/bin/bash");
        assert_eq!(resolve_shell(Some("bash"), only_bash), "/bin/bash");
        assert_eq!(
            resolve_shell(Some("/usr/bin/fish"), |p| p == "/usr/bin/fish"),
            "/usr/bin/fish"
        );
        assert_eq!(resolve_shell(Some("fish"), |p| p == "/bin/sh"), "/bin/sh");
        assert_eq!(resolve_shell(None, |_| false), "/bin/sh");
    }

    #[test]
    fn init_exclusions_and_configs_cover_key_paths() {
        let dpkg = render_dpkg_exclusions();
        assert!(dpkg.contains("path-exclude /etc/localtime\n"));
        assert!(dpkg.contains("path-exclude /var/log/journal/*\n"));

        let rpm = render_rpm_macros();
        assert!(rpm.contains("%_netsharedpath "));
        assert!(rpm.contains("/etc/localtime"));
        assert!(rpm.contains("/var/log/journal"));

        assert!(render_pacman_pre_hook().contains("PreTransaction"));
        assert!(render_pacman_post_hook().contains("PostTransaction"));
        assert!(render_pacman_pre_script().contains("/etc/localtime"));
        assert!(render_pacman_post_script().contains("/var/log/journal"));

        let pam = update_pam_su(None);
        assert!(pam.contains("pam_systemd.so"));
        assert_eq!(update_pam_su(Some(&pam)), pam);

        assert!(should_prune_host_run_entry("media", "media"));
        assert!(should_prune_host_run_entry(
            "dbus/system_bus_socket",
            "system_bus_socket"
        ));
        assert!(should_prune_host_run_entry(
            "systemd/io.systemd.Multiplexer",
            "io.systemd.Multiplexer"
        ));
        assert!(!should_prune_host_run_entry(
            "podman/podman.sock",
            "podman.sock"
        ));
    }

    fn valid_username() -> impl Strategy<Value = String> {
        "[a-z][a-z0-9_-]{0,12}"
    }

    fn arbitrary_passwd_line() -> impl Strategy<Value = String> {
        prop_oneof![
            // Valid record
            (valid_username(), 0u32..65535, 0u32..65535)
                .prop_map(|(n, u, g)| { format!("{n}:x:{u}:{g}:{n}:/home/{n}:/bin/sh") }),
            // Malformed line
            "[^\n\r\0]{0,40}",
        ]
    }

    fn arbitrary_group_line() -> impl Strategy<Value = String> {
        prop_oneof![
            (
                prop_oneof![
                    Just("sudo".to_owned()),
                    Just("wheel".to_owned()),
                    Just("root".to_owned()),
                    valid_username(),
                ],
                0u32..65535,
                prop::collection::vec(valid_username(), 0..4),
            )
                .prop_map(|(n, g, ms)| format!("{n}:x:{g}:{}", ms.join(","))),
            "[^\n\r\0]{0,40}",
        ]
    }

    fn arbitrary_shadow_line() -> impl Strategy<Value = String> {
        prop_oneof![
            (
                valid_username(),
                prop::sample::select(vec!["*", "!", "", "$6$abc"])
            )
                .prop_map(|(n, pw)| format!("{n}:{pw}:19000:0:99999:7:::")),
            "[^\n\r\0]{0,40}",
        ]
    }

    fn arbitrary_gshadow_line() -> impl Strategy<Value = String> {
        prop_oneof![
            (
                prop_oneof![
                    Just("sudo".to_owned()),
                    Just("wheel".to_owned()),
                    Just("root".to_owned()),
                    valid_username(),
                ],
                prop::collection::vec(valid_username(), 0..4),
            )
                .prop_map(|(n, ms)| format!("{n}:*::{}", ms.join(","))),
            "[^\n\r\0]{0,40}",
        ]
    }

    proptest! {
        // Claim GI1: updating passwd/group/shadow/gshadow preserves unrelated entries,
        // creates no UID/GID/username collisions, writes valid colon-delimited records,
        // and is idempotent across restarts.
        #[test]
        fn init_user_records_valid_prop(
            passwd_lines in prop::collection::vec(arbitrary_passwd_line(), 0..20),
            group_lines in prop::collection::vec(arbitrary_group_line(), 0..20),
            shadow_lines in prop::collection::vec(arbitrary_shadow_line(), 0..20),
            gshadow_lines in prop::collection::vec(arbitrary_gshadow_line(), 0..20),
            uname in valid_username(),
            uid in 1000u32..60000,
            gid in 1000u32..60000,
            rootless in any::<bool>(),
        ) {
            let home = format!("/home/{uname}/Groves/dev");
            let spec = UserSpec {
                name: &uname,
                uid,
                gid,
                home: &home,
                shell: "/bin/bash",
            };

            // /etc/passwd invariants
            let passwd_in = passwd_lines.join("\n");
            let passwd_out = update_passwd(&passwd_in, &spec).expect("valid spec");
            let mut names = BTreeSet::new();
            let mut uids = BTreeSet::new();
            let mut found_user = false;
            for line in passwd_out.lines() {
                let parts: Vec<&str> = line.split(':').collect();
                prop_assert_eq!(parts.len(), 7);
                let parsed_uid: u32 = parts[2].parse().expect("numeric uid");
                let _parsed_gid: u32 = parts[3].parse().expect("numeric gid");
                prop_assert!(names.insert(parts[0].to_owned()), "duplicate username");
                prop_assert!(uids.insert(parsed_uid), "duplicate uid");
                if parts[0] == uname {
                    prop_assert_eq!(parsed_uid, uid);
                    prop_assert_eq!(parts[5], home.as_str());
                    found_user = true;
                }
            }
            prop_assert!(found_user);
            prop_assert_eq!(update_passwd(&passwd_out, &spec).expect("idempotent"), passwd_out);

            // /etc/group invariants
            let group_in = group_lines.join("\n");
            let group_out = update_group(&group_in, &spec).expect("valid spec");
            let mut gnames = BTreeSet::new();
            let mut ggids = BTreeSet::new();
            let mut found_gid = false;
            for line in group_out.lines() {
                let parts: Vec<&str> = line.split(':').collect();
                prop_assert_eq!(parts.len(), 4);
                let parsed_gid: u32 = parts[2].parse().expect("numeric gid");
                prop_assert!(gnames.insert(parts[0].to_owned()), "duplicate group name");
                prop_assert!(ggids.insert(parsed_gid), "duplicate gid");
                if parsed_gid == gid {
                    found_gid = true;
                }
                if PRIVILEGED_GROUPS.contains(&parts[0]) {
                    let members: Vec<&str> = parts[3].split(',').filter(|m| !m.is_empty()).collect();
                    prop_assert!(members.contains(&uname.as_str()));
                }
            }
            prop_assert!(found_gid);
            prop_assert_eq!(update_group(&group_out, &spec).expect("idempotent"), group_out);

            // /etc/shadow invariants
            let shadow_in = shadow_lines.join("\n");
            let shadow_out = update_shadow(&shadow_in, &spec, rootless).expect("valid spec");
            let mut snames = BTreeSet::new();
            let mut found_shadow = false;
            for line in shadow_out.lines() {
                let parts: Vec<&str> = line.split(':').collect();
                prop_assert_eq!(parts.len(), 9);
                prop_assert!(snames.insert(parts[0].to_owned()), "duplicate shadow name");
                if parts[0] == uname {
                    found_shadow = true;
                }
            }
            prop_assert!(found_shadow);
            prop_assert_eq!(
                update_shadow(&shadow_out, &spec, rootless).expect("idempotent"),
                shadow_out
            );

            // /etc/gshadow invariants
            let gshadow_in = gshadow_lines.join("\n");
            let gshadow_out = update_gshadow(&gshadow_in, &spec).expect("valid spec");
            let mut gsnames = BTreeSet::new();
            let mut found_gshadow = false;
            for line in gshadow_out.lines() {
                let parts: Vec<&str> = line.split(':').collect();
                prop_assert_eq!(parts.len(), 4);
                prop_assert!(gsnames.insert(parts[0].to_owned()), "duplicate gshadow name");
                if parts[0] == uname {
                    found_gshadow = true;
                }
            }
            prop_assert!(found_gshadow);
            prop_assert_eq!(
                update_gshadow(&gshadow_out, &spec).expect("idempotent"),
                gshadow_out
            );
        }

        // Claim GI2: parsing /proc/self/mountinfo and computing remount flags preserves
        // every kernel-locked mount flag (MS_RDONLY, MS_NOSUID, MS_NODEV, MS_NOEXEC, atime).
        #[test]
        fn init_mount_flags_preserved_prop(
            rdonly in any::<bool>(),
            super_ro in any::<bool>(),
            nosuid in any::<bool>(),
            nodev in any::<bool>(),
            noexec in any::<bool>(),
            noatime in any::<bool>(),
            nodiratime in any::<bool>(),
            relatime in any::<bool>(),
            has_opt_field in any::<bool>(),
            subpath in "[a-z0-9_]{1,10}",
        ) {
            let mut opts = Vec::new();
            opts.push(if rdonly { "ro" } else { "rw" });
            if nosuid { opts.push("nosuid"); }
            if nodev { opts.push("nodev"); }
            if noexec { opts.push("noexec"); }
            if noatime { opts.push("noatime"); }
            if nodiratime { opts.push("nodiratime"); }
            if relatime { opts.push("relatime"); }
            let super_opt = if super_ro { "ro" } else { "rw" };
            let optional = if has_opt_field { "shared:1 master:2 " } else { "" };

            let mountinfo = format!(
                "1 0 0:1 / / rw - overlay overlay rw\n\
                 2 1 8:1 / /run/host/etc {} {optional}- ext4 /dev/sda1 {super_opt}\n",
                opts.join(",")
            );
            let entries = parse_mountinfo(&mountinfo);
            prop_assert_eq!(entries.len(), 2);

            let query = format!("/run/host/etc/{subpath}");
            let locked = locked_flags_for_path(&entries, &query);
            let expected = MountFlags {
                rdonly: rdonly || super_ro,
                nosuid,
                nodev,
                noexec,
                noatime,
                nodiratime,
                relatime,
            };
            prop_assert_eq!(locked, expected);

            let ro_remount = locked.for_remount_ro();
            prop_assert!(ro_remount.rdonly);
            prop_assert!(ro_remount.preserves(locked));
            prop_assert_eq!(ro_remount.to_ms_bits() & MS_RDONLY, MS_RDONLY);
            if nosuid { prop_assert_ne!(ro_remount.to_ms_bits() & MS_NOSUID, 0); }
            if nodev { prop_assert_ne!(ro_remount.to_ms_bits() & MS_NODEV, 0); }
            if noexec { prop_assert_ne!(ro_remount.to_ms_bits() & MS_NOEXEC, 0); }
        }
    }
}
