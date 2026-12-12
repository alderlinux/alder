use super::*;
use alder_apps::{Fixture, Origin, conformance};
use std::sync::atomic::{AtomicU32, Ordering};

static N: AtomicU32 = AtomicU32::new(0);

/// A fresh, empty directory that is removed when dropped.
struct Tmp(PathBuf);

impl Tmp {
    fn new() -> Self {
        let n = N.fetch_add(1, Ordering::Relaxed);
        let p = std::env::temp_dir().join(format!("alder-apps-gio-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap_or_else(|e| panic!("{e}"));
        Self(p)
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn entry_text(e: &AppEntry) -> String {
    let mut t = format!(
        "[Desktop Entry]\nType=Application\nName={}\nExec={} %U\n",
        e.name, e.id
    );
    if !e.mime_types.is_empty() {
        let types: Vec<&str> = e.mime_types.iter().map(MimeType::as_str).collect();
        t.push_str(&format!("MimeType={};\n", types.join(";")));
    }
    if !e.categories.is_empty() {
        t.push_str(&format!("Categories={};\n", e.categories.join(";")));
    }
    if !e.shown {
        t.push_str("NoDisplay=true\n");
    }
    match &e.origin {
        Origin::Host => {}
        Origin::Flatpak => t.push_str("X-Flatpak=1\n"),
        Origin::Grove(g) => t.push_str(&format!("X-Groves-Grove={g}\n")),
    }
    t
}

/// A set of directories holding the fixture, the way the adapter reads them.
fn build(f: &Fixture) -> (Tmp, GioApps) {
    let tmp = Tmp::new();
    let apps = tmp.0.join("data/applications");
    let config = tmp.0.join("config");
    fs::create_dir_all(&apps).unwrap_or_else(|e| panic!("{e}"));
    fs::create_dir_all(config.join("autostart")).unwrap_or_else(|e| panic!("{e}"));
    for e in &f.entries {
        fs::write(apps.join(format!("{}.desktop", e.id)), entry_text(e))
            .unwrap_or_else(|e| panic!("{e}"));
    }
    let lines: Vec<String> = f
        .defaults
        .iter()
        .map(|(m, a)| format!("{m}={a}.desktop;"))
        .collect();
    if !lines.is_empty() {
        fs::write(
            config.join("mimeapps.list"),
            format!("[Default Applications]\n{}\n", lines.join("\n")),
        )
        .unwrap_or_else(|e| panic!("{e}"));
    }
    if let Some(t) = &f.terminal {
        fs::write(config.join("xdg-terminals.list"), format!("{t}.desktop\n"))
            .unwrap_or_else(|e| panic!("{e}"));
    }
    for s in &f.startup {
        let e = f.entries.iter().find(|e| &e.id == s);
        if let Some(e) = e {
            fs::write(
                config.join("autostart").join(format!("{s}.desktop")),
                entry_text(e),
            )
            .unwrap_or_else(|e| panic!("{e}"));
        }
    }
    let dirs = Dirs {
        applications: vec![apps],
        config_home: config,
        config_dirs: Vec::new(),
        desktops: Vec::new(),
    };
    (tmp, GioApps::new(dirs))
}

#[test]
fn the_adapter_passes_the_conformance_suite() {
    // One directory set per group of checks, kept alive until the suite is done.
    let keep = RefCell::new(Vec::new());
    let got = conformance::run(&|f| {
        let (tmp, apps) = build(f);
        keep.borrow_mut().push(tmp);
        apps
    });
    assert_eq!(got, Ok(()));
}

#[test]
fn a_system_autostart_entry_is_switched_off_by_a_hiding_file() {
    let f = conformance::fixture();
    let (tmp, _) = build(&f);
    let system = tmp.0.join("etc/autostart");
    fs::create_dir_all(&system).unwrap_or_else(|e| panic!("{e}"));
    let notes = f
        .entries
        .iter()
        .find(|e| e.id.as_str() == "org.example.Notes");
    fs::write(
        system.join("org.example.Notes.desktop"),
        notes.map(entry_text).unwrap_or_default(),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let apps = GioApps::new(Dirs {
        applications: vec![tmp.0.join("data/applications")],
        config_home: tmp.0.join("config2"),
        config_dirs: vec![tmp.0.join("etc")],
        desktops: Vec::new(),
    });
    let id = AppId::new("org.example.Notes");
    assert_eq!(apps.startup().map(|v| v.len()), Ok(1));
    assert_eq!(apps.set_startup(&id, false), Ok(()));
    assert_eq!(apps.startup().map(|v| v.len()), Ok(0));
    assert_eq!(apps.set_startup(&id, true), Ok(()));
    assert_eq!(apps.startup().map(|v| v.len()), Ok(1));
}

#[test]
fn the_first_directory_wins_and_flatpak_exports_are_marked() {
    let tmp = Tmp::new();
    let user = tmp.0.join("user/applications");
    let exports = tmp.0.join("var/lib/flatpak/exports/share/applications");
    for d in [&user, &exports] {
        fs::create_dir_all(d).unwrap_or_else(|e| panic!("{e}"));
    }
    fs::write(
        user.join("a.desktop"),
        "[Desktop Entry]\nType=Application\nName=Mine\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    fs::write(
        exports.join("a.desktop"),
        "[Desktop Entry]\nType=Application\nName=Theirs\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    fs::write(
        exports.join("b.desktop"),
        "[Desktop Entry]\nType=Application\nName=Bee\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let apps = GioApps::new(Dirs {
        applications: vec![user, exports],
        config_home: tmp.0.join("c"),
        config_dirs: Vec::new(),
        desktops: Vec::new(),
    });
    let list = apps.list().unwrap_or_default();
    let names: Vec<(&str, &Origin)> = list.iter().map(|e| (e.name.as_str(), &e.origin)).collect();
    assert_eq!(names, [("Bee", &Origin::Flatpak), ("Mine", &Origin::Host)]);
}

#[test]
fn changes_made_by_someone_else_are_found_by_a_refresh() {
    let f = conformance::fixture();
    let (tmp, apps) = build(&f);
    let seen: Rc<RefCell<Vec<Change>>> = Rc::default();
    let sink = Rc::clone(&seen);
    let _sub = apps.watch(Box::new(move |c| sink.borrow_mut().push(c.clone())));
    // A program writes mimeapps.list and installs an app; the monitors would call `refresh`.
    let cfg = tmp.0.join("config/mimeapps.list");
    fs::write(
        &cfg,
        "[Default Applications]\ntext/plain=org.example.Viewer.desktop;\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    fs::write(
        tmp.0.join("data/applications/org.example.New.desktop"),
        "[Desktop Entry]\nType=Application\nName=New\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    apps.refresh();
    let got = seen.borrow().clone();
    assert!(
        got.contains(&Change::Installed(AppId::new("org.example.New"))),
        "{got:?}"
    );
    assert!(
        got.contains(&Change::DefaultChanged(
            MimeType::parse("text/plain").unwrap_or_else(|_| panic!("mime"))
        )),
        "{got:?}"
    );
}

#[test]
fn the_default_terminal_is_read_from_the_data_directories_too() {
    let tmp = Tmp::new();
    let data = tmp.0.join("share");
    fs::create_dir_all(data.join("applications")).unwrap_or_else(|e| panic!("{e}"));
    fs::create_dir_all(data.join("xdg-terminal-exec")).unwrap_or_else(|e| panic!("{e}"));
    fs::write(
        data.join("applications/org.example.Term.desktop"),
        "[Desktop Entry]\nType=Application\nName=Term\nExec=term\nCategories=TerminalEmulator;\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    // The list a distribution ships: a first choice that is not installed, then one that is.
    fs::write(
        data.join("xdg-terminal-exec/xdg-terminals.list"),
        "# terminals\norg.example.Missing.desktop\norg.example.Term.desktop\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let apps = GioApps::new(Dirs {
        applications: vec![data.join("applications")],
        config_home: tmp.0.join("config"),
        config_dirs: Vec::new(),
        desktops: Vec::new(),
    });
    let got = apps.default_terminal().map(|t| t.map(|e| e.id.to_string()));
    assert_eq!(got, Ok(Some("org.example.Term".to_owned())));
}

#[test]
fn a_hidden_entry_is_still_the_handler_of_a_link_scheme() {
    let tmp = Tmp::new();
    let data = tmp.0.join("share/applications");
    fs::create_dir_all(&data).unwrap_or_else(|e| panic!("{e}"));
    // Flatpak VS Code: the editor does not declare the scheme, its url handler does and is hidden.
    fs::write(
        data.join("com.example.code.desktop"),
        "[Desktop Entry]\nType=Application\nName=Code\nExec=code\nMimeType=text/plain;\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    fs::write(
        data.join("com.example.code-url-handler.desktop"),
        "[Desktop Entry]\nType=Application\nName=Code URL Handler\nExec=code --open-url %U\nNoDisplay=true\nMimeType=x-scheme-handler/vscode;\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let apps = GioApps::new(Dirs {
        applications: vec![data],
        config_home: tmp.0.join("config"),
        config_dirs: Vec::new(),
        desktops: Vec::new(),
    });
    let scheme = MimeType::parse("x-scheme-handler/vscode").unwrap_or_else(|e| panic!("{e}"));
    let got = apps
        .default_for(&scheme)
        .map(|t| t.map(|e| e.id.to_string()));
    assert_eq!(got, Ok(Some("com.example.code-url-handler".to_owned())));
    // A hidden entry is not offered as an ordinary handler, and not for another kind of type.
    assert_eq!(apps.handlers_for(&scheme).map(|v| v.len()), Ok(0));
    let text = MimeType::parse("text/plain").unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        apps.default_for(&text).map(|t| t.map(|e| e.id.to_string())),
        Ok(Some("com.example.code".to_owned()))
    );
}
