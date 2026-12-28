//! `groves run` and `groves enter` against a real grove, through the one service (#960): a
//! private `dbus-daemon` whose activation directory starts `groves --gapplication-service` with
//! no display. Needs rootless Podman, `dbus-daemon` and network, and no other Groves running for
//! this user (the service takes the runtime lock):
//! `cargo test -p groves --test cli -- --ignored`.

use groves_backend::engine::{Engine, Paths};
use groves_core::definition::{Definition, Options};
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
    let engine = Engine::connect(paths.clone(), None).expect("connect");
    let name = format!("groves-test-cli-{}", std::process::id());
    let def = Definition {
        id: GroveId::parse("c11c11c11c11c11c11c11c11c11c11c1").unwrap(),
        name: GroveName::parse(&name).unwrap(),
        image: ImageRef::parse("docker.io/library/alpine:3.21").unwrap(),
        options: Options::default(),
        adopted: false,
    };
    // A grove Groves made: the service manages it by its definition and its identity label.
    groves_backend::engine::save_definitions(&paths, std::slice::from_ref(&def)).unwrap();
    engine
        .create(&def, &AtomicBool::new(false), &mut |_, _| {})
        .expect("create");
    let bin = env!("CARGO_BIN_EXE_groves");
    // The bus starts the service with no display, as it does over SSH.
    let services = root.join("services");
    std::fs::create_dir_all(&services).unwrap();
    std::fs::write(
        services.join("dev.alderlinux.Groves.service"),
        format!("[D-BUS Service]\nName=dev.alderlinux.Groves\nExec={bin} --gapplication-service\n"),
    )
    .unwrap();
    let socket = root.join("bus.sock");
    let config = root.join("bus.conf");
    std::fs::write(
        &config,
        format!(
            "<!DOCTYPE busconfig PUBLIC \"-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN\" \
             \"http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd\">\n\
             <busconfig><type>session</type><keep_umask/><listen>unix:path={}</listen>\
             <auth>EXTERNAL</auth><servicedir>{}</servicedir>\
             <policy context=\"default\"><allow send_destination=\"*\" eavesdrop=\"true\"/>\
             <allow eavesdrop=\"true\"/><allow own=\"*\"/></policy></busconfig>",
            socket.display(),
            services.display()
        ),
    )
    .unwrap();
    let mut daemon = Command::new("dbus-daemon")
        .arg("--nofork")
        .arg(format!("--config-file={}", config.display()))
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .env("HOME", &home)
        .env("XDG_DATA_HOME", root.join("data"))
        .env("XDG_CONFIG_HOME", root.join("config"))
        .env(
            "DBUS_SESSION_BUS_ADDRESS",
            format!("unix:path={}", socket.display()),
        )
        .stdout(Stdio::null())
        .spawn()
        .expect("dbus-daemon");
    let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !socket.exists() {
        assert!(std::time::Instant::now() < end, "the bus did not come up");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let result = std::panic::catch_unwind(|| {
        // The empty PATH proves no `podman` program is needed.
        let base = |c: &mut Command| {
            c.env("HOME", &home)
                .env_remove("DISPLAY")
                .env_remove("WAYLAND_DISPLAY")
                .env("XDG_DATA_HOME", root.join("data"))
                .env("XDG_CONFIG_HOME", root.join("config"))
                .env(
                    "DBUS_SESSION_BUS_ADDRESS",
                    format!("unix:path={}", socket.display()),
                )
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
    let _ = daemon.kill();
    let _ = daemon.wait();
    let _ = engine.remove(&name);
    let _ = std::fs::remove_dir_all(&root);
    result.unwrap();
}
