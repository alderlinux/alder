//! What Welcome asks of the machine: which apps are installed, whether there is a network, the
//! switch in the configuration, and the launches of "Start here". Each is a small function over a
//! port or a GIO object; the decisions are the model's.

use alder_apps::door::{Door, SettingsPage};
use alder_apps::open::{Launch, LaunchError, Launcher};
use alder_config::{ConfigStore, Value};
use alder_domain::AppId;
use alder_welcome_model::{AppKey, SCHEMA, SHOW_AT_SIGN_IN, StartRow, Status, Why};
use libadwaita::gio;
use libadwaita::gio::prelude::*;

/// The desktop ids that stand for an app on this machine, in preference order. Terminal is the
/// image's own; VS Code is installed natively (`code.desktop`) with the older Flatpak accepted as
/// a fallback; Chrome is a Flatpak that the first run fetches.
fn desktop_ids(key: AppKey) -> &'static [&'static str] {
    match key {
        AppKey::Terminal => &["dev.alderlinux.Terminal", "org.alder.TerminalSystem"],
        AppKey::VsCode => &["code", "com.visualstudio.code"],
        AppKey::Chrome => &["com.google.Chrome"],
    }
}

/// The installed app's desktop entry, if the machine has one.
pub fn installed(key: AppKey) -> Option<gio::AppInfo> {
    let all = gio::AppInfo::all();
    desktop_ids(key).iter().find_map(|want| {
        all.iter()
            .find(|info| {
                info.id()
                    .is_some_and(|id| id.strip_suffix(".desktop") == Some(*want))
            })
            .cloned()
    })
}

/// How one app stands now. An app that is not installed is on its way from Flathub when there is
/// an unmetered network (the first-run unit keeps trying), and waits for one when there is not.
pub fn status(key: AppKey, network_up: bool, metered: bool) -> Status {
    if installed(key).is_some() {
        Status::Ready
    } else if key == AppKey::Terminal {
        // The terminal is the image's own, not a download: it is not "installing".
        Status::Waiting(Why::Queued)
    } else if !network_up {
        Status::Waiting(Why::NoNetwork)
    } else if metered {
        Status::Waiting(Why::Metered)
    } else {
        Status::Installing { done: 0, total: 0 }
    }
}

/// Whether the network is there.
pub fn network_up() -> bool {
    gio::NetworkMonitor::default().is_network_available()
}

/// Whether the connection is one to spare. NetworkManager's answer, as the download rules of the
/// image read it (`/usr/libexec/alder-download-rules`).
pub fn network_metered() -> bool {
    gio::NetworkMonitor::default().is_network_metered()
}

/// The version line of the running system, from `os-release(5)`. Empty when neither file can be
/// read.
pub fn version_line() -> String {
    ["/etc/os-release", "/usr/lib/os-release"]
        .iter()
        .find_map(|path| std::fs::read_to_string(path).ok())
        .map_or_else(String::new, |text| alder_welcome_model::version_line(&text))
}

/// The switch, as the configuration has it.
pub fn show_at_sign_in(store: &alder_config_gio::Store) -> bool {
    store.get(&SCHEMA).0.bool(&SHOW_AT_SIGN_IN)
}

/// Remember the switch; false if it could not be written.
pub fn write_show(store: &alder_config_gio::Store, on: bool) -> bool {
    store
        .set(&SCHEMA, &SHOW_AT_SIGN_IN, Value::Bool(on))
        .inspect_err(|e| tracing::warn!("could not remember the switch: {e:?}"))
        .is_ok()
}

/// What a row of "Start here" starts.
fn launch_for(row: StartRow) -> Option<Launch> {
    Some(match row {
        // Opened in the window itself: the restore dialog.
        StartRow::Restore => return None,
        StartRow::Find => Launch::Activate(AppId::new("dev.alderlinux.Launcher")),
        StartRow::Grove => Launch::Action {
            app: AppId::new("dev.alderlinux.Groves"),
            action: "NewGrove".to_owned(),
        },
        StartRow::MoreApps => Launch::Activate(AppId::new("io.github.kolunmi.Bazaar")),
        StartRow::Appearance => Launch::Door(Door::Settings(SettingsPage::parse("appearance")?)),
    })
}

/// Open Groves, from a restore that left a grove failed: its card has Try again.
pub fn open_groves(launcher: &dyn Launcher) {
    if let Err(e) = launcher.launch(&Launch::Activate(AppId::new("dev.alderlinux.Groves"))) {
        tracing::warn!("could not open Groves: {e}");
    }
}

/// Open the thing a row names. A failure is logged and the window stays as it is.
pub fn open(launcher: &dyn Launcher, row: StartRow) {
    let Some(what) = launch_for(row) else {
        return;
    };
    match launcher.launch(&what) {
        Ok(()) => {}
        // Alder Settings is not in the image yet (#213): until it is, "Make it yours" opens
        // KDE's Colors page, which holds light or dark and the accent. A tap must never do nothing.
        Err(LaunchError::NotInstalled(_)) if row == StartRow::Appearance => {
            let page = Launch::Activate(AppId::new(APPEARANCE_FALLBACK));
            if let Err(e) = launcher.launch(&page) {
                tracing::warn!("could not open {row:?}: {e}");
            }
        }
        Err(e) => tracing::warn!("could not open {row:?}: {e}"),
    }
}

/// The KDE settings module that stands in for Settings' Appearance page.
const APPEARANCE_FALLBACK: &str = "kcm_colors";

#[cfg(test)]
mod tests {
    use super::*;
    use alder_apps::open::FakeLauncher;

    #[test]
    fn vscode_recognises_native_desktop_id_and_flatpak_fallback() {
        assert_eq!(
            desktop_ids(AppKey::VsCode),
            &["code", "com.visualstudio.code"]
        );
    }

    #[test]
    fn every_row_but_restore_launches_something() {
        for row in StartRow::ALL {
            assert_eq!(
                launch_for(row).is_some(),
                row != StartRow::Restore,
                "{row:?}"
            );
        }
    }

    #[test]
    fn make_it_yours_falls_back_to_the_colors_page_without_alder_settings() {
        let fake = FakeLauncher::default();
        fake.fail_next(LaunchError::NotInstalled(AppId::new(
            "dev.alderlinux.Settings",
        )));
        open(&fake, StartRow::Appearance);
        assert_eq!(
            fake.launched(),
            vec![Launch::Activate(AppId::new("kcm_colors"))]
        );
    }

    #[test]
    fn make_it_yours_opens_settings_when_it_is_there() {
        let fake = FakeLauncher::default();
        open(&fake, StartRow::Appearance);
        assert_eq!(fake.launched().len(), 1);
    }

    #[test]
    fn a_row_is_opened_through_the_launcher() {
        let fake = FakeLauncher::default();
        open(&fake, StartRow::Grove);
        assert_eq!(
            fake.launched(),
            vec![Launch::Action {
                app: AppId::new("dev.alderlinux.Groves"),
                action: "NewGrove".to_owned()
            }]
        );
    }
}
