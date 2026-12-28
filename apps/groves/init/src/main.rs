//! Static Rust PID 1 container init for curated Alder groves (RFC 2026-12-27).
//!
//! Runs inside a rootless Podman container as `/usr/bin/entrypoint`, executing
//! five deterministic phases with direct Linux syscalls and zero network I/O:
//! 1. PTY & mount propagation (`/dev/pts`, `/dev/ptmx`, `/` `MS_SHARED | MS_REC`).
//! 2. Host mounts & runtime sockets (preserving kernel-locked mount flags).
//! 3. First-start user, group, shadow, `sudo`/`doas`, PAM, Kerberos, and `/etc/skel`.
//! 4. `/run/.toolboxenv`, `/etc/profile.d/groves.sh`, and package-manager exclusions.
//! 5. Structured readiness signal (`container_setup_done`) and PID 1 event loop
//!    (`SIGTERM`/`SIGINT` clean exit 0, `SIGCHLD` child reaping, host config sync).

mod mounts;
mod pid1;
mod user;

use groves_core::init::{SETUP_COMPLETE_MARKER, format_phase_line};
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

/// Parsed CLI options passed by `groves-core::spec::container_spec_with_init`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Config {
    pub(crate) user_name: String,
    pub(crate) uid: u32,
    pub(crate) gid: u32,
    pub(crate) home: String,
    pub(crate) shell: Option<String>,
    pub(crate) own_home: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum ParseOutcome {
    Run(Config),
    ShowVersion,
    ShowHelp,
    Error(String),
}

pub(crate) fn emit_stdout(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

pub(crate) fn emit_warn(msg: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "groves-init: warn: {msg}");
    let _ = out.flush();
}

pub(crate) fn emit_err(msg: &str) {
    let mut err = std::io::stderr().lock();
    let _ = writeln!(err, "groves-init: error: {msg}");
    let _ = err.flush();
}

fn parse_args<I>(args: I) -> ParseOutcome
where
    I: IntoIterator<Item = String>,
{
    let mut iter = args.into_iter();
    let mut user_name: Option<String> = None;
    let mut uid: Option<u32> = None;
    let mut gid: Option<u32> = None;
    let mut home: Option<String> = None;
    let mut shell: Option<String> = None;
    let mut own_home = false;

    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-h" | "--help" => return ParseOutcome::ShowHelp,
            "-V" | "--version" => return ParseOutcome::ShowVersion,
            "--name" | "-n" => {
                let Some(val) = iter.next() else {
                    return ParseOutcome::Error("missing value for --name".into());
                };
                user_name = Some(val);
            }
            "--uid" | "--user" | "-u" => {
                let Some(val) = iter.next() else {
                    return ParseOutcome::Error("missing value for --uid".into());
                };
                match val.parse::<u32>() {
                    Ok(parsed) => uid = Some(parsed),
                    Err(_) => return ParseOutcome::Error(format!("invalid --uid: {val}")),
                }
            }
            "--gid" | "--group" | "-g" => {
                let Some(val) = iter.next() else {
                    return ParseOutcome::Error("missing value for --gid".into());
                };
                match val.parse::<u32>() {
                    Ok(parsed) => gid = Some(parsed),
                    Err(_) => return ParseOutcome::Error(format!("invalid --gid: {val}")),
                }
            }
            "--home" | "-d" => {
                let Some(val) = iter.next() else {
                    return ParseOutcome::Error("missing value for --home".into());
                };
                home = Some(val);
            }
            "--shell" => {
                let Some(val) = iter.next() else {
                    return ParseOutcome::Error("missing value for --shell".into());
                };
                if !val.is_empty() {
                    shell = Some(val);
                }
            }
            "--own-home" => own_home = true,
            "--" => break,
            other => return ParseOutcome::Error(format!("unknown argument: {other}")),
        }
    }

    let Some(user_name) = user_name.filter(|s| !s.is_empty()) else {
        return ParseOutcome::Error("missing required --name".into());
    };
    let Some(uid) = uid else {
        return ParseOutcome::Error("missing required --uid".into());
    };
    let Some(gid) = gid else {
        return ParseOutcome::Error("missing required --gid".into());
    };
    let Some(home) = home.filter(|s| !s.is_empty()) else {
        return ParseOutcome::Error("missing required --home".into());
    };

    ParseOutcome::Run(Config {
        user_name,
        uid,
        gid,
        home,
        shell,
        own_home,
    })
}

fn inside_container() -> bool {
    Path::new("/run/.containerenv").exists()
        || Path::new("/.dockerenv").exists()
        || std::env::var_os("container").is_some_and(|v| !v.is_empty())
}

fn main() -> ExitCode {
    let config = match parse_args(std::env::args().skip(1)) {
        ParseOutcome::ShowVersion => {
            emit_stdout(&format!("groves-init {}", env!("CARGO_PKG_VERSION")));
            return ExitCode::SUCCESS;
        }
        ParseOutcome::ShowHelp => {
            emit_stdout(
                "usage: groves-init --name USER --uid UID --gid GID --home DIR [--shell SHELL] [--own-home]",
            );
            return ExitCode::SUCCESS;
        }
        ParseOutcome::Error(msg) => {
            emit_err(&msg);
            return ExitCode::from(2);
        }
        ParseOutcome::Run(cfg) => cfg,
    };

    if !inside_container() {
        emit_err("groves-init must only run inside a container");
        return ExitCode::from(126);
    }

    let root = Path::new("/");

    // Phase 1: PTY & mount propagation (every start).
    emit_stdout(&format_phase_line("pty"));
    if let Err(err) = mounts::setup_pty_and_propagation(root) {
        emit_warn(&format!("pty/propagation setup: {err}"));
    }

    // Phase 2: Host mounts & runtime sockets (every start).
    emit_stdout(&format_phase_line("mounts"));
    mounts::setup_host_mounts(&config.user_name);
    mounts::setup_host_sockets();

    // Phase 3: User, group, shadow, sudo/doas, PAM, Kerberos, /etc/skel (first start).
    emit_stdout(&format_phase_line("user"));
    if let Err(err) = user::setup_user(root, &config) {
        emit_err(&format!("user setup failed: {err}"));
        return ExitCode::from(1);
    }

    // Phase 4: /run/.toolboxenv, /etc/profile.d/groves.sh, package-manager exclusions.
    emit_stdout(&format_phase_line("profile"));
    if let Err(err) = user::setup_profile_and_exclusions(root) {
        emit_warn(&format!("profile/exclusions setup: {err}"));
    }

    // Phase 5: Readiness signal and PID 1 event loop.
    emit_stdout(&format_phase_line("ready"));
    emit_stdout(SETUP_COMPLETE_MARKER);
    pid1::run_event_loop()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_arguments() {
        let args = [
            "--name",
            "alice",
            "--uid",
            "1000",
            "--gid",
            "1000",
            "--home",
            "/home/alice/Groves/work",
            "--shell",
            "bash",
            "--own-home",
        ]
        .into_iter()
        .map(str::to_owned);
        assert_eq!(
            parse_args(args),
            ParseOutcome::Run(Config {
                user_name: "alice".into(),
                uid: 1000,
                gid: 1000,
                home: "/home/alice/Groves/work".into(),
                shell: Some("bash".into()),
                own_home: true,
            })
        );
    }

    #[test]
    fn rejects_missing_required_arguments() {
        let args = ["--name", "alice"].into_iter().map(str::to_owned);
        assert!(matches!(parse_args(args), ParseOutcome::Error(_)));
    }
}
