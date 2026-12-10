use crate::error::EngineError;
use crate::host::FlatpakMode;
use groves_core::launch::{terminal_command, vscode_folder_uri};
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

fn spawn_detached(mut argv: Vec<String>, mode: FlatpakMode) -> Result<(), EngineError> {
    if mode == FlatpakMode::Yes {
        let mut host = vec!["flatpak-spawn".to_owned(), "--host".to_owned()];
        host.append(&mut argv);
        argv = host;
    }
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
/// [`EngineError::Launch`] when no terminal is installed or it cannot start.
pub fn open_terminal(grove: &str, mode: FlatpakMode) -> Result<String, EngineError> {
    let argv = enter_argv(grove, mode);
    let cmd = terminal_command(&|n| host_has(mode, n), &argv).ok_or_else(|| {
        EngineError::Launch(
            "no terminal was found: install Ghostty, or a terminal such as GNOME Console or Konsole".into(),
        )
    })?;
    let name = cmd.first().cloned().unwrap_or_default();
    spawn_detached(cmd, mode)?;
    Ok(name)
}

/// Open VS Code attached to the grove, best effort.
///
/// # Errors
///
/// [`EngineError::Launch`] when `code` is not installed or cannot start.
pub fn open_vscode(grove: &str, folder: &str, mode: FlatpakMode) -> Result<(), EngineError> {
    if !host_has(mode, "code") {
        return Err(EngineError::Launch(
            "VS Code (the `code` command) was not found on this computer".into(),
        ));
    }
    let uri = vscode_folder_uri(grove, folder);
    spawn_detached(vec!["code".into(), "--folder-uri".into(), uri], mode)
}

/// The `podman exec` command line that `groves enter` runs: an interactive
/// login shell as the user, in `workdir`.
#[must_use]
pub fn exec_shell_argv(grove: &str, user: &str, home: &str, workdir: &str) -> Vec<String> {
    let mut v: Vec<String> = [
        "podman",
        "exec",
        "--interactive",
        "--tty",
        "--user",
        user,
        "--workdir",
        workdir,
        "--env",
        &format!("HOME={home}"),
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    for key in ["TERM", "COLORTERM", "LANG", "WAYLAND_DISPLAY", "DISPLAY"] {
        if let Ok(val) = std::env::var(key) {
            v.push("--env".into());
            v.push(format!("{key}={val}"));
        }
    }
    v.push(grove.to_owned());
    v.extend(
        [
            "sh",
            "-c",
            "exec \"$(getent passwd \"$(id -un)\" | cut -d: -f7)\" -l",
        ]
        .iter()
        .map(|s| (*s).to_owned()),
    );
    v
}
