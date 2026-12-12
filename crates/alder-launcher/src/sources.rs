//! Where the launcher's entries come from: desktop files, System Settings' pages, files in the
//! home directory, and KWin's window list. Edge code; it only collects. What a query finds is
//! `alder_shell_model::launcher`.

use alder_domain::quantity::{self, Form, Timestamp};
use std::collections::HashMap;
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

/// Apps and System Settings pages. A page is a `kcm_*.desktop` file; it opens with its own `Exec`.
pub fn apps(pins: &[String]) -> Apps {
    let mut out = Apps::default();
    for info in gio::AppInfo::all() {
        let Some(id) = info.id().map(|s| s.to_string()) else {
            continue;
        };
        let desktop = gio_unix::DesktopAppInfo::new(&id);
        let name = info.display_name().to_string();
        let is_page = id.starts_with("kcm_");
        if !is_page && !info.should_show() {
            continue;
        }
        let mut keywords: Vec<String> = Vec::new();
        let mut cats: Vec<String> = Vec::new();
        if let Some(d) = &desktop {
            keywords.extend(d.keywords().iter().map(|k| k.to_string()));
            if let Some(g) = d.generic_name() {
                keywords.push(g.to_string());
            }
            if let Some(c) = d.categories() {
                cats = c
                    .split(';')
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect();
            }
        }
        keywords.push(id.trim_end_matches(".desktop").to_owned());
        keywords.extend(page_aliases(&id).iter().map(|k| (*k).to_owned()));
        if let Some(icon) = info.icon() {
            out.icons.insert(id.clone(), icon);
        }
        if is_page {
            let mut e = Entry::new(Kind::Setting, &id, &name);
            e.detail = "System Settings".into();
            e.keywords = keywords;
            out.entries.push(e);
            continue;
        }
        let mut e = Entry::new(Kind::App, &id, &name);
        e.keywords = keywords;
        e.trailing = "Open".into();
        out.entries.push(e);
        let cat_refs: Vec<&str> = cats.iter().map(String::as_str).collect();
        let short = id.trim_end_matches(".desktop");
        out.grid.push(GridApp {
            key: id.clone(),
            name,
            category: Category::of(&cat_refs),
            pinned: pins.iter().any(|p| p == short),
            from_grove: false,
        });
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
    found.sort_by(|a, b| b.1.cmp(&a.1));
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
