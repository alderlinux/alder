//! Where the launcher's entries come from: desktop files, System Settings' pages, files in the
//! home directory, and KWin's window list. Edge code; it only collects. What a query finds is
//! `alder_shell_model::launcher`.

use alder_apps::{Apps as AppsPort, IconName, Origin};
use alder_domain::quantity::{self, Form, Timestamp};
use groves_core::port::GroveInfo;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use alder_shell_model::launcher::{Category, Entry, GridApp, Kind};
use alder_shell_model::{Desktops, WindowList};
use gtk::gio;
use gtk::prelude::*;
use gtk4 as gtk;

/// What the desktop files gave: the entries, the grid's apps, and each app's icon.
#[derive(Default)]
pub struct Apps {
    pub entries: Vec<Entry>,
    pub grid: Vec<GridApp>,
    pub icons: HashMap<String, gio::Icon>,
    /// The ids of the terminal emulators, whose windows the start page draws as a glyph.
    pub terminals: HashSet<String>,
}

/// Words people type for a System Settings page that its own name does not contain. The mockup's
/// "Text & Fonts" is Alder Settings' page (issue 148); until it exists, KDE's page answers to it.
fn page_aliases(id: &str) -> &'static [&'static str] {
    match id.trim_end_matches(".desktop") {
        "kcm_fonts" => &["text", "text & fonts", "typography", "font size"],
        "kcm_colors" | "kcm_lookandfeel" => &["appearance", "theme", "dark mode"],
        "kcm_nightlight" | "kcm_nightcolor" => &["night", "warm", "blue light"],
        _ => &[],
    }
}

/// A desktop entry's icon for GTK: a path is a file icon, anything else a themed one.
fn gicon(icon: &IconName) -> gio::Icon {
    let name = icon.as_str();
    if name.starts_with('/') {
        gio::FileIcon::new(&gio::File::for_path(name)).upcast()
    } else {
        gio::ThemedIcon::new(name).upcast()
    }
}

/// The app that opens the settings module `module`.
fn page_owner(module: &str) -> &'static str {
    match alder_apps::door::settings_page_for(module) {
        Some(_) => "Settings",
        None => "System Settings",
    }
}

/// Apps and System Settings pages, from the `Apps` port. A page is a `kcm_*` entry; it opens with
/// its own `Exec`. Keys are `<id>.desktop`, as the launcher has always kept them.
pub fn apps(pins: &[String], source: &dyn AppsPort, groves: &[GroveInfo]) -> Apps {
    let mut out = Apps::default();
    let Ok(list) = source.list() else {
        return out;
    };
    for app in list {
        let short = app.id.as_str().to_owned();
        let id = format!("{short}.desktop");
        let is_page = short.starts_with("kcm_");
        if !is_page && !app.shown {
            continue;
        }
        let mut keywords = app.keywords.clone();
        keywords.extend(app.generic_name.clone());
        keywords.push(short.clone());
        keywords.extend(page_aliases(&id).iter().map(|k| (*k).to_owned()));
        if app
            .categories
            .iter()
            .any(|c| c.as_str() == "TerminalEmulator")
        {
            out.terminals.insert(id.clone());
        }
        if let Some(icon) = &app.icon {
            out.icons.insert(id.clone(), gicon(icon));
        }
        if is_page {
            let mut e = Entry::new(Kind::Setting, &id, &app.name);
            // Which window the row opens: ours where we have the page.
            e.detail = page_owner(&short).into();
            e.keywords = keywords;
            out.entries.push(e);
            continue;
        }
        let grove = match &app.origin {
            Origin::Grove(name) => Some(name.to_string()),
            Origin::Host | Origin::Flatpak => None,
        };
        let mut e = Entry::new(Kind::App, &id, &app.name);
        e.keywords = keywords;
        if let Some(name) = &grove {
            // The grove an app came from, where the mockup puts its chip.
            e.detail = name.clone();
            e.keywords.push(name.clone());
        }
        e.chip = crate::groves::chip_of_app(&app.origin, groves);
        e.trailing = "Open".into();
        let cats: Vec<&str> = app.categories.iter().map(String::as_str).collect();
        out.grid.push(GridApp {
            key: id,
            name: app.name,
            category: Category::of(&cats),
            pinned: pins.iter().any(|p| p == &short),
            from_grove: grove.is_some(),
            chip: e.chip.clone(),
        });
        out.entries.push(e);
    }
    out
}

/// Files and folders under `home`, at most `depth` levels down, without dot-files, newest first,
/// capped. A stand-in for a real index (the choice is open): enough to find what was just worked
/// on. Runs off the main thread.
pub fn scan_files(home: &Path, depth: usize, cap: usize) -> Vec<(PathBuf, SystemTime, bool)> {
    let mut found = Vec::new();
    let mut stack = vec![(home.to_path_buf(), 0usize)];
    while let Some((dir, d)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for ent in rd.flatten() {
            let name = ent.file_name();
            if name.to_string_lossy().starts_with('.') {
                continue;
            }
            let Ok(meta) = ent.metadata() else { continue };
            let is_dir = meta.is_dir();
            let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            if is_dir && d < depth {
                stack.push((ent.path(), d + 1));
            }
            found.push((ent.path(), modified, is_dir));
        }
        if found.len() > cap * 8 {
            break;
        }
    }
    found.sort_by_key(|f| std::cmp::Reverse(f.1));
    found.truncate(cap);
    found
}

/// "Edited 12 min ago" and friends. `now` is passed in: this reads no clock. The rule is
/// `alder_domain::quantity::age`.
pub fn age(now: SystemTime, modified: SystemTime) -> String {
    let ms = |t: SystemTime| {
        let d = t.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
        Timestamp(u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
    };
    format!(
        "Edited {}",
        quantity::age(ms(now), ms(modified), Form::Compact)
    )
}

pub fn file_entry(
    home: &Path,
    path: &Path,
    now: SystemTime,
    modified: SystemTime,
    is_dir: bool,
) -> Entry {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let rel = path
        .parent()
        .and_then(|p| p.strip_prefix(home).ok())
        .map(|p| {
            p.components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join(" \u{203a} ")
        });
    let mut e = Entry::new(Kind::File, &path.to_string_lossy(), &name);
    e.detail = rel.unwrap_or_default();
    e.trailing = if is_dir {
        "Folder".into()
    } else {
        age(now, modified)
    };
    e
}

/// The desktop's recent files as entries, newest first as `recents` has them: files that are
/// gone are left out, as are folders and anything under a hidden folder.
pub fn recent_entries(
    home: &Path,
    recents: &[alder_fileops::Recent],
    now: SystemTime,
) -> Vec<Entry> {
    recents
        .iter()
        .filter(|r| r.present)
        .filter_map(|r| {
            let path = PathBuf::from(r.path.to_string());
            let hidden = path
                .components()
                .any(|c| c.as_os_str().to_string_lossy().starts_with('.'));
            if hidden || path.is_dir() {
                return None;
            }
            let at = SystemTime::UNIX_EPOCH + std::time::Duration::from_millis(r.opened.millis());
            Some(file_entry(home, &path, now, at, false))
        })
        .collect()
}

/// Open windows as entries: the title, the app and the workspace it is on.
pub fn windows(
    list: &WindowList,
    desktops: &Desktops,
    app_names: &HashMap<String, String>,
) -> Vec<Entry> {
    list.snapshot()
        .into_iter()
        .filter(|w| !w.state.skip_taskbar)
        .map(|w| {
            let app = app_names
                .get(w.app.as_str())
                .cloned()
                .unwrap_or_else(|| w.app.as_str().to_owned());
            let ws = w
                .desktops
                .iter()
                .next()
                .and_then(|id| desktops.ordered().into_iter().find(|d| d.id == *id))
                .map(|d| format!(" \u{b7} workspace {}", d.name))
                .unwrap_or_default();
            let mut e = Entry::new(
                Kind::Window,
                &w.id.to_string(),
                &alder_shell_model::launcher::document_name(&w.title, &app),
            );
            e.detail = format!("{app}{ws}");
            e.keywords = vec![app, w.app.as_str().to_owned()];
            e.trailing = "Open window".into();
            e.window = Some(w.id);
            e
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pages_row_names_the_window_it_opens() {
        assert_eq!(page_owner("kcm_pulseaudio"), "Settings");
        assert_eq!(page_owner("kcm_krunnersettings"), "System Settings");
    }
    use alder_apps::{AppEntry, FakeApps, GroveName};
    use alder_domain::AppId;

    fn recent(path: &str, opened: u64, present: bool) -> alder_fileops::Recent {
        alder_fileops::Recent {
            path: alder_fileops::Path::parse(path).unwrap_or_else(|_| panic!("a path")),
            opened: alder_fileops::Mtime::new(opened),
            app: AppId::new("editor"),
            present,
        }
    }

    #[test]
    fn recent_files_keep_their_order_and_leave_out_the_gone_and_the_hidden() {
        let home = Path::new("/home/u");
        let list = [
            recent("/home/u/notes/a.md", 3_000, true),
            recent("/home/u/notes/gone.md", 2_000, false),
            recent("/home/u/.cache/x.bin", 1_500, true),
            recent("/home/u/b.md", 1_000, true),
        ];
        let got = recent_entries(home, &list, SystemTime::UNIX_EPOCH);
        let names: Vec<&str> = got.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["a.md", "b.md"]);
        assert_eq!(got[0].key, "/home/u/notes/a.md");
        assert_eq!(got[0].detail, "notes");
    }

    fn app(id: &str, name: &str) -> AppEntry {
        AppEntry::new(AppId::new(id), name)
    }

    #[test]
    fn an_app_from_a_grove_is_in_from_groves_and_says_which() {
        let mut rust = app("code", "Code");
        rust.origin = Origin::Grove(GroveName::parse("rust").unwrap_or_else(|| panic!("a name")));
        let host = app("org.example.Notes", "Notes");
        let got = apps(&[], &FakeApps::with_entries(vec![rust, host]), &[]);
        let from_grove: Vec<(&str, bool)> = got
            .grid
            .iter()
            .map(|a| (a.name.as_str(), a.from_grove))
            .collect();
        assert_eq!(from_grove, [("Code", true), ("Notes", false)]);
        let code = got.entries.iter().find(|e| e.name == "Code");
        assert_eq!(code.map(|e| e.detail.as_str()), Some("rust"));
        assert_eq!(code.map(|e| e.key.as_str()), Some("code.desktop"));
    }

    #[test]
    fn only_matching_exports_share_the_search_chip_without_changing_the_tile_key() {
        use alder_shell_model::launcher::{GroveChip, grid};
        use groves_core::port::Row;
        let info = GroveInfo::from_row(
            &Row {
                name: "rust".into(),
                image: "fedora".into(),
                state: "stopped".into(),
                updates: -1,
                is_default: false,
            },
            Path::new("/home/u/Groves"),
        )
        .unwrap();
        let export = |id, name| {
            let mut entry = app(id, "Builder");
            entry.origin = Origin::Grove(GroveName::parse(name).unwrap());
            entry
        };
        let mut flatpak = app("org.example.Builder", "Builder");
        flatpak.origin = Origin::Flatpak;
        let source = FakeApps::with_entries(vec![
            app("host", "Builder"),
            flatpak,
            export("other", "rust-next"),
            export("code", "rust"),
        ]);
        let got = apps(&[], &source, &[info]);
        let expected = GroveChip {
            name: "rust".into(),
            monogram: 'R',
            dye: alder_view::Dye::Fen,
        };
        assert_eq!(got.grid.len(), 4);
        for tile in &got.grid {
            let result = got.entries.iter().find(|e| e.key == tile.key).unwrap();
            assert_eq!(tile.chip, result.chip);
            assert_eq!(
                tile.chip.as_ref(),
                (tile.key == "code.desktop").then_some(&expected)
            );
        }
        let exports = grid(&got.grid, Category::Groves, "");
        assert_eq!(
            exports.iter().map(|a| a.key.as_str()).collect::<Vec<_>>(),
            ["code.desktop", "other.desktop"]
        );
        let unresolved = apps(&[], &source, &[]);
        assert!(unresolved.grid.iter().all(|a| a.chip.is_none()));
    }

    #[test]
    fn hidden_apps_are_left_out_but_settings_pages_stay() {
        let mut hidden = app("helper", "Helper");
        hidden.shown = false;
        let mut page = app("kcm_fonts", "Fonts");
        page.shown = false;
        let got = apps(&[], &FakeApps::with_entries(vec![hidden, page]), &[]);
        assert!(got.grid.is_empty());
        assert_eq!(got.entries.len(), 1);
        assert_eq!(got.entries[0].kind, Kind::Setting);
        assert!(got.entries[0].keywords.iter().any(|k| k == "typography"));
    }

    #[test]
    fn pins_are_matched_by_the_id_without_the_suffix() {
        let got = apps(
            &["org.example.Notes".to_owned()],
            &FakeApps::with_entries(vec![app("org.example.Notes", "Notes")]),
            &[],
        );
        assert!(got.grid[0].pinned);
    }
}
