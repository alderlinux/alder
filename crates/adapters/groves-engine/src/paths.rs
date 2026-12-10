use std::path::PathBuf;

/// Where Groves keeps things. Inside a Flatpak the XDG directories are the
/// sandbox's; `host_data_dir` is the same directory as the host sees it,
/// which is what Podman needs for bind mounts.
#[derive(Clone, Debug)]
pub struct Paths {
    /// `$XDG_DATA_HOME/groves`.
    pub data_dir: PathBuf,
    /// The same directory as Podman (on the host) sees it.
    pub host_data_dir: PathBuf,
    /// `$XDG_CONFIG_HOME/groves`.
    pub config_dir: PathBuf,
    /// `~`.
    pub home: PathBuf,
}

impl Paths {
    /// From the environment. `None` without a `HOME`.
    #[must_use]
    pub fn from_env() -> Option<Self> {
        let home = PathBuf::from(std::env::var_os("HOME")?);
        let data_home = std::env::var_os("XDG_DATA_HOME")
            .map_or_else(|| home.join(".local/share"), PathBuf::from);
        let config_home =
            std::env::var_os("XDG_CONFIG_HOME").map_or_else(|| home.join(".config"), PathBuf::from);
        let data_dir = data_home.join("groves");
        let host_data_dir = match std::env::var("FLATPAK_ID") {
            Ok(id) if !id.is_empty() => home.join(".var/app").join(id).join("data/groves"),
            _ => data_dir.clone(),
        };
        Some(Self {
            data_dir,
            host_data_dir,
            config_dir: config_home.join("groves"),
            home,
        })
    }

    /// The definition file.
    #[must_use]
    pub fn definitions(&self) -> PathBuf {
        self.config_dir.join("groves.json")
    }

    /// The file naming the default grove.
    #[must_use]
    pub fn default_grove(&self) -> PathBuf {
        self.config_dir.join("default-grove")
    }

    /// A grove's history log. The id is a hex string (validated at the edge),
    /// so it cannot name a path outside the directory.
    #[must_use]
    pub fn history(&self, id: &str) -> PathBuf {
        self.config_dir.join("history").join(format!("{id}.jsonl"))
    }

    /// A grove's own home.
    #[must_use]
    pub fn grove_home(&self, name: &str) -> PathBuf {
        self.home.join("Groves").join(name)
    }
}
