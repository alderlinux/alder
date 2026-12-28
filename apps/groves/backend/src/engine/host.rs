use crate::engine::paths::Paths;
use groves_core::spec::{HostContext, RootDir};
use groves_core::wire::KeepId;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

/// Whether Groves runs inside a Flatpak sandbox.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlatpakMode {
    /// A normal process.
    No,
    /// Inside the sandbox: host facts come from the sandbox's view.
    Yes,
}

impl FlatpakMode {
    /// Detect.
    #[must_use]
    pub fn detect() -> Self {
        if Path::new("/.flatpak-info").exists() {
            Self::Yes
        } else {
            Self::No
        }
    }
}

fn mount_is_read_only(mountinfo: &str, path: &str) -> bool {
    let mut best: Option<(usize, bool)> = None;
    for line in mountinfo.lines() {
        let mut f = line.split_whitespace();
        let (Some(mount_point), Some(options)) = (f.nth(4), f.next()) else {
            continue;
        };
        let covers = path == mount_point
            || path.starts_with(&format!("{}/", mount_point.trim_end_matches('/')));
        if covers && best.is_none_or(|(len, _)| mount_point.len() >= len) {
            best = Some((mount_point.len(), options.split(',').any(|o| o == "ro")));
        }
    }
    best.is_some_and(|(_, ro)| ro)
}

/// Facts about the host the container specification needs. `runc` selects
/// the per-directory root mounts Distrobox uses with runc.
#[must_use]
pub fn gather_host(
    paths: &Paths,
    scripts_dir: &Path,
    oci_runtime: &str,
    mode: FlatpakMode,
    keep_id: KeepId,
) -> Option<HostContext> {
    let me = std::fs::metadata("/proc/self").ok()?;
    let (uid, gid) = (me.uid(), me.gid());
    let user_name = user_name_of(uid)?;
    let shell = std::env::var("SHELL")
        .ok()
        .and_then(|s| s.rsplit('/').next().map(str::to_owned))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "bash".to_owned());
    let runtime_dir = {
        let d = format!("/run/user/{uid}");
        Path::new(&d).exists().then_some(d)
    };
    let root_dirs = if oci_runtime == "runc" && mode == FlatpakMode::No {
        let mountinfo = std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
        let mut dirs: Vec<RootDir> = std::fs::read_dir("/")
            .ok()?
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .filter_map(|e| e.path().to_str().map(str::to_owned))
            .map(|p| RootDir {
                read_only: mount_is_read_only(&mountinfo, &p),
                path: p,
            })
            .collect();
        dirs.sort_by(|a, b| a.path.cmp(&b.path));
        Some(dirs)
    } else {
        None
    };
    let net_files = ["/etc/hosts", "/etc/resolv.conf", "/etc/hostname"]
        .iter()
        .filter(|f| Path::new(f).exists())
        .map(|f| (*f).to_owned())
        .collect();
    let home = paths.home.to_str()?.to_owned();
    let var_home = {
        let v = format!("/var/home/{user_name}");
        (Path::new(&v).is_dir() && v != home).then_some(v)
    };
    Some(HostContext {
        user_name,
        uid,
        gid,
        home,
        shell,
        scripts_dir: scripts_dir.to_str()?.to_owned(),
        runtime_dir,
        root_dirs,
        net_files,
        var_home,
        crun: crate::engine::launch::which("crun").is_some(),
        selinux_sys: Path::new("/sys/fs/selinux").exists(),
        keep_id,
    })
}

/// The user's login name: `USER`, `LOGNAME`, or the passwd entry of the user running this.
fn user_name_of(uid: u32) -> Option<String> {
    std::env::var("USER")
        .or_else(|_| std::env::var("LOGNAME"))
        .ok()
        .filter(|u| !u.is_empty())
        .or_else(|| {
            let passwd = std::fs::read_to_string("/etc/passwd").ok()?;
            passwd.lines().find_map(|l| {
                let f: Vec<&str> = l.split(':').collect();
                (f.get(2).and_then(|u| u.parse::<u32>().ok()) == Some(uid))
                    .then(|| f.first().map(|s| (*s).to_owned()))?
            })
        })
}

/// The user's login name, as [`gather_host`] reads it.
#[must_use]
pub fn user_name() -> Option<String> {
    user_name_of(std::fs::metadata("/proc/self").ok()?.uid())
}
