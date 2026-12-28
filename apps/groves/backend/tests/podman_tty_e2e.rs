//! The interactive exec against a real rootless Podman (alpine, no Distrobox).
//! `cargo test -p groves-podman --test tty_e2e -- --ignored`

use groves_backend::podman::{Client, ExecSpec};
use std::io::{Read, Write};

#[test]
#[ignore = "needs a running rootless Podman and network"]
fn a_terminal_session_carries_input_output_size_and_exit_code() {
    let name = format!("groves-test-tty-{}", std::process::id());
    let image = "docker.io/library/alpine:3.21";
    let podman = |args: &[&str]| {
        std::process::Command::new("podman")
            .args(args)
            .output()
            .expect("podman")
    };
    assert!(
        podman(&["run", "-d", "--name", &name, image, "sleep", "300"])
            .status
            .success()
    );
    let result = std::panic::catch_unwind(|| {
        let client = Client::connect(&Client::default_socket().unwrap()).unwrap();
        let mut spec = ExecSpec::new(vec!["sh".into()]);
        spec.env.push("TERM=xterm-256color".into());
        let session = client.exec_tty(&name, &spec, 100, 31).unwrap();
        let mut input = session.writer().unwrap();
        input
            .write_all(b"echo answer=$((6*7)); stty size; exit 7\n")
            .unwrap();
        let mut output = Vec::new();
        session.reader().unwrap().read_to_end(&mut output).unwrap();
        let text = String::from_utf8_lossy(&output).into_owned();
        assert!(text.contains("answer=42"), "{text:?}");
        assert!(text.contains("31 100"), "{text:?}");
        assert_eq!(session.exit_code().unwrap(), 7);
    });
    podman(&["rm", "-f", &name]);
    result.unwrap();
}
