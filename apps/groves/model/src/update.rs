//! Updating a grove: the distribution's own upgrade, run inside it. The
//! commands and the parsing of their output are pure; running them is the
//! engine's job.

/// The package managers of the curated set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackageManager {
    /// Debian, Ubuntu.
    Apt,
    /// Fedora, RHEL family.
    Dnf,
    /// Arch.
    Pacman,
    /// openSUSE.
    Zypper,
    /// Alpine.
    Apk,
}

impl PackageManager {
    /// Probe order, with the binary each is recognised by.
    pub const ALL: [(Self, &'static str); 5] = [
        (Self::Apt, "apt-get"),
        (Self::Dnf, "dnf"),
        (Self::Pacman, "pacman"),
        (Self::Zypper, "zypper"),
        (Self::Apk, "apk"),
    ];

    /// The shell script that upgrades everything without questions (run as root).
    #[must_use]
    pub fn upgrade_script(self) -> &'static str {
        match self {
            Self::Apt => {
                "export DEBIAN_FRONTEND=noninteractive; apt-get update && apt-get -y upgrade"
            }
            Self::Dnf => "dnf -y upgrade --refresh",
            Self::Pacman => "pacman -Syu --noconfirm",
            Self::Zypper => "zypper --non-interactive refresh && zypper --non-interactive update",
            Self::Apk => "apk update && apk upgrade",
        }
    }

    /// A read-only script listing what can be upgraded (run as root).
    #[must_use]
    pub fn check_script(self) -> &'static str {
        match self {
            Self::Apt => {
                "apt-get update -qq >/dev/null 2>&1; apt-get -s -o Debug::NoLocking=1 upgrade"
            }
            Self::Dnf => "dnf -q check-update --refresh; true",
            Self::Pacman => "pacman -Sy >/dev/null 2>&1; pacman -Qu; true",
            Self::Zypper => {
                "zypper -q --non-interactive refresh >/dev/null 2>&1; zypper -q --non-interactive list-updates; true"
            }
            Self::Apk => "apk update >/dev/null 2>&1; apk version -l '<'",
        }
    }

    /// Count the upgradable packages in the output of [`Self::check_script`].
    #[must_use]
    pub fn count_available(self, output: &str) -> u32 {
        let n = match self {
            Self::Apt => output.lines().filter(|l| l.starts_with("Inst ")).count(),
            Self::Dnf => output
                .lines()
                .skip_while(|l| l.trim().is_empty())
                .take_while(|l| !l.trim().is_empty() && !l.starts_with("Obsoleting"))
                .filter(|l| l.split_whitespace().count() >= 3)
                .count(),
            Self::Pacman => output.lines().filter(|l| l.contains(" -> ")).count(),
            Self::Zypper => output.lines().filter(|l| l.starts_with("v |")).count(),
            Self::Apk => output.lines().filter(|l| l.contains(" < ")).count(),
        };
        u32::try_from(n).unwrap_or(u32::MAX)
    }

    /// Recognise the line of an upgrade's output that finishes one package.
    #[must_use]
    pub fn package_done(self, line: &str) -> Option<String> {
        let line = line.trim();
        let name = match self {
            Self::Apt => line.strip_prefix("Setting up ")?,
            Self::Dnf => line.strip_prefix("Upgrading")?.trim_start(),
            Self::Pacman => line.strip_prefix("upgrading ")?,
            Self::Zypper => line.split_once(") Installing: ").map(|(_, r)| r)?,
            Self::Apk => line.split_once(") Upgrading ").map(|(_, r)| r)?,
        };
        let name = name.split([' ', ':', '.']).next().unwrap_or("");
        if name.is_empty() {
            None
        } else {
            Some(name.to_owned())
        }
    }
}

/// Progress text for the card: `("Updating 14 packages", "9 of 14: openssl")`.
#[must_use]
pub fn progress_text(total: Option<u32>, done: u32, current: &str) -> (String, String) {
    match total {
        Some(t) if t > 0 => (
            format!("Updating {t} packages"),
            if current.is_empty() {
                format!("{done} of {t}")
            } else {
                format!("{done} of {t}: {current}")
            },
        ),
        _ => ("Updating packages".to_owned(), current.to_owned()),
    }
}
