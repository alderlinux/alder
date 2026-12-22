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
        "list", "show", "doctor", "enter", "run", "default", "--grove",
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
    ] {
        let out = groves(&args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        let words = String::from_utf8_lossy(&out.stderr);
        assert!(words.starts_with("usage:"), "{args:?}: {words}");
        assert!(!words.contains('\u{1b}'), "{args:?}");
    }
}
