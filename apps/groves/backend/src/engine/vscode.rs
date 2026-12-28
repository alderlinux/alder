//! What "Open in VS Code" needs before it can attach to a grove (#308, #1520).
//!
//! VS Code reaches a container through Microsoft's Dev Containers extension, and that extension
//! runs `docker`. Alder installs VS Code natively in `~/.local/share/vscode` and ships
//! `podman-docker` (`/usr/bin/docker`), so native VS Code reaches Podman directly with no shim.
//! If a user is still on a manually installed Flatpak build (`com.visualstudio.code`) with no
//! native install present, Groves also gives its sandbox a `docker` helper that hands every call
//! to the host's Podman. After the first-time consent, opening is silent.
//!
//! The reading is plain files (no process starts to ask): the extension is in VS Code's
//! `extensions.json`, the shim is a file in Groves' data directory and the Flatpak override is the
//! keyfile Flatpak keeps. Nothing of the user's `settings.json` is read or written.

use std::path::{Path, PathBuf};

use crate::engine::error::EngineError;
use crate::engine::paths::Paths;

/// The extension that attaches VS Code to a container.
pub const EXTENSION: &str = "ms-vscode-remote.remote-containers";

/// The Flatpak VS Code Alder ships.
pub const FLATPAK_ID: &str = "com.visualstudio.code";

/// What the shim runs: the host's Podman, which takes the same arguments Docker does.
const SHIM: &str = "#!/bin/sh\n# Written by Groves (#308): lets VS Code's Dev Containers extension use Podman.\nexec flatpak-spawn --host podman \"$@\"\n";

/// The PATH of a Flatpak app that has none of its own.
const SANDBOX_PATH: &str = "/app/bin:/usr/bin";

/// What is still to do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Need {
    /// The extension is not installed.
    pub extension: bool,
    /// The sandbox has no `docker` yet.
    pub shim: bool,
}

impl Need {
    /// Nothing to do: Open in VS Code can go ahead.
    #[must_use]
    pub const fn is_none(self) -> bool {
        !self.extension && !self.shim
    }
}

/// Reads and prepares the VS Code on this machine.
#[derive(Clone, Debug)]
pub struct Setup {
    home: PathBuf,
    shim_dir: PathBuf,
    consent: PathBuf,
    flatpak: bool,
}

impl Setup {
    /// `flatpak` is whether VS Code here is the Flatpak (`flatpak info` succeeds).
    #[must_use]
    pub fn new(paths: &Paths, flatpak: bool) -> Self {
        Self {
            home: paths.home.clone(),
            shim_dir: paths.data_dir.join("bin"),
            consent: paths.config_dir.join("vscode-setup"),
            flatpak,
        }
    }

    /// For the VS Code on this machine: prefers Alder's native user-space install under
    /// `~/.local/share/vscode` over an older Flatpak, and falls back to Flatpak only when no
    /// native install is present and `flatpak info com.visualstudio.code` succeeds.
    #[must_use]
    pub fn detect(paths: &Paths) -> Self {
        let flatpak = detect_flatpak(paths, || {
            std::process::Command::new("flatpak")
                .args(["info", FLATPAK_ID])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
        });
        Self::new(paths, flatpak)
    }

    /// Record the user's agreement and do what is missing, running the real commands.
    ///
    /// # Errors
    ///
    /// [`EngineError::Launch`] with what failed.
    pub fn set_up(&self) -> Result<(), EngineError> {
        self.record_consent()?;
        self.apply(self.missing(), &mut |argv| {
            let (program, args) = argv.split_first().ok_or("nothing to run")?;
            let out = std::process::Command::new(program)
                .args(args)
                .output()
                .map_err(|e| e.to_string())?;
            if out.status.success() {
                Ok(())
            } else {
                Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
            }
        })
    }

    /// What is missing, from the files.
    #[must_use]
    pub fn missing(&self) -> Need {
        let installed = self
            .extension_lists()
            .iter()
            .filter_map(|p| std::fs::read_to_string(p).ok())
            .any(|text| lists_extension(&text));
        let shim_ready = self.shim_dir.join("docker").is_file()
            && std::fs::read_to_string(self.override_file())
                .is_ok_and(|text| path_includes(&text, &self.shim_dir));
        Need {
            extension: !installed,
            shim: self.flatpak && !shim_ready,
        }
    }

    /// Whether the user has agreed to this setup.
    #[must_use]
    pub fn consented(&self) -> bool {
        self.consent.is_file()
    }

    /// Remember the user's agreement, so a later repair (the extension was removed) is silent.
    ///
    /// # Errors
    ///
    /// [`EngineError::Launch`] when the file cannot be written.
    pub fn record_consent(&self) -> Result<(), EngineError> {
        if let Some(dir) = self.consent.parent() {
            std::fs::create_dir_all(dir).map_err(io)?;
        }
        std::fs::write(
            &self.consent,
            "Open in VS Code was set up with the user's consent.\n",
        )
        .map_err(io)
    }

    /// Do what `need` says. `run` starts a command and waits; it is given the whole argv.
    ///
    /// # Errors
    ///
    /// [`EngineError::Launch`] with what failed: the install (often no network) or the files.
    pub fn apply(
        &self,
        need: Need,
        run: &mut dyn FnMut(&[String]) -> Result<(), String>,
    ) -> Result<(), EngineError> {
        if need.shim {
            std::fs::create_dir_all(&self.shim_dir).map_err(io)?;
            let docker = self.shim_dir.join("docker");
            std::fs::write(&docker, SHIM).map_err(io)?;
            make_executable(&docker)?;
            let existing = std::fs::read_to_string(self.override_file()).unwrap_or_default();
            let path = path_value(&existing, &self.shim_dir);
            run(&[
                "flatpak".into(),
                "override".into(),
                "--user".into(),
                format!("--env=PATH={path}"),
                FLATPAK_ID.into(),
            ])
            .map_err(EngineError::Launch)?;
        }
        if need.extension {
            run(&[
                "code".into(),
                "--install-extension".into(),
                EXTENSION.into(),
            ])
            .map_err(|e| EngineError::Launch(format!("Could not install the extension: {e}")))?;
        }
        Ok(())
    }

    fn override_file(&self) -> PathBuf {
        self.home
            .join(".local/share/flatpak/overrides")
            .join(FLATPAK_ID)
    }

    /// Where the extension list of the active VS Code install lives.
    fn extension_lists(&self) -> Vec<PathBuf> {
        let native = self.home.join(".vscode/extensions/extensions.json");
        if self.flatpak {
            vec![
                self.home
                    .join(".var/app")
                    .join(FLATPAK_ID)
                    .join("data/vscode/extensions/extensions.json"),
                native,
            ]
        } else {
            vec![native]
        }
    }
}

/// Returns `true` only when no native user-space VS Code is installed and the Flatpak build is.
fn detect_flatpak(paths: &Paths, flatpak_installed: impl FnOnce() -> bool) -> bool {
    if has_native_install(paths) {
        return false;
    }
    flatpak_installed()
}

/// Whether Alder's native user-space VS Code binary is present under `$XDG_DATA_HOME/vscode`
/// or `~/.local/share/vscode`.
fn has_native_install(paths: &Paths) -> bool {
    let mut candidates = Vec::new();
    if let Some(data_home) = paths.host_data_dir.parent() {
        candidates.push(data_home.join("vscode/bin/code"));
    }
    candidates.push(paths.home.join(".local/share/vscode/bin/code"));
    candidates.into_iter().any(|p| is_executable_file(&p))
}

#[cfg(unix)]
fn is_executable_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && (m.permissions().mode() & 0o111 != 0))
}

#[cfg(not(unix))]
fn is_executable_file(path: &Path) -> bool {
    path.is_file()
}

fn io(e: std::io::Error) -> EngineError {
    EngineError::Launch(e.to_string())
}

#[cfg(unix)]
fn make_executable(path: &Path) -> Result<(), EngineError> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).map_err(io)
}

#[cfg(not(unix))]
fn make_executable(_: &Path) -> Result<(), EngineError> {
    Ok(())
}

/// Whether VS Code's `extensions.json` lists the Dev Containers extension.
fn lists_extension(extensions_json: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(extensions_json)
        .ok()
        .and_then(|v| {
            v.as_array().map(|all| {
                all.iter().any(|e| {
                    e.pointer("/identifier/id")
                        .and_then(serde_json::Value::as_str)
                        .is_some_and(|id| id.eq_ignore_ascii_case(EXTENSION))
                })
            })
        })
        .unwrap_or(false)
}

/// The `PATH=` value the override keyfile holds, if any.
fn override_path(keyfile: &str) -> Option<&str> {
    keyfile.lines().find_map(|l| l.trim().strip_prefix("PATH="))
}

/// Whether the override's PATH already starts with `dir`.
fn path_includes(keyfile: &str, dir: &Path) -> bool {
    override_path(keyfile).is_some_and(|p| p.split(':').any(|d| Path::new(d) == dir))
}

/// The PATH to set: `dir` first, then the override's own PATH, else the sandbox's default.
fn path_value(keyfile: &str, dir: &Path) -> String {
    let rest = override_path(keyfile)
        .filter(|p| !p.is_empty())
        .unwrap_or(SANDBOX_PATH);
    format!("{}:{rest}", dir.display())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_root() -> PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!("groves-vscode-{}-{n}", std::process::id()))
    }

    fn setup(flatpak: bool) -> (Setup, PathBuf) {
        let root = unique_root();
        let paths = Paths {
            data_dir: root.join("data"),
            host_data_dir: root.join("data"),
            config_dir: root.join("config"),
            home: root.join("home"),
        };
        (Setup::new(&paths, flatpak), root)
    }

    #[test]
    fn the_extension_is_found_in_the_list_whatever_the_case() {
        let json = r#"[{"identifier":{"id":"ms-vscode-remote.Remote-Containers"},"version":"1"}]"#;
        assert!(lists_extension(json));
        assert!(!lists_extension(
            r#"[{"identifier":{"id":"rust-lang.rust-analyzer"}}]"#
        ));
        assert!(!lists_extension("not json"));
    }

    #[test]
    fn the_path_puts_the_shim_first_and_keeps_the_users_own() {
        let dir = Path::new("/h/.local/share/groves/bin");
        assert_eq!(
            path_value("", dir),
            "/h/.local/share/groves/bin:/app/bin:/usr/bin"
        );
        let own = "[Environment]\nPATH=/opt/x:/usr/bin\n";
        assert_eq!(
            path_value(own, dir),
            "/h/.local/share/groves/bin:/opt/x:/usr/bin"
        );
        assert!(path_includes(
            "[Environment]\nPATH=/h/.local/share/groves/bin:/usr/bin\n",
            dir
        ));
        assert!(!path_includes(own, dir));
    }

    #[test]
    fn a_fresh_machine_needs_both_and_a_set_up_one_needs_nothing() {
        let (setup, root) = setup(true);
        assert_eq!(
            setup.missing(),
            Need {
                extension: true,
                shim: true
            }
        );
        assert!(!setup.consented());

        // Apply: the shim and the override are made by Groves, the install is the command's.
        let mut ran: Vec<Vec<String>> = Vec::new();
        setup
            .apply(setup.missing(), &mut |argv| {
                ran.push(argv.to_vec());
                Ok(())
            })
            .expect("apply");
        assert_eq!(ran.len(), 2);
        assert_eq!(ran[0][..3], ["flatpak", "override", "--user"]);
        assert!(ran[0][3].starts_with("--env=PATH="));
        assert_eq!(ran[1], ["code", "--install-extension", EXTENSION]);
        let shim = std::fs::read_to_string(setup.shim_dir.join("docker")).expect("shim");
        assert!(shim.contains("flatpak-spawn --host podman"));

        // What the commands would have done.
        let overrides = setup.override_file();
        std::fs::create_dir_all(overrides.parent().expect("parent")).expect("dir");
        std::fs::write(
            &overrides,
            format!(
                "[Environment]\nPATH={}:/app/bin:/usr/bin\n",
                setup.shim_dir.display()
            ),
        )
        .expect("override");
        let list = &setup.extension_lists()[0];
        std::fs::create_dir_all(list.parent().expect("parent")).expect("dir");
        std::fs::write(
            list,
            format!(r#"[{{"identifier":{{"id":"{EXTENSION}"}}}}]"#),
        )
        .expect("list");
        assert!(setup.missing().is_none());

        setup.record_consent().expect("consent");
        assert!(setup.consented());
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn a_vs_code_that_is_not_the_flatpak_needs_no_shim() {
        let (setup, _) = setup(false);
        assert_eq!(
            setup.missing(),
            Need {
                extension: true,
                shim: false
            }
        );
    }

    /// VS3 (`no_flatpak_shim_for_native`): when native `~/.local/share/vscode/bin/code` is
    /// present, it takes precedence over an older Flatpak, and `apply` emits no Flatpak override
    /// and writes no `docker` shim.
    #[test]
    fn vscode_no_flatpak_shim_for_native_prefers_native_over_flatpak() {
        let root = unique_root();
        let data_home = root.join("home/.local/share");
        let paths = Paths {
            data_dir: data_home.join("groves"),
            host_data_dir: data_home.join("groves"),
            config_dir: root.join("home/.config/groves"),
            home: root.join("home"),
        };

        // Without native binary, an installed Flatpak is detected.
        assert!(detect_flatpak(&paths, || true));
        assert!(!detect_flatpak(&paths, || false));

        // With native binary installed, native wins even if Flatpak is also installed.
        let native_code = data_home.join("vscode/bin/code");
        std::fs::create_dir_all(native_code.parent().expect("parent")).expect("mkdir");
        std::fs::write(&native_code, "#!/bin/sh\n").expect("write");
        make_executable(&native_code).expect("chmod");
        assert!(!detect_flatpak(&paths, || true));

        let setup = Setup::new(&paths, detect_flatpak(&paths, || true));
        let need = setup.missing();
        assert_eq!(
            need,
            Need {
                extension: true,
                shim: false
            }
        );

        let mut ran: Vec<Vec<String>> = Vec::new();
        setup
            .apply(need, &mut |argv| {
                ran.push(argv.to_vec());
                Ok(())
            })
            .expect("apply");
        assert_eq!(ran, vec![vec!["code", "--install-extension", EXTENSION]]);
        assert!(!setup.shim_dir.join("docker").exists());
        assert!(!setup.override_file().exists());

        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn a_failed_install_says_so() {
        let (setup, root) = setup(false);
        let err = setup
            .apply(
                Need {
                    extension: true,
                    shim: false,
                },
                &mut |_| Err("offline".into()),
            )
            .expect_err("fails");
        assert!(
            err.to_string()
                .contains("Could not install the extension: offline")
        );
        std::fs::remove_dir_all(root).ok();
    }
}
