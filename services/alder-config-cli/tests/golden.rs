//! Each subcommand's output over a fixture folder, compared with a file in `tests/golden/`.
//! `UPDATE_GOLDEN=1 cargo test` rewrites them; read the diff before committing.

use std::path::{Path, PathBuf};

use alder_config_cli::{Outcome, run};
use alder_config_gio::Store;

struct Fixture {
    tmp: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Fixture {
        let tmp = tempfile::tempdir().unwrap();
        let w = |rel: &str, text: &str| {
            let p = tmp.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        w(
            "user/appearance.toml",
            "# my desk\nstyle = \"dark\"\naccnt = \"copper\"\n\n[fonts]\ninterface = \"Inter 12\"\nscale = 9\n",
        );
        w(
            "user/desk.toml",
            "[taskbar]\npins = [\"org.kde.dolphin\", \"firefox\"]\n",
        );
        w("user/apps/terminal.toml", "font_size = 13\n");
        w(
            "user/input.toml",
            "[keyboard]\nlayouts = [\"us\", \"de\"\nrepeat_delay = 300\n",
        );
        w(
            "admin/appearance.toml",
            "accent = \"ochre\"\n[cursor]\nsize = 32\n",
        );
        w(
            "image/appearance.toml",
            "# image\n[wallpaper]\nmood = \"dusk\"\n",
        );
        // A settings file kept in a repository and linked in.
        w(
            "dotfiles/desk.toml",
            "[windows]\nfocus = \"mouse\"\nsnaping = true\nbuttons_left = [\"menu\", \"maximise\"]\n",
        );
        w("dotfiles/keys.toml", "[keys]\n\"shell.lock\" = \"none\"\n");
        std::os::unix::fs::symlink(
            tmp.path().join("dotfiles/keys.toml"),
            tmp.path().join("user/keys.toml"),
        )
        .unwrap();
        Fixture { tmp }
    }

    fn store(&self) -> Store {
        let r = self.tmp.path();
        Store::at(r.join("user"), r.join("admin"), r.join("image")).with_runtime(r.join("run"))
    }

    fn root(&self) -> &Path {
        self.tmp.path()
    }

    fn run(&self, args: &str) -> Outcome {
        let args: Vec<String> = args
            .split_whitespace()
            .map(|a| a.replace("$ROOT", self.root().to_str().unwrap()))
            .collect();
        run(&args, &self.store())
    }

    fn shown(&self, o: &Outcome) -> String {
        format!(
            "{}{}exit {}\n",
            o.stdout.replace(self.root().to_str().unwrap(), "$ROOT"),
            if o.stderr.is_empty() {
                String::new()
            } else {
                format!("stderr:\n{}", o.stderr)
            },
            o.code
        )
    }
}

fn golden(name: &str, got: &str) {
    let path: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(format!("{name}.txt"));
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&path, got).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&path).unwrap_or_default();
    assert_eq!(got, want, "{name} differs from {}", path.display());
}

#[test]
fn check_the_settings_folder() {
    let f = Fixture::new();
    let o = f.run("check");
    golden("check", &f.shown(&o));
    assert_eq!(o.code, 1);
}

#[test]
fn check_a_folder_that_is_not_in_place_yet() {
    let f = Fixture::new();
    let o = f.run("check --dir $ROOT/dotfiles");
    golden("check_dir", &f.shown(&o));
    assert_eq!(o.code, 1);
}

#[test]
fn check_one_area_and_one_file() {
    let f = Fixture::new();
    let o = f.run("check desk apps/terminal");
    golden("check_named", &f.shown(&o));
    assert_eq!(o.code, 0);
    let o = f.run("check $ROOT/user/input.toml");
    assert_eq!(o.code, 1);
}

#[test]
fn show_the_effective_configuration() {
    let f = Fixture::new();
    golden("show_appearance", &f.shown(&f.run("show appearance")));
    golden(
        "show_appearance_origin",
        &f.shown(&f.run("show appearance --origin")),
    );
    golden(
        "show_appearance_defaults",
        &f.shown(&f.run("show appearance --defaults --origin")),
    );
    golden("show_all", &f.shown(&f.run("show")));
}

#[test]
fn path_says_where_a_file_is_and_whether_it_can_be_written() {
    let f = Fixture::new();
    golden("path_keys", &f.shown(&f.run("path keys")));
    golden("path_desk", &f.shown(&f.run("path desk")));
    golden("path_backup", &f.shown(&f.run("path backup")));
}

#[test]
fn derived_lists_what_alder_generates() {
    let f = Fixture::new();
    golden("derived", &f.shown(&f.run("derived")));
}

#[test]
fn help_is_complete_and_nothing_writes_a_setting() {
    let f = Fixture::new();
    let o = f.run("--help");
    golden("help", &f.shown(&o));
    for sub in ["check", "show", "path", "derived"] {
        assert!(o.stdout.contains(&format!("alder-config {sub}")), "{sub}");
    }
    for bad in ["set", "unset", "edit", "write"] {
        assert_eq!(f.run(bad).code, 2, "{bad}");
    }
    assert_eq!(f.run("").code, 2);
}
