//! Ambient active-grove pill beside the workspace pager (`design/mockups/v4/01-desktop-dark.png`,
//! `#1544`): shows `[monogram] <name> ●` whenever the focused window runs inside a grove.

use std::collections::HashMap;
use std::path::Path;

use alder_apps::{Apps, Origin};
use alder_apps_gio::{Dirs, GioApps};
use alder_shell_model::{AppId, Window};
use alder_view::Dye;
use groves_client::GroveClient;
use groves_core::curated::Tile;
use groves_core::location::Roots;
use groves_core::port::{GroveInfo, GroveState, Groves};
use gtk::{gio, glib};
use gtk4 as gtk;

use crate::{Shared, bar};

/// What the taskbar's ambient grove pill displays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActiveGrove {
    pub name: String,
    pub monogram: char,
    pub dye: Dye,
    pub running: bool,
}

/// Cached grove metadata and app-to-grove origins loaded asynchronously off the main loop.
#[derive(Clone, Debug, Default)]
pub struct GroveIndex {
    pub app_groves: HashMap<AppId, String>,
    pub groves: Vec<GroveInfo>,
}

fn dye(tile: Tile) -> Dye {
    match tile {
        Tile::Ochre => Dye::Ochre,
        Tile::Fen => Dye::Fen,
        Tile::Slate => Dye::Slate,
        Tile::Clay => Dye::Clay,
        Tile::Moss => Dye::Moss,
        Tile::Heather => Dye::Heather,
    }
}

/// Extract a leading grove name from a window title that follows Alder's grove title formats
/// (for example `"rust · cargo test"`, `"[rust] ~/Projects"`, `"[rust alder]$ ..."`,
/// `"rust — Editor"`), matching only against known groves.
fn grove_name_from_title<'a>(title: &str, groves: &'a [GroveInfo]) -> Option<&'a GroveInfo> {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return None;
    }
    let candidate = if let Some(rest) = trimmed.strip_prefix('[') {
        rest.split(|c: char| c == ']' || c.is_whitespace())
            .next()
            .unwrap_or_default()
    } else if let Some((head, _)) = trimmed
        .split_once(" \u{b7} ")
        .or_else(|| trimmed.split_once(" \u{2014} "))
        .or_else(|| trimmed.split_once(" - "))
        .or_else(|| trimmed.split_once(": "))
    {
        head.trim()
    } else {
        return None;
    };
    groves.iter().find(|g| g.name.as_str() == candidate)
}

/// Resolve the active grove for the currently focused window, if any.
///
/// Exported grove apps (`Origin::Grove(name)`) match directly by app id; host apps such as
/// Terminal or Editor match when their window title carries a known grove prefix.
pub fn resolve(focused: Option<&Window>, index: &GroveIndex) -> Option<ActiveGrove> {
    let win = focused?;
    if let Some(name) = index.app_groves.get(&win.app) {
        if let Some(info) = index.groves.iter().find(|g| g.name.as_str() == name) {
            return Some(ActiveGrove {
                name: info.name.as_str().to_owned(),
                monogram: info.monogram,
                dye: dye(info.dye),
                running: info.state == GroveState::Running,
            });
        }
        let monogram = name
            .chars()
            .find(char::is_ascii_alphanumeric)
            .map_or('G', |c| c.to_ascii_uppercase());
        return Some(ActiveGrove {
            name: name.clone(),
            monogram,
            dye: Dye::Slate,
            running: true,
        });
    }
    grove_name_from_title(&win.title, &index.groves).map(|info| ActiveGrove {
        name: info.name.as_str().to_owned(),
        monogram: info.monogram,
        dye: dye(info.dye),
        running: info.state == GroveState::Running,
    })
}

fn load_index(home: &Path) -> GroveIndex {
    let app_groves: HashMap<AppId, String> = GioApps::new(Dirs::from_environment())
        .list()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|entry| match entry.origin {
            Origin::Grove(name) => Some((entry.id, name.as_str().to_owned())),
            Origin::Host | Origin::Flatpak => None,
        })
        .collect();
    let roots = Roots {
        home: home.to_path_buf(),
        groves: home.join("Groves"),
    };
    let groves = GroveClient::connect(roots)
        .ok()
        .and_then(|c| c.with_timeout(500).list().ok())
        .unwrap_or_default();
    GroveIndex { app_groves, groves }
}

/// Fetch grove metadata off the main thread and refresh the bar when it arrives.
pub fn refresh_async(shared: &Shared) {
    let shared = shared.clone();
    alder_ui::tasks::spawn_local(async move {
        let home = glib::home_dir();
        if let Ok(index) = alder_ui::tasks::spawn_blocking(move || load_index(&home)).await {
            shared.borrow_mut().groves = index;
            bar::refresh(&shared);
        }
    });
}

/// Load grove metadata at startup and re-read whenever Groves announces a change on the bus.
pub fn watch(shared: &Shared) {
    refresh_async(shared);
    let Ok(conn) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else {
        return;
    };
    let s = shared.clone();
    let sub = conn.subscribe_to_signal(
        Some("dev.alderlinux.Groves1"),
        Some("dev.alderlinux.Groves1"),
        Some("Changed"),
        None,
        None,
        gio::DBusSignalFlags::NONE,
        move |_| refresh_async(&s),
    );
    std::mem::forget(sub);
}

#[cfg(test)]
mod tests {
    use super::*;
    use alder_shell_model::{Epoch, WindowId};
    use groves_core::fake::FakeGroves;
    use groves_core::port::Row;

    fn sample_groves() -> Vec<GroveInfo> {
        FakeGroves::new(
            "/home/u/Groves",
            &[
                Row {
                    name: "rust".into(),
                    image: "fedora".into(),
                    state: "running".into(),
                    updates: -1,
                    is_default: true,
                },
                Row {
                    name: "work".into(),
                    image: "ubuntu".into(),
                    state: "stopped".into(),
                    updates: -1,
                    is_default: false,
                },
            ],
        )
        .list()
        .unwrap()
    }

    fn window(app: &str, title: &str) -> Window {
        let mut w = Window::new(WindowId::new(Epoch::new(1), 1), AppId::new(app));
        w.title = title.to_owned();
        w
    }

    #[test]
    fn exported_grove_app_resolves_to_its_grove_pill() {
        let mut index = GroveIndex {
            app_groves: HashMap::new(),
            groves: sample_groves(),
        };
        index
            .app_groves
            .insert(AppId::new("rust-code"), "rust".to_owned());
        let w = window("rust-code", "main.rs - Visual Studio Code");
        let got = resolve(Some(&w), &index).unwrap();
        assert_eq!(got.name, "rust");
        assert_eq!(got.monogram, index.groves[0].monogram);
        assert!(got.running);
    }

    #[test]
    fn host_terminal_in_known_grove_resolves_from_title() {
        let index = GroveIndex {
            app_groves: HashMap::new(),
            groves: sample_groves(),
        };
        let w = window("dev.alderlinux.Terminal", "rust \u{b7} cargo test");
        let got = resolve(Some(&w), &index).unwrap();
        assert_eq!(got.name, "rust");
        assert_eq!(got.monogram, index.groves[0].monogram);
        assert!(got.running);

        let bracketed = window("dev.alderlinux.Terminal", "[work] ~/Projects");
        let got = resolve(Some(&bracketed), &index).unwrap();
        assert_eq!(got.name, "work");
        assert!(!got.running);
    }

    #[test]
    fn host_window_outside_grove_shows_no_pill() {
        let index = GroveIndex {
            app_groves: HashMap::new(),
            groves: sample_groves(),
        };
        let w = window("dev.alderlinux.Files", "Home");
        assert_eq!(resolve(Some(&w), &index), None);
        let unknown = window("dev.alderlinux.Terminal", "notes \u{b7} vim");
        assert_eq!(resolve(Some(&unknown), &index), None);
        assert_eq!(resolve(None, &index), None);
    }
}
