//! Pins and launching: reading the user's pinned apps and starting an app. Edge code; the decision
//! to launch is the model's (`ClickAction::Launch`).

use alder_apps::open::{Launch, LaunchError, Launcher};
use alder_apps_gio::GioLauncher;
use alder_shell_model::AppId;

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

/// Starts (or raises) the app through the launcher port. A window's app id is sometimes the
/// desktop entry's id in lower case, so that is tried second.
pub fn launch(app: &AppId) {
    let launcher = GioLauncher::new(alder_ui::activation_token);
    let first = Launch::Activate(app.clone());
    match launcher.launch(&first) {
        Ok(()) => {}
        Err(LaunchError::NotInstalled(_)) => {
            let lower = Launch::Activate(AppId::new(&app.as_str().to_lowercase()));
            if let Err(e) = launcher.launch(&lower) {
                tracing::warn!("launch {app}: {e}");
            }
        }
        Err(e) => tracing::warn!("launch {app}: {e}"),
    }
}
