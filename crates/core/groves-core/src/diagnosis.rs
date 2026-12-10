//! First-launch problems on a computer where Podman is not preset: what was
//! observed, which condition it is, and the exact fix for the distribution.

/// What went wrong when connecting, as the client saw it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The socket file does not exist.
    NoSocket,
    /// Podman answered but is older than supported.
    TooOld {
        /// The version found.
        found: String,
        /// The minimum, as `major.minor`.
        needed: String,
    },
    /// Anything else, with the text to show.
    Other(String),
}

/// The family of the distribution, from `/etc/os-release`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Distro {
    /// Debian, Ubuntu and relatives.
    Debian,
    /// Fedora, RHEL and relatives.
    Fedora,
    /// Arch and relatives.
    Arch,
    /// openSUSE.
    Suse,
    /// Anything else.
    Unknown,
}

impl Distro {
    /// Read `ID` and `ID_LIKE` from the text of `/etc/os-release`.
    #[must_use]
    pub fn from_os_release(text: &str) -> Self {
        let mut ids: Vec<String> = Vec::new();
        for line in text.lines() {
            for key in ["ID=", "ID_LIKE="] {
                if let Some(v) = line.strip_prefix(key) {
                    ids.extend(
                        v.trim_matches('"')
                            .split_whitespace()
                            .map(str::to_lowercase),
                    );
                }
            }
        }
        let has = |names: &[&str]| ids.iter().any(|i| names.contains(&i.as_str()));
        if has(&["debian", "ubuntu"]) {
            Self::Debian
        } else if has(&["fedora", "rhel", "centos"]) {
            Self::Fedora
        } else if has(&["arch"]) {
            Self::Arch
        } else if has(&["suse", "opensuse"]) {
            Self::Suse
        } else {
            Self::Unknown
        }
    }

    /// The command that installs or updates Podman.
    #[must_use]
    pub fn install_podman(self) -> &'static str {
        match self {
            Self::Debian => "sudo apt install podman",
            Self::Fedora => "sudo dnf install podman",
            Self::Arch => "sudo pacman -S podman",
            Self::Suse => "sudo zypper install podman",
            Self::Unknown => "install the podman package with your package manager",
        }
    }
}

/// What the computer looks like.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Facts {
    /// Why connecting failed.
    pub failure: Failure,
    /// `podman` is on the path (`None`: cannot tell, as inside a sandbox).
    pub podman_installed: Option<bool>,
    /// `docker` is on the path.
    pub docker_installed: bool,
    /// The user has subordinate ID ranges (`None`: cannot tell).
    pub subids: Option<bool>,
    /// The distribution.
    pub distro: Distro,
}

/// The condition, with what to tell the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Condition {
    /// Only Docker is installed.
    DockerOnly,
    /// Podman is not installed.
    NotInstalled,
    /// Podman is older than supported.
    TooOld,
    /// Podman is there and its socket is off.
    SocketOff,
    /// Rootless Podman has no subordinate ID ranges.
    MissingSubids,
    /// Something else.
    Other,
}

/// What the screen shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnosis {
    /// The condition.
    pub condition: Condition,
    /// One line naming it.
    pub title: String,
    /// What it means and what to do.
    pub text: String,
    /// The command that fixes it, when there is one to show.
    pub command: Option<String>,
}

/// The command that gives a user subordinate ID ranges.
pub const SUBID_COMMAND: &str =
    "sudo usermod --add-subuids 100000-165535 --add-subgids 100000-165535 $USER";

/// The command that turns the socket on.
pub const SOCKET_COMMAND: &str = "systemctl --user enable --now podman.socket";

/// Decide which condition the facts show.
#[must_use]
pub fn classify(f: &Facts) -> Diagnosis {
    let d = |condition, title: &str, text: String, command: Option<&str>| Diagnosis {
        condition,
        title: title.to_owned(),
        text,
        command: command.map(str::to_owned),
    };
    let missing_podman = f.podman_installed == Some(false);
    match &f.failure {
        Failure::NoSocket if missing_podman && f.docker_installed => d(
            Condition::DockerOnly,
            "Groves needs Podman",
            "Docker is installed, but Groves works with Podman only. Install Podman, then check again.".into(),
            Some(f.distro.install_podman()),
        ),
        Failure::NoSocket if missing_podman => d(
            Condition::NotInstalled,
            "Podman is not installed",
            "Groves keeps its groves in Podman. Install it, then check again.".into(),
            Some(f.distro.install_podman()),
        ),
        Failure::TooOld { found, needed } => d(
            Condition::TooOld,
            "Podman is too old",
            format!("Podman {found} is older than {needed}, the oldest Groves works with. Update it, then check again."),
            Some(f.distro.install_podman()),
        ),
        _ if f.subids == Some(false) => d(
            Condition::MissingSubids,
            "Podman cannot run without root yet",
            "Rootless Podman needs a range of user IDs set aside for you, and there is none. Run this once, then log out and in again.".into(),
            Some(SUBID_COMMAND),
        ),
        Failure::NoSocket => d(
            Condition::SocketOff,
            "Podman's socket is off",
            "Groves talks to Podman through your user's podman.socket. It is not running. Turning it on runs the command below.".into(),
            Some(SOCKET_COMMAND),
        ),
        Failure::Other(e) => d(Condition::Other, "Could not reach Podman", e.clone(), None),
    }
}

/// Whether `text` (`/etc/subuid` or `/etc/subgid`) gives `user` a range.
#[must_use]
pub fn has_subid_range(text: &str, user: &str, uid: u32) -> bool {
    let uid = uid.to_string();
    text.lines().any(|l| {
        let mut p = l.split(':');
        matches!((p.next(), p.next(), p.next()), (Some(who), Some(_), Some(count))
            if (who == user || who == uid) && count.trim().parse::<u64>().is_ok_and(|c| c > 0))
    })
}
