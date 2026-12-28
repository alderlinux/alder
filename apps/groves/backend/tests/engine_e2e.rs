//! Against a real rootless Podman and the bundled Distrobox scripts. Run with
//! `cargo test -p groves-engine -- --ignored --nocapture`. Uses a throwaway
//! home under the system temp directory and removes everything it creates.

use groves_backend::engine::{Engine, Paths};
use groves_core::definition::{Definition, Options};
use groves_kernel::{GroveId, GroveName, ImageRef};
use std::sync::atomic::AtomicBool;

#[test]
#[ignore = "needs a running rootless Podman and network"]
fn create_update_stop_start_remove_a_real_grove() {
    let root = std::env::temp_dir().join(format!("groves-e2e-{}", std::process::id()));
    let home = root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let paths = Paths {
        data_dir: root.join("data/groves"),
        host_data_dir: root.join("data/groves"),
        config_dir: root.join("config/groves"),
        home,
    };
    let engine = Engine::connect(paths, None).expect("connect");
    let name = format!("groves-e2e-{}", std::process::id());
    let def = Definition {
        id: GroveId::parse("e2e0000000000000000000000000e2e0").unwrap(),
        name: GroveName::parse(&name).unwrap(),
        image: ImageRef::parse(
            &std::env::var("GROVES_E2E_IMAGE")
                .unwrap_or_else(|_| "docker.io/library/alpine:3.21".into()),
        )
        .unwrap(),
        options: Options::default(),
        adopted: false,
    };
    let cancel = AtomicBool::new(false);
    let mut last = String::new();
    let result = (|| -> Result<(), groves_backend::engine::EngineError> {
        engine.create(&def, &cancel, &mut |a, b| {
            if a != last {
                println!("{a}: {b}");
                last = a;
            }
        })?;
        let snap = engine.snapshot(std::slice::from_ref(&def))?;
        let obs = &snap.reconciled.groves[0];
        let c = obs.container.as_ref().expect("container exists");
        assert!(c.is_running(), "state {}", c.state);
        assert_eq!(c.label("manager"), Some("distrobox"));
        // The user inside is the host user, with the grove's own home.
        let mut spec = groves_backend::podman::ExecSpec::new(vec![
            "sh".into(),
            "-c".into(),
            "id -un; echo $HOME; ls $HOME".into(),
        ]);
        spec.user = Some(engine.host.user_name.clone());
        let out = engine.client.exec(&name, &spec, |_, _| {})?;
        println!("inside: {}", String::from_utf8_lossy(&out.stdout));
        assert_eq!(out.exit_code, 0);
        assert!(String::from_utf8_lossy(&out.stdout).starts_with(&engine.host.user_name));
        // An interactive shell over the hijacked connection: input, output,
        // the terminal's size and the exit code all arrive.
        {
            use std::io::{Read, Write};
            let mut spec = engine.enter_spec(&name, None);
            spec.env.push("TERM=xterm-256color".into());
            let session = engine.client.exec_tty(&name, &spec, 100, 31)?;
            let mut input = session.writer()?;
            // Type only once the shell has shown its prompt: a shell may discard
            // keystrokes that arrive while it is still starting up.
            let mut reader = session.reader()?;
            let mut output = vec![0u8; 4096];
            let first = reader.read(&mut output).unwrap();
            output.truncate(first);
            input
                .write_all(b"echo answer=$((6*7)); stty size; exit 7\n")
                .unwrap();
            reader.read_to_end(&mut output).unwrap();
            let text = String::from_utf8_lossy(&output).into_owned();
            println!("terminal: {text:?}");
            assert!(text.contains("answer=42"), "{text:?}");
            assert!(
                text.contains("31 100"),
                "size reached the terminal: {text:?}"
            );
            assert_eq!(session.exit_code()?, 7);
        }
        // Limits can be set and removed on the running grove (Podman 5.0 and newer).
        if groves_model::limits::can_update(engine.client.podman_semver()) {
            let cgroup = |file: &str| -> Result<String, groves_backend::engine::EngineError> {
                let spec = groves_backend::podman::ExecSpec::new(vec![
                    "cat".into(),
                    format!("/sys/fs/cgroup/{file}"),
                ]);
                let out = engine.client.exec(&name, &spec, |_, _| {})?;
                Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
            };
            // A limit below what the grove already uses (caches included) makes the kernel
            // reclaim and, when it cannot, OOM-kill the container: that is what killed the Arch
            // grove right here (#552; `OOMKilled: true`, 12 s after the start, straight after
            // this call). So the test sets a limit with room above the current use.
            let used: u64 = cgroup("memory.current")?.parse().unwrap_or(0);
            println!("memory.current before the limit: {used}");
            let limit = (used / (1024 * 1024) + 512) * 1024 * 1024;
            engine.change_limits(&def, Some(1), Some(limit))?;
            assert_eq!(cgroup("memory.max")?, limit.to_string());
            assert_eq!(cgroup("cpu.max")?, "100000 100000");
            engine.change_limits(&def, None, None)?;
            assert_eq!(cgroup("memory.max")?, "max");
            assert_cpu_unthrottled(&name);
        }
        // Export an app, a command, then take them away again.
        {
            let write = groves_backend::podman::ExecSpec::new(vec![
                "sh".into(),
                "-c".into(),
                "mkdir -p /usr/share/applications /usr/share/icons/hicolor/scalable/apps; printf '[Desktop Entry]\\nType=Application\\nName=Probe\\nComment=A test app\\nExec=probe %%U\\nIcon=probe\\n' > /usr/share/applications/probe.desktop; printf '<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"8\" height=\"8\"/>' > /usr/share/icons/hicolor/scalable/apps/probe.svg".into(),
            ]);
            let mut root = write;
            root.user = Some("root".into());
            assert_eq!(engine.client.exec(&name, &root, |_, _| {})?.exit_code, 0);
            let apps = engine.list_apps(&name)?;
            let probe = apps
                .iter()
                .find(|a| a.id == "probe")
                .expect("the app is listed");
            assert_eq!(
                (probe.name.as_str(), probe.icon.as_str()),
                ("Probe", "probe")
            );
            engine.export_app(&name, probe)?;
            engine.export_command(&name, "ls")?;
            assert!(
                engine
                    .export_command(&name, "no-such-command-here")
                    .is_err()
            );
            assert!(engine.export_command(&name, "../ls").is_err());
            let found = engine.list_exports();
            assert!(found.iter().any(|e| matches!(e, groves_backend::engine::Export::App(x) if x.name == "Probe" && x.grove == name)), "{found:?}");
            assert!(found.iter().any(
                |e| matches!(e, groves_backend::engine::Export::Command { command, .. } if command == "ls")
            ));
            let icon = engine.paths.data_dir.parent().unwrap().join(format!(
                "icons/hicolor/scalable/apps/dev.alderlinux.groves.{name}.probe.svg"
            ));
            assert!(icon.is_file(), "icon copied to {icon:?}");
            // A file Groves did not write is never overwritten or removed.
            let foreign = engine.paths.home.join(".local/bin/foreign");
            std::fs::create_dir_all(foreign.parent().unwrap()).unwrap();
            std::fs::write(&foreign, "#!/bin/sh\necho mine\n").unwrap();
            assert!(
                engine.export_command(&name, "ls").is_ok(),
                "its own wrapper may be rewritten"
            );
            std::fs::copy(&foreign, engine.paths.home.join(".local/bin/cat")).unwrap();
            assert!(engine.export_command(&name, "cat").is_err());
            assert_eq!(
                std::fs::read_to_string(engine.paths.home.join(".local/bin/cat")).unwrap(),
                "#!/bin/sh\necho mine\n"
            );
            engine.unexport_all(&name);
            assert!(engine.list_exports().iter().all(|e| e.grove() != name));
            assert!(!icon.exists());
            assert!(foreign.exists() && engine.paths.home.join(".local/bin/cat").exists());
        }
        // A file in the grove's home must survive the update, a stop and start, and the delete.
        let mut write = groves_backend::podman::ExecSpec::new(vec![
            "sh".into(),
            "-c".into(),
            "echo kept > $HOME/project-file".into(),
        ]);
        write.user = Some(engine.host.user_name.clone());
        assert_eq!(engine.client.exec(&name, &write, |_, _| {})?.exit_code, 0);
        let n = engine.check_updates(&name)?;
        println!("updates available: {n:?}");
        let updated = engine.update(&name, &mut |a, b| println!("{a} | {b}"), &mut |_| {})?;
        println!("updated {updated}");
        engine.stop(&name)?;
        let c = engine.client.inspect_container(&name)?;
        assert!(!c.state.running);
        engine.start(&name)?;
        let stats = engine.stats(std::slice::from_ref(&name))?;
        println!("stats: {stats:?}");
        let mut read = groves_backend::podman::ExecSpec::new(vec![
            "sh".into(),
            "-c".into(),
            "cat $HOME/project-file".into(),
        ]);
        read.user = Some(engine.host.user_name.clone());
        let out = engine.client.exec(&name, &read, |_, _| {})?;
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "kept");
        Ok(())
    })();
    if result.is_err() {
        // Say why a container stopped (an intermittent failure on CI runners).
        for args in [
            vec!["inspect", "--format", "{{json .State}}", name.as_str()],
            vec!["logs", "--tail", "40", name.as_str()],
        ] {
            let out = std::process::Command::new("podman").args(&args).output();
            if let Ok(o) = out {
                println!(
                    "podman {}: {}{}",
                    args[0],
                    String::from_utf8_lossy(&o.stdout),
                    String::from_utf8_lossy(&o.stderr)
                );
            }
        }
    }
    let _ = engine.remove(&name);
    let kept = root.join("home/Groves").join(&name).join("project-file");
    let survived = result.is_err() || kept.is_file();
    let _ = std::fs::remove_dir_all(&root);
    result.expect("e2e");
    assert!(
        survived,
        "the file in the grove's home is still on the host after the grove is deleted"
    );
    assert!(
        engine
            .client
            .inspect_container(&name)
            .unwrap_err()
            .is_not_found()
    );
}

/// Every `file` (e.g. `cpu.max`) in the container's cgroup on the host and below it, with its
/// text. On Podman 5.7 with systemd the container has a scope and a `container` child, and the
/// two can disagree: the grove itself only sees the child (#672).
fn host_cgroup_files(name: &str, file: &str) -> Vec<(std::path::PathBuf, String)> {
    let scope = String::from_utf8_lossy(
        &podman(&["inspect", "--format", "{{.State.CgroupPath}}", name]).stdout,
    )
    .trim()
    .to_owned();
    let dir = std::path::PathBuf::from(format!("/sys/fs/cgroup{scope}"));
    assert!(dir.is_dir(), "the container's cgroup {dir:?}");
    let mut found = Vec::new();
    let mut stack = vec![dir];
    while let Some(d) = stack.pop() {
        if let Ok(text) = std::fs::read_to_string(d.join(file)) {
            found.push((d.join(file), text.trim().to_owned()));
        }
        if let Ok(entries) = std::fs::read_dir(&d) {
            stack.extend(
                entries
                    .flatten()
                    .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                    .map(|e| e.path()),
            );
        }
    }
    assert!(
        !found.is_empty(),
        "found no {file} under the container's cgroup"
    );
    found
}

/// No CPU limit is a quota of every core (or `max`): in every cgroup of the container.
fn assert_cpu_unthrottled(name: &str) {
    let cores = std::thread::available_parallelism().map_or(1, usize::from) as u64;
    for (path, text) in host_cgroup_files(name, "cpu.max") {
        let mut parts = text.split_whitespace();
        let (quota, period) = (parts.next().unwrap_or(""), parts.next().unwrap_or("1"));
        let unthrottled = quota == "max"
            || quota.parse::<u64>().unwrap_or(0)
                >= cores * period.parse::<u64>().unwrap_or(u64::MAX);
        assert!(
            unthrottled,
            "{path:?} is limited to {text:?} after the limit was removed"
        );
    }
}

/// Limits given at creation reach the cgroups on every supported Podman (4.9 has no update
/// endpoint, so this is the only limits step it can run), and a limit that is removed, where
/// the Podman can remove one, leaves nothing throttling (#672).
#[test]
#[ignore = "needs a running rootless Podman and network"]
fn limits_reach_the_host_cgroups_and_removing_them_leaves_no_throttle() {
    let root = std::env::temp_dir().join(format!("groves-e2e-limits-{}", std::process::id()));
    let home = root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let paths = Paths {
        data_dir: root.join("data/groves"),
        host_data_dir: root.join("data/groves"),
        config_dir: root.join("config/groves"),
        home,
    };
    let engine = Engine::connect(paths, None).expect("connect");
    let name = format!("groves-e2e-limits-{}", std::process::id());
    let memory = 1024 * 1024 * 1024_u64;
    let def = Definition {
        id: GroveId::parse("e2e2222222222222222222222222e2e2").unwrap(),
        name: GroveName::parse(&name).unwrap(),
        image: ImageRef::parse("docker.io/library/alpine:3.21").unwrap(),
        options: Options {
            cpu_limit: Some(1),
            memory_limit: Some(memory),
            ..Options::default()
        },
        adopted: false,
    };
    let result = (|| -> Result<(), groves_backend::engine::EngineError> {
        engine.create(&def, &AtomicBool::new(false), &mut |_, _| {})?;
        // Set at creation: the container is limited to one core and to the memory asked.
        let cpu = host_cgroup_files(&name, "cpu.max");
        assert!(
            cpu.iter().any(|(_, t)| t == "100000 100000"),
            "one core is in a cgroup of the container: {cpu:?}"
        );
        let mem = host_cgroup_files(&name, "memory.max");
        assert!(
            mem.iter().any(|(_, t)| *t == memory.to_string()),
            "the memory limit is in a cgroup of the container: {mem:?}"
        );
        // The figure the Limits sheet judges a new limit by is the cgroup's own (#681).
        let used = engine.memory_in_use(&name)?;
        let host: Vec<u64> = host_cgroup_files(&name, "memory.current")
            .iter()
            .filter_map(|(_, t)| t.parse().ok())
            .collect();
        let slack = 64 * 1024 * 1024;
        assert!(
            used > 0 && host.iter().any(|h| h.abs_diff(used) < slack),
            "memory_in_use {used} against the host's memory.current {host:?}"
        );
        if groves_model::limits::can_update(engine.client.podman_semver()) {
            engine.change_limits(&def, None, None)?;
            assert_cpu_unthrottled(&name);
            for (path, text) in host_cgroup_files(&name, "memory.max") {
                assert_eq!(text, "max", "{path:?} after the memory limit was removed");
            }
        } else {
            // Podman 4.9: no update endpoint. The engine says so and changes nothing.
            let refused = engine.change_limits(&def, None, None);
            assert!(
                matches!(refused, Err(groves_backend::engine::EngineError::Launch(ref m)) if m.contains("Podman 5.0")),
                "{refused:?}"
            );
            let still = host_cgroup_files(&name, "cpu.max");
            assert!(still.iter().any(|(_, t)| t == "100000 100000"), "{still:?}");
        }
        Ok(())
    })();
    let _ = engine.remove(&name);
    let _ = std::fs::remove_dir_all(&root);
    result.expect("limits e2e");
}

fn podman(args: &[&str]) -> std::process::Output {
    std::process::Command::new("podman")
        .args(args)
        .output()
        .expect("podman")
}

/// Data safety: creating a grove whose name is taken by a container Groves did
/// not make fails, and the other container is left exactly as it was.
#[test]
#[ignore = "needs a running rootless Podman and network"]
fn a_taken_name_is_refused_and_the_other_container_survives() {
    let root = std::env::temp_dir().join(format!("groves-e2e-taken-{}", std::process::id()));
    let home = root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let paths = Paths {
        data_dir: root.join("data/groves"),
        host_data_dir: root.join("data/groves"),
        config_dir: root.join("config/groves"),
        home,
    };
    let engine = Engine::connect(paths, None).expect("connect");
    let name = format!("groves-test-taken-{}", std::process::id());
    let image = "docker.io/library/alpine:3.21";
    assert!(podman(&["pull", "-q", image]).status.success());
    assert!(
        podman(&["create", "--name", &name, image, "sleep", "600"])
            .status
            .success()
    );
    let def = Definition {
        id: GroveId::parse("e2e1111111111111111111111111e2e1").unwrap(),
        name: GroveName::parse(&name).unwrap(),
        image: ImageRef::parse(image).unwrap(),
        options: Options::default(),
        adopted: false,
    };
    let before = engine.client.inspect_container(&name).unwrap().id;
    let err = engine
        .create(&def, &AtomicBool::new(false), &mut |_, _| {})
        .unwrap_err();
    assert!(
        matches!(err, groves_backend::engine::EngineError::NameTaken(_)),
        "{err}"
    );
    // Removing is refused too: it carries no Distrobox label.
    assert!(engine.remove(&name).is_err());
    let after = engine.client.inspect_container(&name).unwrap().id;
    podman(&["rm", "-f", &name]);
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(before, after, "the unrelated container is untouched");
}

/// A box made outside Groves (labelled the way Distrobox labels it) appears,
/// can be started, stopped and updated, and its definition does not change.
#[test]
#[ignore = "needs a running rootless Podman and network"]
fn an_existing_distrobox_box_is_adopted_and_left_unchanged() {
    let root = std::env::temp_dir().join(format!("groves-e2e-adopt-{}", std::process::id()));
    let home = root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let paths = Paths {
        data_dir: root.join("data/groves"),
        host_data_dir: root.join("data/groves"),
        config_dir: root.join("config/groves"),
        home,
    };
    let engine = Engine::connect(paths, None).expect("connect");
    let name = format!("groves-test-adopt-{}", std::process::id());
    let image = "docker.io/library/alpine:3.21";
    assert!(podman(&["pull", "-q", image]).status.success());
    assert!(
        podman(&[
            "create",
            "--name",
            &name,
            "--label",
            "manager=distrobox",
            image,
            "sleep",
            "600"
        ])
        .status
        .success()
    );
    let fingerprint = |e: &Engine| {
        let c = e.client.inspect_container(&name).unwrap();
        (c.image_name, c.config.labels, c.config.cmd)
    };
    let before = fingerprint(&engine);
    let result = (|| -> Result<(), groves_backend::engine::EngineError> {
        let snap = engine.snapshot(&[])?;
        let obs = snap
            .reconciled
            .groves
            .iter()
            .find(|o| o.def.name.as_str() == name)
            .expect("the box is adopted");
        assert!(obs.def.adopted);
        assert!(
            engine
                .rebuild(&obs.def, &AtomicBool::new(false), &mut |_, _| {})
                .is_err()
        );
        engine.start(&name)?;
        engine.check_updates(&name)?;
        engine.stop(&name)?;
        Ok(())
    })();
    let after = fingerprint(&engine);
    podman(&["rm", "-f", &name]);
    let _ = std::fs::remove_dir_all(&root);
    result.expect("actions");
    assert_eq!(before, after);
}

/// Two or more groves made at once through the engine (as when a restore rebuilds several, or
/// two are created quickly) all come up running, and are removed again (#686).
#[test]
#[ignore = "needs a running rootless Podman and network"]
fn groves_made_at_the_same_time_all_come_up() {
    let root = std::env::temp_dir().join(format!("groves-e2e-many-{}", std::process::id()));
    let home = root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let paths = Paths {
        data_dir: root.join("data/groves"),
        host_data_dir: root.join("data/groves"),
        config_dir: root.join("config/groves"),
        home,
    };
    let engine = Engine::connect(paths, None).expect("connect");
    let many = std::env::var("GROVES_E2E_MANY")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(3);
    let defs: Vec<Definition> = (0..many)
        .map(|i| Definition {
            id: GroveId::parse(&format!("e2e3{i:02}{:0>26}", "0")).unwrap(),
            name: GroveName::parse(&format!("groves-e2e-many-{}-{i}", std::process::id())).unwrap(),
            image: ImageRef::parse("docker.io/library/alpine:3.21").unwrap(),
            options: Options::default(),
            adopted: false,
        })
        .collect();
    let results: Vec<Result<(), groves_backend::engine::EngineError>> =
        std::thread::scope(|scope| {
            let handles: Vec<_> = defs
                .iter()
                .map(|def| {
                    let engine = &engine;
                    scope.spawn(move || engine.create(def, &AtomicBool::new(false), &mut |_, _| {}))
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
    for def in &defs {
        let _ = engine.remove(def.name.as_str());
    }
    let _ = std::fs::remove_dir_all(&root);
    for (def, r) in defs.iter().zip(&results) {
        assert!(r.is_ok(), "{}: {r:?}", def.name);
    }
}

/// GR3 (#349): a process started inside a running grove is at or below the cgroup `Resources`
/// reports for it, and conmon (outside the grove) is not. The reported path is the one libpod's
/// inspection gives as `State.CgroupPath`.
#[test]
#[ignore = "needs a running rootless Podman and network"]
fn gr3_a_groves_processes_are_at_or_below_the_cgroup_resources_reports() {
    let root = std::env::temp_dir().join(format!("groves-e2e-gr3-{}", std::process::id()));
    let home = root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let paths = Paths {
        data_dir: root.join("data/groves"),
        host_data_dir: root.join("data/groves"),
        config_dir: root.join("config/groves"),
        home,
    };
    let engine = Engine::connect(paths, None).expect("connect");
    let name = format!("groves-e2e-gr3-{}", std::process::id());
    let def = Definition {
        id: GroveId::parse("e2e3000000000000000000000000e2e3").unwrap(),
        name: GroveName::parse(&name).unwrap(),
        image: ImageRef::parse(
            &std::env::var("GROVES_E2E_IMAGE")
                .unwrap_or_else(|_| "docker.io/library/alpine:3.21".into()),
        )
        .unwrap(),
        options: Options::default(),
        adopted: false,
    };
    let cancel = AtomicBool::new(false);
    let result = (|| -> Result<(), groves_backend::engine::EngineError> {
        engine.create(&def, &cancel, &mut |_, _| {})?;
        let inspect = engine.inspect(&name)?;
        let (cgroup, cpu, memory) =
            groves_model::limits::wire_resources(&def, true, Some(&inspect));
        assert!(
            groves_core::port::ContainerCgroup::parse(&cgroup).is_ok(),
            "State.CgroupPath is an absolute cgroup path: {cgroup:?}"
        );
        assert_eq!((cpu, memory), (0, 0), "no limits were asked for");

        // A process started inside the grove, kept alive while the host reads where it is. A
        // grove shares the host's process namespace (Distrobox starts it with `--pid host`), so
        // `podman top` lists every process of the host: the process is found by its own argument.
        let marker = format!("{}", 40_000 + std::process::id() % 20_000);
        let n = name.clone();
        let m = marker.clone();
        let runner = std::thread::spawn(move || {
            podman(&["exec", &n, "sleep", &m]);
        });
        let wanted = format!("sleep\0{marker}\0");
        let mut inside = Vec::new();
        for _ in 0..40 {
            std::thread::sleep(std::time::Duration::from_millis(250));
            inside = std::fs::read_dir("/proc")
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok())
                .filter(|pid| {
                    std::fs::read(format!("/proc/{pid}/cmdline"))
                        .is_ok_and(|c| c == wanted.as_bytes())
                })
                .collect();
            if !inside.is_empty() {
                break;
            }
        }
        assert!(
            !inside.is_empty(),
            "the process did not start inside the grove"
        );
        let at_or_below = |pid: u32| -> bool {
            let text = std::fs::read_to_string(format!("/proc/{pid}/cgroup")).unwrap_or_default();
            text.lines().filter_map(|l| l.strip_prefix("0::")).any(|p| {
                p == cgroup
                    || p.strip_prefix(cgroup.as_str())
                        .is_some_and(|r| r.starts_with('/'))
            })
        };
        for pid in &inside {
            assert!(at_or_below(*pid), "pid {pid} is not at or below {cgroup}");
        }
        let conmon = String::from_utf8_lossy(
            &podman(&["inspect", "--format", "{{.State.ConmonPid}}", &name]).stdout,
        )
        .trim()
        .parse::<u32>()
        .expect("conmon's pid");
        assert!(
            !at_or_below(conmon),
            "conmon (pid {conmon}) is outside the grove's cgroup"
        );
        // Let the process end by itself: nothing here is stopped by pid.
        drop(runner);
        Ok(())
    })();
    let _ = engine.remove(&name);
    let _ = std::fs::remove_dir_all(&root);
    result.expect("GR3 e2e");
}
