//! What a command line that needs no bus does: with no display and no bus at all, so anything
//! that reached for either would fail.

use std::process::{Command, Output, Stdio};

fn groves(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_groves"))
        .env_clear()
        .args(args)
        .stdin(Stdio::null())
        .output()
        .expect("groves")
}

#[test]
fn help_and_version_answer_offline_on_stdout() {
    for args in [["--help"], ["-h"], ["--version"]] {
        let out = groves(&args);
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        assert!(!out.stdout.is_empty() && out.stderr.is_empty(), "{args:?}");
    }
    let help = String::from_utf8_lossy(&groves(&["--help"]).stdout).into_owned();
    for verb in [
        "list",
        "show",
        "doctor",
        "enter",
        "run",
        "default",
        "--grove",
        "--new-grove",
        "--folder",
    ] {
        assert!(help.contains(verb), "{verb}");
    }
}

#[test]
fn a_mistake_is_a_usage_error_on_stderr_and_never_a_window() {
    for args in [
        vec!["lsit"],
        vec!["--verbose"],
        vec!["--grove", "../x"],
        vec!["--json", "run", "work", "--", "true"],
        vec!["show", "\u{1b}[31m"],
        vec!["--new-grove"],
        vec!["--new-grove", "debian"],
        vec!["--new-grove", "/bin/sh"],
        vec!["--new-grove", "fedora", "--name", "../bad"],
        vec!["--name", "work"],
        vec!["enter", "work", "--folder"],
    ] {
        let out = groves(&args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        let words = String::from_utf8_lossy(&out.stderr);
        assert!(words.starts_with("usage:"), "{args:?}: {words}");
        assert!(!words.contains('\u{1b}'), "{args:?}");
    }
}

#[test]
fn invalid_explicit_enter_folder_is_refused_before_bus_or_container_start() {
    for folder in ["relative/dir", "/home/u/Groves/work/../other", ""] {
        let out = groves(&["enter", "work", "--folder", folder]);
        assert_eq!(out.status.code(), Some(5), "folder={folder:?}");
        assert!(out.stdout.is_empty(), "folder={folder:?}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains("refusing invalid folder"), "{folder:?}: {err}");
    }
}
