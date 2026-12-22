use super::*;
use alder_theme_bridges::{
    EARLIER_FIRST_LINES, GENERATED_FIRST_LINE, GENERATED_INI_COMMENT, Tokens,
};
use std::fs;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("alder-appearance-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_missing_file_is_written_and_a_second_run_changes_nothing() {
    let dir = scratch("fresh");
    let path = dir.join("gtk-4.0/gtk.css");
    let text = format!("{GENERATED_FIRST_LINE}\n@define-color a #000000;\n");
    assert_eq!(install(&path, &text).unwrap(), Outcome::Written);
    assert!(is_ours(&fs::read_to_string(&path).unwrap()));
    assert_eq!(install(&path, &text).unwrap(), Outcome::Unchanged);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_users_own_file_is_kept() {
    let dir = scratch("own");
    let path = dir.join("gtk-4.0/gtk.css");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "@define-color accent_bg_color #ff00ff;\n").unwrap();
    let ours = format!("{GENERATED_FIRST_LINE}\n");
    let Outcome::WrittenAfterBackup { backup } = install(&path, &ours).unwrap() else {
        panic!("expected a backup");
    };
    assert_eq!(
        fs::read_to_string(&backup).unwrap(),
        "@define-color accent_bg_color #ff00ff;\n"
    );
    assert!(is_ours(&fs::read_to_string(&path).unwrap()));
    // The user writes another file of their own: the first backup survives.
    fs::write(&path, "/* mine again */\n").unwrap();
    let Outcome::WrittenAfterBackup { backup: second } = install(&path, &ours).unwrap() else {
        panic!()
    };
    assert_ne!(second, backup);
    assert_eq!(
        fs::read_to_string(&backup).unwrap(),
        "@define-color accent_bg_color #ff00ff;\n"
    );
    assert_eq!(fs::read_to_string(&second).unwrap(), "/* mine again */\n");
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
    assert_eq!(
        install(&path, &format!("{GENERATED_FIRST_LINE}\n")).unwrap(),
        Outcome::Written
    );
    assert!(!dir.join("gtk-4.0/gtk.css.alder-backup").exists());
    fs::remove_dir_all(dir).unwrap();
}

// T2: the committed copies are what the generator makes. A hand edit, or a change to the tokens
// or the generator without regenerating, fails here. Fix with
// `cargo run -p alder-appearance -- generate image/rootfs/usr/share/alder/theme`.
#[test]
fn t2_committed_files_match_the_generator() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let files = committed(&Tokens::load().unwrap());
    assert_eq!(files.len(), 6);
    for (rel, text) in files {
        let path = root.join(COMMITTED_DIR).join(&rel);
        let on_disk =
            fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert!(
            on_disk == text,
            "{} differs from the generator's output. Regenerate: cargo run -p alder-appearance -- generate {COMMITTED_DIR}",
            path.display()
        );
    }
}

#[test]
fn files_written_with_an_earlier_first_line_are_ours_and_are_replaced_not_backed_up() {
    let dir = scratch("earlier");
    let path = dir.join("gtk.css");
    for line in EARLIER_FIRST_LINES
        .iter()
        .copied()
        .chain([GENERATED_FIRST_LINE, GENERATED_INI_COMMENT])
    {
        fs::write(&path, format!("{line}\nold\n")).unwrap();
        assert!(is_ours(&fs::read_to_string(&path).unwrap()));
        assert_eq!(
            install(&path, &format!("{GENERATED_FIRST_LINE}\nnew\n")).unwrap(),
            Outcome::Written
        );
    }
    assert!(!dir.join("gtk.css.alder-backup").exists());
}

#[test]
fn a_generated_file_names_its_source() {
    assert!(GENERATED_FIRST_LINE.contains("~/.config/alder/appearance.toml"));
    assert!(GENERATED_INI_COMMENT.contains("~/.config/alder/appearance.toml"));
}

fn store_in(dir: &Path) -> alder_config_gio::Store {
    alder_config_gio::Store::at(dir.join("user"), dir.join("admin"), dir.join("image"))
}

#[test]
fn the_old_state_file_is_carried_over_once_and_then_the_file_rules() {
    use alder_appearance_core::Style;
    let dir = scratch("carry");
    let store = store_in(&dir);
    let tokens = Tokens::load().unwrap();
    let file = dir.join("user/appearance.toml");
    let (pref, bad) = service::load_with(&store, &tokens, Some("style=dark\n"));
    assert_eq!((pref.style, bad.is_empty()), (Style::Dark, true));
    assert!(
        fs::read_to_string(&file)
            .unwrap()
            .contains("style = \"dark\"")
    );
    // The file now gives a style: the old state file is not read again.
    fs::write(&file, "style = \"light\"\n").unwrap();
    let (pref, _) = service::load_with(&store, &tokens, Some("style=dark\n"));
    assert_eq!(pref.style, Style::Light);
}

#[test]
fn a_managed_file_is_used_but_not_written_and_a_mistake_changes_nothing() {
    use alder_appearance_core::Style;
    let dir = scratch("managed");
    let store = store_in(&dir);
    let tokens = Tokens::load().unwrap();
    fs::create_dir_all(dir.join("user")).unwrap();
    fs::create_dir_all(dir.join("store")).unwrap();
    // A link to a file that is not there: a dotfiles tool's store that is not mounted.
    std::os::unix::fs::symlink(
        dir.join("store/appearance.toml"),
        dir.join("user/appearance.toml"),
    )
    .unwrap();
    let (pref, _) = service::load_with(&store, &tokens, Some("style=dark\n"));
    assert_eq!(pref.style, Style::Dark);
    assert!(!dir.join("store/appearance.toml").exists());
    // A value the schema refuses is a diagnostic, and the choice is the default.
    fs::remove_file(dir.join("user/appearance.toml")).unwrap();
    fs::write(dir.join("user/appearance.toml"), "style = \"neon\"\n").unwrap();
    let (pref, bad) = service::load_with(&store, &tokens, None);
    assert_eq!(pref.style, Style::Light);
    assert_eq!(bad.len(), 1);
}

#[test]
fn cf6_no_derived_file_is_an_input() {
    let dir = scratch("cf6");
    let store = store_in(&dir);
    let tokens = Tokens::load().unwrap();
    fs::create_dir_all(dir.join("user")).unwrap();
    fs::write(
        dir.join("user/appearance.toml"),
        "style = \"dark\"\n[fonts]\ninterface = \"Cantarell 13\"\n",
    )
    .unwrap();
    let (pref, _) = service::load_with(&store, &tokens, None);
    let first = service::plan_for(&store, &tokens, &pref).unwrap();
    // Every derived file is present, and altered.
    for rel in [
        "gtk-3.0/settings.ini",
        "gtk-4.0/settings.ini",
        "gtk-4.0/gtk.css",
        "kdeglobals",
        "kwinrc",
        "kcminputrc",
        "kxkbrc",
        "powerdevilrc",
    ] {
        let path = dir.join("user").join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            path,
            "[General]\nfont=Comic Sans,40\ngtk-font-name=Wingdings 99\n",
        )
        .unwrap();
    }
    let second = service::plan_for(&store, &tokens, &pref).unwrap();
    assert_eq!(first, second);
}
