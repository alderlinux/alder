//! Alder's shell profile inside a grove (Alder issue 282).
//!
//! On Alder the host ships `/etc/profile.d/zz-alder-prompt.sh`: the prompt
//! `[user@<where> dir]$`, the terminal title and the shell-integration marks.
//! Every grove mounts the host's root at `/run/host`, so a grove only needs a
//! symbolic link to that file in its own `/etc/profile.d`: nothing is copied,
//! a host update reaches every grove, and the snippet reads the grove's name
//! from `CONTAINER_ID`, which the specification already sets.
//!
//! The link is made as root when a grove is started. A box Groves adopted is
//! never changed, so it never gets one; a host without the file (any other
//! distribution) gets nothing.

/// The profile on the host, as a grove sees it.
pub const HOST_PROFILE: &str = "/run/host/etc/profile.d/zz-alder-prompt.sh";
/// Where the link goes inside the grove.
pub const GROVE_PROFILE: &str = "/etc/profile.d/zz-alder-prompt.sh";

/// Links `$1` (the host's file) at `$2`, only when the host has it, the grove
/// has a `profile.d`, and `$2` does not exist yet (our own link, or a file the
/// grove's image or user put there, is left alone). Safe to repeat.
pub const SEED_SCRIPT: &str = r#"set -eu
src=$1 dst=$2
[ -r "$src" ] || exit 0
[ -d "$(dirname "$dst")" ] || exit 0
[ -e "$dst" ] || [ -L "$dst" ] && exit 0
ln -s "$src" "$dst"
"#;

/// The command that seeds the profile: `sh -c SEED_SCRIPT sh SRC DST`.
#[must_use]
pub fn seed_command() -> Vec<String> {
    seed_command_for(HOST_PROFILE, GROVE_PROFILE)
}

/// As [`seed_command`], with the two paths given (for tests).
#[must_use]
pub fn seed_command_for(src: &str, dst: &str) -> Vec<String> {
    vec![
        "sh".into(),
        "-c".into(),
        SEED_SCRIPT.into(),
        "sh".into(),
        src.into(),
        dst.into(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_arguments_not_part_of_the_script() {
        let c = seed_command();
        assert_eq!(c.get(2).map(String::as_str), Some(SEED_SCRIPT));
        assert!(!SEED_SCRIPT.contains("/run/host"));
        assert_eq!(c.get(4).map(String::as_str), Some(HOST_PROFILE));
        assert_eq!(c.get(5).map(String::as_str), Some(GROVE_PROFILE));
    }
}
