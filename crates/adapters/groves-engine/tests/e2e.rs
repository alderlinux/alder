//! Against a real rootless Podman and the bundled Distrobox scripts. Run with
//! `cargo test -p groves-engine -- --ignored --nocapture`. Uses a throwaway
//! home under the system temp directory and removes everything it creates.

use groves_core::definition::{Definition, Options};
use groves_engine::{Engine, Paths};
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
    let result = (|| -> Result<(), groves_engine::EngineError> {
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
        let mut spec = groves_podman::ExecSpec::new(vec![
            "sh".into(),
            "-c".into(),
            "id -un; echo $HOME; ls $HOME".into(),
        ]);
        spec.user = Some(engine.host.user_name.clone());
        let out = engine.client.exec(&name, &spec, |_, _| {})?;
        println!("inside: {}", String::from_utf8_lossy(&out.stdout));
        assert_eq!(out.exit_code, 0);
        assert!(String::from_utf8_lossy(&out.stdout).starts_with(&engine.host.user_name));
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
        Ok(())
    })();
    let _ = engine.remove(&name);
    let _ = std::fs::remove_dir_all(&root);
    result.expect("e2e");
    assert!(engine
        .client
        .inspect_container(&name)
        .unwrap_err()
        .is_not_found());
}
