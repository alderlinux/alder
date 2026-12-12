//! Resource limits: what the Change dialog may ask for, and the request that
//! `podman update` takes. Pure.

use crate::spec::{CpuLimit, MemoryLimit, ResourceLimits};
use crate::wire::SemVer;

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
    if let Some(c) = cpu {
        if c == 0 || c > host_cores {
            return Err(Refused::Cores { have: host_cores });
        }
    }
    if let Some(m) = memory {
        if m < MIN_MEMORY || m > host_memory {
            return Err(Refused::Memory { have: host_memory });
        }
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
