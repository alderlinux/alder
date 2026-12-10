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

/// The body of `POST /libpod/containers/{name}/update`. A missing limit is
/// sent as -1, which is what removes one (0 is refused by the runtime).
#[must_use]
pub fn update_body(cpu: Option<u32>, memory: Option<u64>) -> ResourceLimits {
    ResourceLimits {
        cpu: Some(CpuLimit {
            quota: cpu.map_or(-1, |c| i64::from(c).saturating_mul(100_000)),
            period: 100_000,
        }),
        memory: Some(MemoryLimit {
            limit: memory.map_or(-1, |m| i64::try_from(m).unwrap_or(i64::MAX)),
        }),
    }
}
