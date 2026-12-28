use crate::engine::error::EngineError;
use crate::engine::host::FlatpakMode;
use std::path::PathBuf;
use std::process::Command;

/// Find an executable on `PATH`.
#[must_use]
pub fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}

/// The command line that runs `argv` on the host: as it is for a normal
/// process (Alder's native install), through `flatpak-spawn --host` from a
/// sandbox.
fn on_host(mode: FlatpakMode, mut argv: Vec<String>) -> Vec<String> {
    if mode == FlatpakMode::Yes {
        let mut host = vec!["flatpak-spawn".to_owned(), "--host".to_owned()];
        host.append(&mut argv);
        argv = host;
    }
    argv
}

/// Turn on the user's Podman socket now and at every login.
///
/// # Errors
///
/// [`EngineError::Launch`] with what `systemctl` said, or when it cannot run.
pub fn enable_podman_socket(mode: FlatpakMode) -> Result<(), EngineError> {
    let argv = on_host(
        mode,
        ["systemctl", "--user", "enable", "--now", "podman.socket"]
            .map(str::to_owned)
            .to_vec(),
    );
    let (program, args) = argv
        .split_first()
        .ok_or_else(|| EngineError::Launch("nothing to run".into()))?;
    let out = Command::new(program)
        .args(args)
        .output()
        .map_err(|e| EngineError::Launch(format!("Could not run systemctl: {e}")))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(EngineError::Launch(format!(
            "systemctl said: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )))
    }
}

/// Look at this computer after a failed connect and say which condition it is.
#[must_use]
pub fn diagnose(error: &EngineError) -> groves_model::diagnosis::Diagnosis {
    use groves_model::diagnosis::{Distro, Facts, Failure, classify, has_subid_range};
    let failure = match error {
        EngineError::Podman(crate::podman::Error::NoSocket(_)) => Failure::NoSocket,
        EngineError::Podman(crate::podman::Error::TooOld { found, needed }) => Failure::TooOld {
            found: found.clone(),
            needed: needed.clone(),
        },
        other => Failure::Other(other.to_string()),
    };
    let sandbox = FlatpakMode::detect() == FlatpakMode::Yes;
    let read = |p: &str| std::fs::read_to_string(p).ok();
    let user = std::env::var("USER").unwrap_or_default();
    let uid = rustix_uid();
    // Inside the sandbox /etc/subuid is not the host's: do not guess.
    let subids = if sandbox {
        None
    } else {
        read("/etc/subuid")
            .zip(read("/etc/subgid"))
            .map(|(u, g)| has_subid_range(&u, &user, uid) && has_subid_range(&g, &user, uid))
    };
    classify(&Facts {
        failure,
        podman_installed: (!sandbox).then(|| which("podman").is_some()),
        docker_installed: which("docker").is_some(),
        subids,
        distro: read("/etc/os-release").map_or(Distro::Unknown, |t| Distro::from_os_release(&t)),
    })
}

fn rustix_uid() -> u32 {
    std::fs::metadata("/proc/self")
        .map(|m| std::os::unix::fs::MetadataExt::uid(&m))
        .unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn native_runs_commands_as_they_are() {
        assert_eq!(
            on_host(FlatpakMode::No, v(&["code", "-n"])),
            v(&["code", "-n"])
        );
    }

    #[test]
    fn sandbox_goes_through_flatpak_spawn() {
        assert_eq!(
            on_host(FlatpakMode::Yes, v(&["code", "-n"])),
            v(&["flatpak-spawn", "--host", "code", "-n"])
        );
    }
}
