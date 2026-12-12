//! `groves run` and `groves enter` against a real grove. Needs rootless Podman
//! and network: `cargo test -p groves --test cli -- --ignored`.

use groves_core::definition::{Definition, Options};
use groves_engine::{Engine, Paths};
use groves_kernel::{GroveId, GroveName, ImageRef};
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;

#[test]
#[ignore = "needs a running rootless Podman and network"]
fn run_and_enter_work_without_a_podman_program() {
    let root = std::env::temp_dir().join(format!("groves-test-cli-{}", std::process::id()));
    let home = root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let paths = Paths {
        data_dir: root.join("data/groves"),
        host_data_dir: root.join("data/groves"),
        config_dir: root.join("config/groves"),
        home: home.clone(),
    };
    let engine = Engine::connect(paths, None).expect("connect");
    let name = format!("groves-test-cli-{}", std::process::id());
    let def = Definition {
        id: GroveId::parse("c11c11c11c11c11c11c11c11c11c11c1").unwrap(),
        name: GroveName::parse(&name).unwrap(),
        image: ImageRef::parse("docker.io/library/alpine:3.21").unwrap(),
        options: Options::default(),
        adopted: false,
    };
    engine
        .create(&def, &AtomicBool::new(false), &mut |_, _| {})
        .expect("create");
    let result = std::panic::catch_unwind(|| {
        let bin = env!("CARGO_BIN_EXE_groves");
        // The empty PATH proves no `podman` program is needed.
        let base = |c: &mut Command| {
            c.env("HOME", &home)
                .env("PATH", "")
                .env("TERM", "xterm")
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
        };
        let mut c = Command::new(bin);
        c.args([
            "run",
            &name,
            "--",
            "sh",
            "-c",
            "echo out; echo err >&2; exit 3",
        ]);
        base(&mut c);
        let out = c.output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout), "out\n");
        assert_eq!(String::from_utf8_lossy(&out.stderr), "err\n");
        assert_eq!(out.status.code(), Some(3));

        // `enter` with stdin that is not a terminal still reaches a shell.
        let mut c = Command::new(bin);
        c.args(["enter", &name]);
        base(&mut c);
        c.stdin(Stdio::piped());
        let mut child = c.spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_secs(3));
        child
            .stdin
            .take()
            .unwrap()
            .write_all(b"echo in-$((1+1)); exit 5\n")
            .unwrap();
        let out = child.wait_with_output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.contains("in-2"), "{text:?}");
        assert_eq!(out.status.code(), Some(5), "{text:?}");
    });
    let _ = engine.remove(&name);
    let _ = std::fs::remove_dir_all(&root);
    result.unwrap();
}
