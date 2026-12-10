//! Pins and launching: reading the user's pinned apps and starting an app. Edge code; the decision
//! to launch is the model's (`ClickAction::Launch`).

use alder_shell_model::AppId;
use gtk::gdk;
use gtk::prelude::*;
use gtk4 as gtk;

/// What a fresh session pins, in order: Files, the terminal, Settings. Only those that are
/// installed are shown. `$ALDER_PINS` (comma separated desktop ids) overrides, until the pins live
/// in Settings.
const DEFAULT_PINS: &[&str] = &["org.gnome.Nautilus", "org.kde.konsole", "systemsettings"];

pub fn desktop_info(app: &AppId) -> Option<gio_unix::DesktopAppInfo> {
    gio_unix::DesktopAppInfo::new(&format!("{}.desktop", app.as_str())).or_else(|| {
        gio_unix::DesktopAppInfo::new(&format!("{}.desktop", app.as_str().to_lowercase()))
    })
}

pub fn pins() -> Vec<AppId> {
    let from_env = std::env::var("ALDER_PINS").ok();
    let ids: Vec<&str> = match &from_env {
        Some(s) => s
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect(),
        None => DEFAULT_PINS.to_vec(),
    };
    ids.into_iter()
        .map(AppId::new)
        .filter(|a| desktop_info(a).is_some())
        .collect()
}

pub fn launch(app: &AppId) {
    let Some(info) = desktop_info(app) else {
        eprintln!("launch {app}: no desktop file");
        return;
    };
    let ctx = gdk::Display::default().map(|d| d.app_launch_context());
    if let Err(e) = info.launch(&[], ctx.as_ref()) {
        eprintln!("launch {app}: {e}");
    }
}
