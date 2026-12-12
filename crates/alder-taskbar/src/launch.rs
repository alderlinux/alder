//! Pins and launching: reading the user's pinned apps and starting an app. Edge code; the decision
//! to launch is the model's (`ClickAction::Launch`).

use alder_shell_model::AppId;
use gtk::gdk;
use gtk::prelude::*;
use gtk4 as gtk;

pub fn desktop_info(app: &AppId) -> Option<gio_unix::DesktopAppInfo> {
    gio_unix::DesktopAppInfo::new(&format!("{}.desktop", app.as_str())).or_else(|| {
        gio_unix::DesktopAppInfo::new(&format!("{}.desktop", app.as_str().to_lowercase()))
    })
}

pub fn pins() -> Vec<AppId> {
    alder_shell_model::launcher::pins(std::env::var("ALDER_PINS").ok().as_deref())
        .iter()
        .map(|s| AppId::new(s))
        .filter(|a| desktop_info(a).is_some())
        .collect()
}

pub fn launch(app: &AppId) {
    let Some(info) = desktop_info(app) else {
        tracing::warn!("launch {app}: no desktop file");
        return;
    };
    let ctx = gdk::Display::default().map(|d| d.app_launch_context());
    if let Err(e) = info.launch(&[], ctx.as_ref()) {
        tracing::warn!("launch {app}: {e}");
    }
}
