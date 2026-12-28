//! Exporting apps and commands to the host. What the files say is decided in
//! `groves_model::export`; this carries it out: reads the grove through the
//! exec stream, writes the host's desktop entries, icons and wrappers, and
//! only ever removes files Groves itself wrote.

use crate::engine::error::EngineError;
use crate::engine::host::FlatpakMode;
use crate::engine::ops::Engine;
use crate::podman::ExecSpec;
use groves_model::export::{
    App, Exported, LIST_SCRIPT, Runner, check_command, host_entry, host_file_name, host_icon_name,
    parse_exported, parse_listing, parse_wrapper, wrapper_script,
};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

const PREFIX: &str = "dev.alderlinux.groves.";

/// One exported thing found on the host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Export {
    /// A launcher entry.
    App(Exported),
    /// A command on the host's `PATH`.
    Command {
        /// The grove it runs in.
        grove: String,
        /// Its name.
        command: String,
    },
}

impl Export {
    /// The grove.
    #[must_use]
    pub fn grove(&self) -> &str {
        match self {
            Self::App(e) => &e.grove,
            Self::Command { grove, .. } => grove,
        }
    }
}

const FIND_ICON: &str = r#"icon="$1"
case "$icon" in /*) [ -f "$icon" ] && echo "$icon"; exit 0;; esac
for d in scalable 512x512 256x256 128x128 96x96 64x64 48x48 32x32; do
  for e in svg png; do p="/usr/share/icons/hicolor/$d/apps/$icon.$e"; [ -f "$p" ] && { echo "$p"; exit 0; }; done
done
for e in svg png; do p="/usr/share/pixmaps/$icon.$e"; [ -f "$p" ] && { echo "$p"; exit 0; }; done
exit 0"#;

impl Engine {
    /// The host's applications directory (where launcher entries go). In a
    /// sandbox that is the real `~/.local/share/applications`, reached through
    /// the `xdg-data/applications` permission.
    fn host_data_home(&self) -> PathBuf {
        if self.mode == FlatpakMode::Yes {
            return self.paths.home.join(".local/share");
        }
        // `data_dir` is `$XDG_DATA_HOME/groves`.
        self.paths
            .data_dir
            .parent()
            .map_or_else(|| self.paths.home.join(".local/share"), PathBuf::from)
    }

    fn host_bin(&self) -> PathBuf {
        self.paths.home.join(".local/bin")
    }

    fn runner(&self) -> Runner {
        match self.mode {
            FlatpakMode::Yes => Runner::Flatpak,
            FlatpakMode::No => Runner::Program(
                std::env::current_exe()
                    .ok()
                    .and_then(|p| p.to_str().map(str::to_owned))
                    .unwrap_or_else(|| "groves".to_owned()),
            ),
        }
    }

    fn run_in(
        &self,
        grove: &str,
        argv: Vec<String>,
    ) -> Result<crate::podman::ExecOutput, EngineError> {
        let spec = ExecSpec::new(argv);
        Ok(self.client.exec(grove, &spec, |_, _| {})?)
    }

    /// The graphical apps installed in a running grove, by name.
    ///
    /// # Errors
    ///
    /// Podman errors (including a grove that is not running).
    pub fn list_apps(&self, grove: &str) -> Result<Vec<App>, EngineError> {
        let out = self.run_in(grove, vec!["sh".into(), "-c".into(), LIST_SCRIPT.into()])?;
        Ok(parse_listing(&String::from_utf8_lossy(&out.stdout)))
    }

    /// Copy an app's icon to the host's icon theme; the name it has there, or
    /// `None` when the grove has no icon file for it.
    fn copy_icon(&self, grove: &str, icon: &str) -> Result<Option<String>, EngineError> {
        if icon.is_empty() {
            return Ok(None);
        }
        let found = self.run_in(
            grove,
            vec![
                "sh".into(),
                "-c".into(),
                FIND_ICON.into(),
                "sh".into(),
                icon.into(),
            ],
        )?;
        let path = String::from_utf8_lossy(&found.stdout).trim().to_owned();
        if path.is_empty() {
            return Ok(None);
        }
        let ext = path.rsplit('.').next().unwrap_or("png").to_owned();
        let size = path
            .split('/')
            .find(|p| p.chars().next().is_some_and(|c| c.is_ascii_digit()) && p.contains('x'))
            .map(str::to_owned);
        let dir = match (ext.as_str(), size) {
            ("svg", _) => "scalable".to_owned(),
            (_, Some(s)) => s,
            _ => "256x256".to_owned(),
        };
        let bytes = self.run_in(grove, vec!["cat".into(), path])?;
        if bytes.exit_code != 0 || bytes.stdout.is_empty() {
            return Ok(None);
        }
        let name = host_icon_name(grove, icon);
        let target = self
            .host_data_home()
            .join("icons/hicolor")
            .join(dir)
            .join("apps")
            .join(format!("{name}.{ext}"));
        write_file(&target, &bytes.stdout, 0o644)?;
        Ok(Some(name))
    }

    /// Export an app: a launcher entry on the host that runs it in the grove.
    ///
    /// # Errors
    ///
    /// Podman or filesystem errors.
    pub fn export_app(&self, grove: &str, app: &App) -> Result<(), EngineError> {
        let has_icon = self.copy_icon(grove, &app.icon)?.is_some();
        let text = host_entry(grove, app, &self.runner(), has_icon);
        let path = self
            .host_data_home()
            .join("applications")
            .join(host_file_name(grove, &app.id));
        write_file(&path, text.as_bytes(), 0o644)
    }

    /// Export a command: `~/.local/bin/<name>` runs it in the grove. Refuses a
    /// name that is not a plain file name, a command the grove does not have,
    /// and a file that is there and not Groves' own.
    ///
    /// # Errors
    ///
    /// [`EngineError::Launch`] with the reason, or Podman or filesystem errors.
    pub fn export_command(&self, grove: &str, command: &str) -> Result<(), EngineError> {
        check_command(command).map_err(|e| {
            EngineError::Launch(format!("{command:?} is not a command name ({e:?})"))
        })?;
        let probe = self.run_in(
            grove,
            vec![
                "sh".into(),
                "-c".into(),
                "command -v \"$1\" >/dev/null 2>&1".into(),
                "sh".into(),
                command.into(),
            ],
        )?;
        if probe.exit_code != 0 {
            return Err(EngineError::Launch(format!(
                "{grove} has no command called {command}"
            )));
        }
        let path = self.host_bin().join(command);
        if let Ok(existing) = std::fs::read_to_string(&path) {
            if parse_wrapper(&existing).is_none() {
                return Err(EngineError::Launch(format!(
                    "{} already exists and was not made by Groves",
                    path.display()
                )));
            }
        } else if path.exists() {
            return Err(EngineError::Launch(format!(
                "{} already exists and was not made by Groves",
                path.display()
            )));
        }
        write_file(
            &path,
            wrapper_script(grove, command, &self.runner()).as_bytes(),
            0o755,
        )
    }

    /// Everything Groves exported, from the files it wrote.
    #[must_use]
    pub fn list_exports(&self) -> Vec<Export> {
        let mut out = Vec::new();
        let apps = self.host_data_home().join("applications");
        if let Ok(rd) = std::fs::read_dir(&apps) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if !name.starts_with(PREFIX) || !name.ends_with(".desktop") {
                    continue;
                }
                if let Some(x) = std::fs::read_to_string(e.path())
                    .ok()
                    .and_then(|t| parse_exported(&t))
                {
                    out.push(Export::App(x));
                }
            }
        }
        if let Ok(rd) = std::fs::read_dir(self.host_bin()) {
            for e in rd.flatten() {
                // A wrapper is a few lines; anything bigger is not ours to read.
                if e.metadata().map_or(true, |m| m.len() > 4096) {
                    continue;
                }
                if let Some((grove, command)) = std::fs::read_to_string(e.path())
                    .ok()
                    .and_then(|t| parse_wrapper(&t))
                {
                    out.push(Export::Command { grove, command });
                }
            }
        }
        out.sort_by(|a, b| {
            let key = |x: &Export| match x {
                Export::App(e) => (0, e.name.to_lowercase()),
                Export::Command { command, .. } => (1, command.clone()),
            };
            key(a).cmp(&key(b))
        });
        out
    }

    /// Stop exporting one thing. Only a file Groves wrote is removed.
    ///
    /// # Errors
    ///
    /// Filesystem errors.
    pub fn unexport(&self, item: &Export) -> Result<(), EngineError> {
        match item {
            Export::App(e) => {
                let path = self
                    .host_data_home()
                    .join("applications")
                    .join(host_file_name(&e.grove, &e.app_id));
                remove_if_ours(&path, |t| parse_exported(t).is_some())?;
                self.remove_icons(&e.grove, &e.icon);
                Ok(())
            }
            Export::Command { command, .. } => {
                check_command(command).map_err(|e| EngineError::Launch(format!("{e:?}")))?;
                remove_if_ours(&self.host_bin().join(command), |t| {
                    parse_wrapper(t).is_some()
                })
            }
        }
    }

    /// Remove every export of a grove (it is being deleted).
    pub fn unexport_all(&self, grove: &str) {
        for item in self.list_exports() {
            if item.grove() == grove
                && let Err(e) = self.unexport(&item)
            {
                tracing::warn!("could not remove an export of {grove}: {e}");
            }
        }
    }

    fn remove_icons(&self, grove: &str, icon_name: &str) {
        if !icon_name.starts_with(&format!("{PREFIX}{grove}.")) {
            return;
        }
        let base = self.host_data_home().join("icons/hicolor");
        let Ok(sizes) = std::fs::read_dir(&base) else {
            return;
        };
        for size in sizes.flatten() {
            for ext in ["svg", "png"] {
                let p = size.path().join("apps").join(format!("{icon_name}.{ext}"));
                if p.is_file()
                    && let Err(e) = std::fs::remove_file(&p)
                {
                    tracing::warn!("could not remove {}: {e}", p.display());
                }
            }
        }
    }
}

fn write_file(path: &std::path::Path, bytes: &[u8], mode: u32) -> Result<(), EngineError> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| EngineError::io(format!("creating {}", dir.display()), e))?;
    }
    let tmp = path.with_extension("groves-new");
    std::fs::write(&tmp, bytes)
        .map_err(|e| EngineError::io(format!("writing {}", tmp.display()), e))?;
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(mode))
        .map_err(|e| EngineError::io(format!("setting permissions on {}", tmp.display()), e))?;
    std::fs::rename(&tmp, path)
        .map_err(|e| EngineError::io(format!("installing {}", path.display()), e))
}

fn remove_if_ours(path: &std::path::Path, ours: impl Fn(&str) -> bool) -> Result<(), EngineError> {
    match std::fs::read_to_string(path) {
        Ok(text) if ours(&text) => std::fs::remove_file(path)
            .map_err(|e| EngineError::io(format!("removing {}", path.display()), e)),
        Ok(_) => Err(EngineError::Launch(format!(
            "{} was not made by Groves, so it is left alone",
            path.display()
        ))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(EngineError::io(format!("reading {}", path.display()), e)),
    }
}
