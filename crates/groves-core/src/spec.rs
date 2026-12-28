//! The container specification, as a pure function of a definition and the
//! host (claim E1: total; claim E2: field by field what Distrobox 1.8.2.6's
//! `create` passes Podman, for the fields in [`CONTRACT`]).
//!
//! The difference from Distrobox's defaults is the home: a grove's own
//! directory with Projects shared, instead of the whole host home.

use crate::definition::{
    Definition, LABEL_FORMAT, LABEL_ID, LABEL_MANAGER, LABEL_SCRIPTS, MANAGER_DISTROBOX,
};
use crate::wire::KeepId;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The Distrobox release whose scripts are bundled and whose `create` this follows.
pub const DISTROBOX_VERSION: &str = "1.8.2.6";

/// The `groves-init` release version stamped on containers created with it.
pub const GROVES_INIT_VERSION: &str = "0.1.0";

/// Label: the `groves-init` version the grove was created with.
pub const LABEL_INIT: &str = "dev.alderlinux.groves.init";

/// Which container init mechanism a grove specification mounts at `/usr/bin/entrypoint`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InitKind {
    /// Static Rust `groves-init` binary bind-mounted read-only at `/usr/bin/entrypoint`.
    GrovesInit {
        /// Version stamped on [`LABEL_INIT`].
        version: String,
        /// Path to the `groves-init` binary as the host sees it.
        binary_path: PathBuf,
    },
    /// Bundled Distrobox shell scripts (fallback for arbitrary images, Alpine, and existing boxes).
    DistroboxScripts {
        /// Version stamped on [`LABEL_SCRIPTS`].
        version: String,
        /// Directory holding `distrobox-init`, `distrobox-export`, and `distrobox-host-exec`.
        scripts_dir: PathBuf,
    },
}

/// The fields of Distrobox's `create` that Groves relies on, re-checked at
/// each bump of [`DISTROBOX_VERSION`].
pub const CONTRACT: [&str; 17] = [
    "--privileged",
    "--security-opt label=disable",
    "--security-opt apparmor=unconfined",
    "--pids-limit=-1",
    "--user root:root",
    "--ipc host",
    "--network host",
    "--pid host",
    "--label manager=distrobox",
    "--env SHELL, HOME, container, TERMINFO_DIRS, CONTAINER_ID",
    "--volume /tmp, home, /run/host, /dev, /sys, /dev/pts, /dev/null:/dev/ptmx, /var/log/journal",
    "--volume XDG_RUNTIME_DIR",
    "--volume /etc/hosts, /etc/resolv.conf, /etc/hostname (ro)",
    "--annotation run.oci.keep_original_groups=1",
    "--userns keep-id:size=65536 (plain keep-id before Podman 5.4)",
    "--entrypoint /usr/bin/entrypoint",
    "entrypoint arguments: --verbose --name --user --group --home --init --nvidia --pre-init-hooks --additional-packages --",
];

/// Facts about the host and the user, gathered at the edge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostContext {
    /// Login name.
    pub user_name: String,
    /// User ID.
    pub uid: u32,
    /// Primary group ID.
    pub gid: u32,
    /// Home directory, as the host sees it.
    pub home: String,
    /// Basename of the login shell (`bash`).
    pub shell: String,
    /// Where the Distrobox scripts are, as the host sees it.
    pub scripts_dir: String,
    /// `/run/user/<uid>` when it exists.
    pub runtime_dir: Option<String>,
    /// Top-level directories to mount one by one under `/run/host` (needed
    /// with runc); `None` mounts `/` whole (crun).
    pub root_dirs: Option<Vec<RootDir>>,
    /// Which of `/etc/hosts`, `/etc/resolv.conf`, `/etc/hostname` exist.
    pub net_files: Vec<String>,
    /// `/var/home/<user>` when it exists and is not the home (ostree systems).
    pub var_home: Option<String>,
    /// Podman has `crun`.
    pub crun: bool,
    /// `/sys/fs/selinux` exists.
    pub selinux_sys: bool,
    /// The user namespace request this host's Podman accepts.
    pub keep_id: KeepId,
}

/// A top-level host directory and whether its mount is read-only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RootDir {
    /// `/usr`.
    pub path: String,
    /// Mounted read-only.
    pub read_only: bool,
}

/// `nsmode` of a namespace.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Namespace {
    /// `host`, `keep-id`...
    pub nsmode: String,
    /// Options, for `keep-id`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

/// A bind mount.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Mount {
    /// Path in the container.
    pub destination: String,
    /// `bind`.
    #[serde(rename = "type")]
    pub kind: String,
    /// Path on the host.
    pub source: String,
    /// `rslave`, `ro`...
    pub options: Vec<String>,
}

/// An anonymous volume.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Volume {
    /// Always empty: anonymous.
    #[serde(rename = "Name")]
    pub name: String,
    /// Path in the container.
    #[serde(rename = "Dest")]
    pub dest: String,
}

/// CPU limit.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct CpuLimit {
    /// Microseconds per period.
    pub quota: i64,
    /// Period in microseconds.
    pub period: u64,
}

/// Memory limit.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct MemoryLimit {
    /// Bytes.
    pub limit: i64,
}

/// Resource limits.
#[derive(Clone, Debug, Default, Serialize, PartialEq, Eq)]
pub struct ResourceLimits {
    /// CPU.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cpu: Option<CpuLimit>,
    /// Memory.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory: Option<MemoryLimit>,
}

/// The body of `POST /libpod/containers/create`.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct ContainerSpec {
    /// Container name.
    pub name: String,
    /// Image.
    pub image: String,
    /// Host name.
    pub hostname: String,
    /// `--privileged`.
    pub privileged: bool,
    /// `disable`: the API takes the value of `--security-opt label=disable` without the `label=` (Podman 6 rejects it with).
    pub selinux_opts: Vec<String>,
    /// `unconfined`.
    pub apparmor_profile: String,
    /// `-1`.
    pub pids_limit: i64,
    /// `root:root`.
    pub user: String,
    /// Host IPC.
    pub ipcns: Namespace,
    /// Host network.
    pub netns: Namespace,
    /// Host PID.
    pub pidns: Namespace,
    /// `keep-id`.
    pub userns: Namespace,
    /// Labels.
    pub labels: BTreeMap<String, String>,
    /// Annotations.
    pub annotations: BTreeMap<String, String>,
    /// Environment.
    pub env: BTreeMap<String, String>,
    /// Bind mounts.
    pub mounts: Vec<Mount>,
    /// Anonymous volumes.
    pub volumes: Vec<Volume>,
    /// `/usr/bin/entrypoint`.
    pub entrypoint: Vec<String>,
    /// Arguments of the entrypoint.
    pub command: Vec<String>,
    /// `crun` when present.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oci_runtime: Option<String>,
    /// Limits.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resource_limits: Option<ResourceLimits>,
}

/// Where the grove's home is inside the container (and on the host).
#[must_use]
pub fn grove_home(def: &Definition, host: &HostContext) -> String {
    if def.options.own_home {
        format!("{}/Groves/{}", host.home, def.name)
    } else {
        host.home.clone()
    }
}

fn host_ns() -> Namespace {
    Namespace {
        nsmode: "host".to_owned(),
        value: None,
    }
}

fn bind(source: &str, destination: &str, options: &[&str]) -> Mount {
    Mount {
        destination: destination.to_owned(),
        kind: "bind".to_owned(),
        source: source.to_owned(),
        options: options.iter().map(|o| (*o).to_owned()).collect(),
    }
}

/// The specification for a definition on a host using Distrobox scripts. Total: no input fails.
#[must_use]
pub fn container_spec(def: &Definition, host: &HostContext) -> ContainerSpec {
    container_spec_with_init(
        def,
        host,
        &InitKind::DistroboxScripts {
            version: DISTROBOX_VERSION.to_owned(),
            scripts_dir: PathBuf::from(&host.scripts_dir),
        },
    )
}

/// The specification for a definition on a host with an explicit [`InitKind`].
/// Total: no input fails.
#[must_use]
pub fn container_spec_with_init(
    def: &Definition,
    host: &HostContext,
    init: &InitKind,
) -> ContainerSpec {
    let home = grove_home(def, host);
    let name = def.name.to_string();
    let rslave = ["rslave"];
    let mut mounts = vec![bind("/tmp", "/tmp", &rslave)];
    match init {
        InitKind::GrovesInit { binary_path, .. } => {
            let binary = binary_path.to_string_lossy();
            mounts.push(bind(&binary, "/usr/bin/entrypoint", &["ro"]));
        }
        InitKind::DistroboxScripts { scripts_dir, .. } => {
            let dir = scripts_dir.to_string_lossy();
            mounts.push(bind(
                &format!("{dir}/distrobox-init"),
                "/usr/bin/entrypoint",
                &["ro"],
            ));
            mounts.push(bind(
                &format!("{dir}/distrobox-export"),
                "/usr/bin/distrobox-export",
                &["ro"],
            ));
            mounts.push(bind(
                &format!("{dir}/distrobox-host-exec"),
                "/usr/bin/distrobox-host-exec",
                &["ro"],
            ));
        }
    }
    if def.options.own_home {
        mounts.push(bind(&home, &home, &rslave));
        if def.options.share_projects {
            let projects = format!("{}/Projects", host.home);
            mounts.push(bind(&projects, &format!("{home}/Projects"), &rslave));
        }
    } else {
        mounts.push(bind(&host.home, &host.home, &rslave));
    }
    match &host.root_dirs {
        Some(dirs) => {
            for d in dirs {
                let opts: &[&str] = if d.read_only {
                    &["ro", "rslave"]
                } else {
                    &rslave
                };
                mounts.push(bind(&d.path, &format!("/run/host{}", d.path), opts));
            }
        }
        None => mounts.push(bind("/", "/run/host/", &rslave)),
    }
    mounts.push(bind("/dev", "/dev", &rslave));
    mounts.push(bind("/sys", "/sys", &rslave));
    mounts.push(bind("/dev/null", "/dev/ptmx", &[]));
    if let Some(var_home) = &host.var_home {
        mounts.push(bind(var_home, var_home, &rslave));
    }
    if let Some(rt) = &host.runtime_dir {
        mounts.push(bind(rt, rt, &rslave));
    }
    for f in &host.net_files {
        mounts.push(bind(f, f, &["ro"]));
    }

    let mut volumes = vec![
        Volume {
            name: String::new(),
            dest: "/dev/pts".to_owned(),
        },
        Volume {
            name: String::new(),
            dest: "/var/log/journal".to_owned(),
        },
    ];
    if host.selinux_sys {
        volumes.push(Volume {
            name: String::new(),
            dest: "/sys/fs/selinux".to_owned(),
        });
    }

    let mut env = BTreeMap::new();
    env.insert("SHELL".to_owned(), host.shell.clone());
    env.insert("HOME".to_owned(), home.clone());
    env.insert("container".to_owned(), "podman".to_owned());
    env.insert(
        "TERMINFO_DIRS".to_owned(),
        "/usr/share/terminfo:/run/host/usr/share/terminfo".to_owned(),
    );
    env.insert("CONTAINER_ID".to_owned(), name.clone());
    if def.options.own_home {
        env.insert("DISTROBOX_HOST_HOME".to_owned(), host.home.clone());
    }

    let mut labels = BTreeMap::new();
    labels.insert(LABEL_MANAGER.to_owned(), MANAGER_DISTROBOX.to_owned());
    labels.insert("distrobox.unshare_groups".to_owned(), "0".to_owned());
    labels.insert(LABEL_ID.to_owned(), def.id.to_string());
    labels.insert(LABEL_FORMAT.to_owned(), "1".to_owned());
    match init {
        InitKind::GrovesInit { version, .. } => {
            labels.insert(LABEL_INIT.to_owned(), version.clone());
        }
        InitKind::DistroboxScripts { version, .. } => {
            labels.insert(LABEL_SCRIPTS.to_owned(), version.clone());
        }
    }

    let mut annotations = BTreeMap::new();
    annotations.insert("run.oci.keep_original_groups".to_owned(), "1".to_owned());

    let command: Vec<String> = match init {
        InitKind::GrovesInit { .. } => {
            let mut args = vec![
                "--name".to_owned(),
                host.user_name.clone(),
                "--uid".to_owned(),
                host.uid.to_string(),
                "--gid".to_owned(),
                host.gid.to_string(),
                "--home".to_owned(),
                home,
                "--shell".to_owned(),
                host.shell.clone(),
            ];
            if def.options.own_home {
                args.push("--own-home".to_owned());
            }
            args
        }
        InitKind::DistroboxScripts { .. } => [
            "--verbose",
            "--name",
            &host.user_name,
            "--user",
            &host.uid.to_string(),
            "--group",
            &host.gid.to_string(),
            "--home",
            &home,
            "--init",
            "0",
            "--nvidia",
            "0",
            "--pre-init-hooks",
            "",
            "--additional-packages",
            "",
            "--",
            "",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect(),
    };

    let cpu = def.options.cpu_limit.map(|cores| CpuLimit {
        quota: i64::from(cores).saturating_mul(100_000),
        period: 100_000,
    });
    let memory = def.options.memory_limit.map(|b| MemoryLimit {
        limit: i64::try_from(b).unwrap_or(i64::MAX),
    });
    let resource_limits = if cpu.is_some() || memory.is_some() {
        Some(ResourceLimits { cpu, memory })
    } else {
        None
    };

    ContainerSpec {
        name: name.clone(),
        image: def.image.to_string(),
        hostname: name,
        privileged: true,
        selinux_opts: vec!["disable".to_owned()],
        apparmor_profile: "unconfined".to_owned(),
        pids_limit: -1,
        user: "root:root".to_owned(),
        ipcns: host_ns(),
        netns: host_ns(),
        pidns: host_ns(),
        userns: Namespace {
            nsmode: "keep-id".to_owned(),
            value: host.keep_id.option().map(str::to_owned),
        },
        labels,
        annotations,
        env,
        mounts,
        volumes,
        entrypoint: vec!["/usr/bin/entrypoint".to_owned()],
        command,
        oci_runtime: host.crun.then(|| "crun".to_owned()),
        resource_limits,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curated::{CURATED, supports_groves_init};
    use crate::definition::Options;
    use groves_kernel::{GroveId, GroveName, ImageRef};

    fn test_host() -> HostContext {
        HostContext {
            user_name: "alice".into(),
            uid: 1000,
            gid: 1000,
            home: "/home/alice".into(),
            shell: "bash".into(),
            scripts_dir: "/home/alice/.local/share/groves/distrobox/1.8.2.6".into(),
            runtime_dir: Some("/run/user/1000".into()),
            root_dirs: None,
            net_files: vec!["/etc/hosts".into()],
            var_home: None,
            crun: true,
            selinux_sys: false,
            keep_id: KeepId::Sized,
        }
    }

    fn test_def(image: &str, own_home: bool) -> Definition {
        Definition {
            id: GroveId::parse(&"ab".repeat(16)).expect("id"),
            name: GroveName::parse("work").expect("name"),
            image: ImageRef::parse(image).expect("image"),
            options: Options {
                own_home,
                ..Options::default()
            },
            adopted: false,
        }
    }

    #[test]
    fn groves_init_spec_mounts_only_binary_and_sets_init_label() {
        let def = test_def(CURATED[0].image, true);
        let host = test_host();
        let init = InitKind::GrovesInit {
            version: GROVES_INIT_VERSION.to_owned(),
            binary_path: PathBuf::from("/home/alice/.local/share/groves/init/0.1.0/groves-init"),
        };
        let spec = container_spec_with_init(&def, &host, &init);

        assert_eq!(
            spec.labels.get(LABEL_MANAGER).map(String::as_str),
            Some(MANAGER_DISTROBOX)
        );
        assert_eq!(
            spec.labels.get(LABEL_ID).map(String::as_str),
            Some(def.id.as_str())
        );
        assert_eq!(spec.labels.get(LABEL_FORMAT).map(String::as_str), Some("1"));
        assert_eq!(
            spec.labels.get(LABEL_INIT).map(String::as_str),
            Some(GROVES_INIT_VERSION)
        );
        assert!(!spec.labels.contains_key(LABEL_SCRIPTS));

        assert!(spec.mounts.iter().any(|m| {
            m.source == "/home/alice/.local/share/groves/init/0.1.0/groves-init"
                && m.destination == "/usr/bin/entrypoint"
                && m.options == ["ro"]
        }));
        assert!(
            !spec
                .mounts
                .iter()
                .any(|m| m.destination == "/usr/bin/distrobox-export")
        );
        assert!(
            !spec
                .mounts
                .iter()
                .any(|m| m.destination == "/usr/bin/distrobox-host-exec")
        );
        assert!(spec.command.contains(&"--own-home".to_owned()));
        assert!(spec.command.contains(&"--uid".to_owned()));
    }

    #[test]
    fn curated_groves_init_excludes_alpine_and_arbitrary_images() {
        for distro in &CURATED[..5] {
            let image = ImageRef::parse(distro.image).expect("curated image");
            assert!(
                supports_groves_init(&image),
                "{} should use groves-init",
                distro.title
            );
        }
        let alpine = ImageRef::parse(CURATED[5].image).expect("alpine");
        assert!(!supports_groves_init(&alpine));
        let arbitrary = ImageRef::parse("docker.io/library/ubuntu:24.04").expect("arbitrary");
        assert!(!supports_groves_init(&arbitrary));
    }
}
