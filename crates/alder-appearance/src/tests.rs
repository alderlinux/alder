use super::*;
use std::fs;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("alder-appearance-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn tokens() -> Tokens {
    Tokens::load().unwrap()
}

#[test]
fn a_missing_file_is_written_and_a_second_run_changes_nothing() {
    let dir = scratch("fresh");
    let t = tokens();
    let c = Choice::defaults(&t);
    let first = write_all(&dir, &t, &c).unwrap();
    assert_eq!(first[0].1, Outcome::Written);
    let text = fs::read_to_string(dir.join("gtk-4.0/gtk.css")).unwrap();
    assert!(is_ours(&text));
    assert_eq!(write_all(&dir, &t, &c).unwrap()[0].1, Outcome::Unchanged);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_users_own_file_is_kept() {
    let dir = scratch("own");
    let path = dir.join("gtk-4.0/gtk.css");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "@define-color accent_bg_color #ff00ff;\n").unwrap();
    let t = tokens();
    let c = Choice::defaults(&t);
    let out = write_all(&dir, &t, &c).unwrap();
    let Outcome::WrittenAfterBackup { backup } = &out[0].1 else {
        panic!("expected a backup, got {:?}", out[0].1);
    };
    assert_eq!(
        fs::read_to_string(backup).unwrap(),
        "@define-color accent_bg_color #ff00ff;\n"
    );
    assert!(is_ours(&fs::read_to_string(&path).unwrap()));
    // The user writes another file of their own: the first backup survives.
    fs::write(&path, "/* mine again */\n").unwrap();
    let out = write_all(&dir, &t, &c).unwrap();
    let Outcome::WrittenAfterBackup { backup: second } = &out[0].1 else {
        panic!()
    };
    assert_ne!(second, backup);
    assert_eq!(
        fs::read_to_string(backup).unwrap(),
        "@define-color accent_bg_color #ff00ff;\n"
    );
    assert_eq!(fs::read_to_string(second).unwrap(), "/* mine again */\n");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn our_own_stale_file_is_replaced_without_a_backup() {
    let dir = scratch("stale");
    let path = dir.join("gtk-4.0/gtk.css");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        &path,
        format!("{GENERATED_FIRST_LINE}\n@define-color window_bg_color #000000;\n"),
    )
    .unwrap();
    let t = tokens();
    let out = write_all(&dir, &t, &Choice::defaults(&t)).unwrap();
    assert_eq!(out[0].1, Outcome::Written);
    assert!(!dir.join("gtk-4.0/gtk.css.alder-backup").exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn deleting_the_file_and_signing_in_again_restores_it() {
    let dir = scratch("restore");
    let t = tokens();
    let c = Choice::defaults(&t);
    write_all(&dir, &t, &c).unwrap();
    let before = fs::read_to_string(dir.join("gtk-4.0/gtk.css")).unwrap();
    fs::remove_dir_all(dir.join("gtk-4.0")).unwrap();
    write_all(&dir, &t, &c).unwrap();
    assert_eq!(
        fs::read_to_string(dir.join("gtk-4.0/gtk.css")).unwrap(),
        before
    );
    fs::remove_dir_all(dir).unwrap();
}

// T2: the committed copies are what the generator makes. A hand edit, or a change to the tokens
// or the generator without regenerating, fails here. Fix with
// `cargo run -p alder-appearance -- generate image/rootfs/usr/share/alder/theme`.
#[test]
fn t2_committed_files_match_the_generator() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for g in committed(&tokens()).unwrap() {
        let path = root.join(COMMITTED_DIR).join(g.path);
        let on_disk =
            fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert!(
            on_disk == g.text,
            "{} differs from the generator's output. Regenerate: cargo run -p alder-appearance -- generate {COMMITTED_DIR}",
            path.display()
        );
    }
}
