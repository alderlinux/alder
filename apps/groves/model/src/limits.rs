//! Resource limits: what the Change dialog may ask for, and the request that
//! `podman update` takes. Pure.

use groves_core::spec::{CpuLimit, MemoryLimit, ResourceLimits};
use groves_core::wire::SemVer;

/// 256 MiB: below this a grove cannot start its init.
pub const MIN_MEMORY: u64 = 256 * 1024 * 1024;

/// Podman 5.0 is the first with the container update endpoint.
pub const UPDATE_SINCE: SemVer = SemVer {
    major: 5,
    minor: 0,
    patch: 0,
};

/// Whether this Podman can change limits on a container that exists.
#[must_use]
pub fn can_update(podman: SemVer) -> bool {
    podman >= UPDATE_SINCE
}

/// Why a requested limit was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// Zero cores, or more than the computer has.
    Cores {
        /// How many the computer has.
        have: u32,
    },
    /// Less than [`MIN_MEMORY`] or more than the computer has.
    Memory {
        /// How much the computer has, in bytes.
        have: u64,
    },
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cores { have } => write!(f, "Choose between 1 and {have} cores."),
            Self::Memory { have } => write!(
                f,
                "Choose between 256 MB and {}.",
                crate::format::bytes(*have)
            ),
        }
    }
}

/// Check a request against the computer. `None` means no limit.
///
/// # Errors
///
/// [`Refused`] says which value is out of range.
pub fn validate(
    cpu: Option<u32>,
    memory: Option<u64>,
    host_cores: u32,
    host_memory: u64,
) -> Result<(), Refused> {
    if let Some(c) = cpu
        && (c == 0 || c > host_cores)
    {
        return Err(Refused::Cores { have: host_cores });
    }
    if let Some(m) = memory
        && (m < MIN_MEMORY || m > host_memory)
    {
        return Err(Refused::Memory { have: host_memory });
    }
    Ok(())
}

/// The CPU period every limit is expressed in, in microseconds.
pub const CPU_PERIOD: u64 = 100_000;

/// The body of `POST /libpod/containers/{name}/update`.
///
/// No memory limit is sent as -1, which removes it. No CPU limit is **not** sent as -1: on
/// Podman 5.7 with systemd cgroups that updates the container's inner cgroup to `max` but
/// leaves its scope at `1000 100000`, one percent of a core (#672). It is sent as a quota
/// of every core the computer has, which the machine cannot exceed, so nothing throttles.
pub fn update_body(cpu: Option<u32>, memory: Option<u64>, host_cores: u32) -> ResourceLimits {
    ResourceLimits {
        cpu: Some(CpuLimit {
            quota: i64::from(cpu.unwrap_or(host_cores).max(1)).saturating_mul(100_000),
            period: CPU_PERIOD,
        }),
        memory: Some(MemoryLimit {
            limit: memory.map_or(-1, |m| i64::try_from(m).unwrap_or(i64::MAX)),
        }),
    }
}

/// Why setting a memory limit needs a second, explicit confirmation: the kernel would reclaim
/// and then OOM-kill the grove (`OOMKilled`, exit 137; the Arch grove of #552 used 1.2 GB
/// and was killed by 512 MiB). Groves never kills silently (#655).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Warning {
    /// The grove uses more than the limit asked for.
    Below {
        /// What it uses now, in bytes.
        used: u64,
        /// The limit asked for, in bytes.
        limit: u64,
    },
    /// The grove is running and its use could not be read: not assumed safe.
    UnknownUse {
        /// The limit asked for, in bytes.
        limit: u64,
    },
}

impl Warning {
    /// The sentence the sheet shows, in plain words.
    #[must_use]
    pub fn message(&self) -> String {
        match *self {
            Self::Below { used, limit } => format!(
                "This grove is using {}. A {} limit will stop it.",
                crate::format::bytes(used),
                crate::format::bytes(limit)
            ),
            Self::UnknownUse { limit } => format!(
                "Groves could not read how much memory this grove is using. A {} limit may stop it.",
                crate::format::bytes(limit)
            ),
        }
    }
}

/// Whether the memory `limit` (`None`: no limit) asked for a grove that `running` or not and
/// uses `current` bytes (`None`: unknown) needs the person's confirmation. A stopped grove
/// uses nothing the limit can kill; no limit, or one at or above the use, kills nothing.
#[must_use]
pub fn needs_warning(running: bool, current: Option<u64>, limit: Option<u64>) -> Option<Warning> {
    let limit = limit?;
    if !running {
        return None;
    }
    match current {
        Some(used) if limit < used => Some(Warning::Below { used, limit }),
        Some(_) => None,
        None => Some(Warning::UnknownUse { limit }),
    }
}

/// What pressing "Change" did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Submitted {
    /// The change was sent.
    Applied,
    /// Nothing was sent: show the warning and ask again with `confirmed`.
    NeedsConfirmation(Warning),
}

/// The one way the Limits sheet reaches the engine: `change` is called exactly when there is
/// nothing to warn about, or the person has confirmed the warning.
pub fn submit(
    running: bool,
    current: Option<u64>,
    cpu: Option<u32>,
    memory: Option<u64>,
    confirmed: bool,
    mut change: impl FnMut(Option<u32>, Option<u64>),
) -> Submitted {
    if let Some(w) = needs_warning(running, current, memory)
        && !confirmed
    {
        return Submitted::NeedsConfirmation(w);
    }
    change(cpu, memory);
    Submitted::Applied
}

/// The bytes a cgroup's `memory.current` file holds: decimal digits and a newline. Anything
/// else (empty, a sign, text, a number too big) is `None`, never zero: an unreadable use is
/// reported as unknown, so the warning is never understated (#681).
#[must_use]
pub fn parse_memory_current(text: &str) -> Option<u64> {
    let digits = text.strip_suffix('\n').unwrap_or(text);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// What `Resources` says of one grove (#349): its cgroup while its container runs, and its limits.
/// The limits are Groves' own for a grove Groves made (the definition, as the Limits sheet shows
/// them) and Podman's for an adopted box. Zero is no limit, never the computer's size.
#[must_use]
pub fn wire_resources(
    def: &groves_core::definition::Definition,
    running: bool,
    inspect: Option<&groves_core::wire::ContainerInspect>,
) -> (String, u32, u64) {
    let cgroup = match inspect {
        Some(i) if running && i.state.running => i.state.cgroup_path.clone(),
        _ => String::new(),
    };
    let (cpu, memory) = if def.adopted {
        inspect.map_or((0, 0), |i| {
            let millis = u32::try_from(i.host_config.nano_cpus.checked_div(1_000_000).unwrap_or(0))
                .unwrap_or(0);
            (millis, u64::try_from(i.host_config.memory).unwrap_or(0))
        })
    } else {
        (
            def.options.cpu_limit.map_or(0, |c| c.saturating_mul(1000)),
            def.options.memory_limit.unwrap_or(0),
        )
    };
    (cgroup, cpu, memory)
}

#[cfg(test)]
mod resources_tests {
    use super::wire_resources;
    use groves_core::definition::{Definition, Options};
    use groves_core::wire::{ContainerInspect, InspectHostConfig, InspectState};
    use groves_kernel::{GroveId, GroveName, ImageRef};

    fn def(adopted: bool, options: Options) -> Definition {
        Definition {
            id: GroveId::parse(&"ab".repeat(16)).expect("id"),
            name: GroveName::parse("rust").expect("name"),
            image: ImageRef::parse("registry.fedoraproject.org/fedora-toolbox:45").expect("image"),
            options,
            adopted,
        }
    }

    fn inspect(running: bool) -> ContainerInspect {
        ContainerInspect {
            state: InspectState {
                running,
                cgroup_path: if running {
                    "/a/libpod-x.scope".into()
                } else {
                    String::new()
                },
                ..InspectState::default()
            },
            host_config: InspectHostConfig {
                nano_cpus: 2_500_000_000,
                memory: 1 << 30,
            },
            ..ContainerInspect::default()
        }
    }

    #[test]
    fn gr4_a_grove_groves_made_reports_its_own_limits_in_thousandths_and_bytes() {
        let options = Options {
            cpu_limit: Some(6),
            memory_limit: Some(8 << 30),
            ..Options::default()
        };
        let got = wire_resources(&def(false, options), true, Some(&inspect(true)));
        assert_eq!(got, ("/a/libpod-x.scope".to_owned(), 6000, 8 << 30));
        let none = wire_resources(&def(false, Options::default()), true, Some(&inspect(true)));
        assert_eq!(
            (none.1, none.2),
            (0, 0),
            "no limit is zero, whatever Podman says"
        );
    }

    #[test]
    fn gr4_an_adopted_box_reports_what_podman_does() {
        let got = wire_resources(&def(true, Options::default()), true, Some(&inspect(true)));
        assert_eq!(got, ("/a/libpod-x.scope".to_owned(), 2500, 1 << 30));
        assert_eq!(
            wire_resources(&def(true, Options::default()), true, None),
            (String::new(), 0, 0)
        );
    }

    #[test]
    fn gr2_a_grove_that_is_not_running_has_no_cgroup() {
        let stopped = wire_resources(&def(false, Options::default()), false, Some(&inspect(true)));
        assert_eq!(stopped.0, "");
        let exited = wire_resources(&def(false, Options::default()), true, Some(&inspect(false)));
        assert_eq!(exited.0, "");
    }
}
