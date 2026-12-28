//! The seed script, run with `sh` against a temporary directory.

use groves_model::profile::seed_command_for;
use std::path::{Path, PathBuf};
use std::process::Command;

fn run(src: &Path, dst: &Path) {
    let argv = seed_command_for(src.to_str().unwrap(), dst.to_str().unwrap());
    let out = Command::new(argv.first().unwrap())
        .args(argv.get(1..).unwrap())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("groves-profile-{tag}-{}", std::process::id()));
    std::fs::remove_dir_all(&d).ok();
    std::fs::create_dir_all(d.join("etc/profile.d")).unwrap();
    d
}

#[test]
fn links_the_host_file_and_is_idempotent() {
    let d = scratch("link");
    let src = d.join("host.sh");
    std::fs::write(&src, "# host\n").unwrap();
    let dst = d.join("etc/profile.d/zz-alder-prompt.sh");
    run(&src, &dst);
    assert_eq!(std::fs::read_link(&dst).unwrap(), src);
    run(&src, &dst);
    assert_eq!(std::fs::read_link(&dst).unwrap(), src);
}

#[test]
fn does_nothing_without_a_host_file_or_a_profile_d() {
    let d = scratch("none");
    let dst = d.join("etc/profile.d/zz-alder-prompt.sh");
    run(&d.join("missing.sh"), &dst);
    assert!(!dst.exists() && dst.symlink_metadata().is_err());
    let src = d.join("host.sh");
    std::fs::write(&src, "").unwrap();
    let no_dir = d.join("nope/zz-alder-prompt.sh");
    run(&src, &no_dir);
    assert!(no_dir.symlink_metadata().is_err());
}

#[test]
fn leaves_a_file_that_is_already_there() {
    let d = scratch("keep");
    let src = d.join("host.sh");
    std::fs::write(&src, "# host\n").unwrap();
    let dst = d.join("etc/profile.d/zz-alder-prompt.sh");
    std::fs::write(&dst, "# the grove's own\n").unwrap();
    run(&src, &dst);
    assert_eq!(
        std::fs::read_to_string(&dst).unwrap(),
        "# the grove's own\n"
    );
}
