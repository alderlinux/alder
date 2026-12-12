use crate::error::EngineError;
use crate::host::FlatpakMode;
use groves_core::launch::{terminal_command, vscode_folder_uri, vscode_link};
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// Find an executable on `PATH`.
#[must_use]
pub fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}

fn host_has(mode: FlatpakMode, name: &str) -> bool {
    match mode {
        FlatpakMode::No => which(name).is_some(),
        FlatpakMode::Yes => Command::new("flatpak-spawn")
            .args(["--host", "sh", "-c", &format!("command -v {name}")])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success()),
    }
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

fn spawn_detached(argv: Vec<String>, mode: FlatpakMode) -> Result<(), EngineError> {
    let argv = on_host(mode, argv);
    let (program, args) = argv
        .split_first()
        .ok_or_else(|| EngineError::Launch("nothing to launch".into()))?;
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| EngineError::Launch(format!("could not start {program}: {e}")))?;
    // Reap it when it ends, so it never lingers as a zombie.
    std::thread::spawn(move || {
        if let Err(e) = child.wait() {
            eprintln!("waiting for the launched program failed: {e}");
        }
    });
    Ok(())
}

/// The command a host terminal runs to enter a grove: this program's
/// `enter` subcommand (through `flatpak run` inside a sandbox).
fn enter_argv(grove: &str, mode: FlatpakMode) -> Vec<String> {
    match mode {
        FlatpakMode::Yes => vec![
            "flatpak".into(),
            "run".into(),
            "--command=groves".into(),
            "dev.alderlinux.Groves".into(),
            "enter".into(),
            grove.into(),
        ],
        FlatpakMode::No => {
            let exe = std::env::current_exe()
                .ok()
                .and_then(|p| p.to_str().map(str::to_owned))
                .unwrap_or_else(|| "groves".to_owned());
            vec![exe, "enter".into(), grove.into()]
        }
    }
}

/// Open a terminal on the host that is inside the grove: Ghostty if present,
/// otherwise `xdg-terminal-exec`, otherwise the first known terminal.
///
/// # Errors
///
/// [`EngineError::NoTerminal`] when no terminal is installed (the app then
/// uses its built-in one), [`EngineError::Launch`] when it cannot start.
pub fn open_terminal(grove: &str, mode: FlatpakMode) -> Result<String, EngineError> {
    let argv = enter_argv(grove, mode);
    let cmd = terminal_command(&|n| host_has(mode, n), &argv).ok_or(EngineError::NoTerminal)?;
    let name = cmd.first().cloned().unwrap_or_default();
    spawn_detached(cmd, mode)?;
    Ok(name)
}

/// Open VS Code attached to the grove, best effort.
///
/// # Errors
///
/// [`EngineError::Launch`] when neither the `code` command nor a way to open
/// a `vscode://` link (`xdg-open`) is available, or it cannot start.
pub fn open_vscode(grove: &str, folder: &str, mode: FlatpakMode) -> Result<(), EngineError> {
    if host_has(mode, "code") {
        let uri = vscode_folder_uri(grove, folder);
        return spawn_detached(vec!["code".into(), "--folder-uri".into(), uri], mode);
    }
    // A Flatpak or Snap VS Code has no `code` on the path but handles the link.
    if host_has(mode, "xdg-open") {
        return spawn_detached(vec!["xdg-open".into(), vscode_link(grove, folder)], mode);
    }
    Err(EngineError::Launch(
        "VS Code was not found: there is no `code` command and nothing to open a vscode:// link"
            .into(),
    ))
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
pub fn diagnose(error: &EngineError) -> groves_core::diagnosis::Diagnosis {
    use groves_core::diagnosis::{classify, has_subid_range, Distro, Facts, Failure};
    let failure = match error {
        EngineError::Podman(groves_podman::Error::NoSocket(_)) => Failure::NoSocket,
        EngineError::Podman(groves_podman::Error::TooOld { found, needed }) => Failure::TooOld {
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

    #[test]
    fn native_enter_runs_this_program_not_flatpak() {
        let argv = enter_argv("rust", FlatpakMode::No);
        assert_eq!(argv.len(), 3);
        assert!(!argv.iter().any(|a| a == "flatpak"));
        assert_eq!(&argv[1..], &v(&["enter", "rust"])[..]);
    }

    #[test]
    fn sandbox_enter_goes_through_flatpak_run() {
        assert_eq!(
            enter_argv("rust", FlatpakMode::Yes),
            v(&[
                "flatpak",
                "run",
                "--command=groves",
                "dev.alderlinux.Groves",
                "enter",
                "rust"
            ])
        );
    }

    #[test]
    fn native_host_has_looks_at_the_path_only() {
        assert!(host_has(FlatpakMode::No, "sh"));
        assert!(!host_has(FlatpakMode::No, "groves-no-such-program"));
    }
}
