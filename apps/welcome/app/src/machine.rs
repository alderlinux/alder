//! What Welcome asks of the machine: which apps are installed, whether there is a network, the
//! switch in the configuration, and the launches of "Start here". Each is a small function over a
//! port or a GIO object; the decisions are the model's.

use alder_apps::door::{Door, SettingsPage};
use alder_apps::open::{Launch, LaunchError, Launcher};
use alder_config::{ConfigStore, Value};
use alder_domain::AppId;
use alder_welcome_model::{
    AppKey, Environment, SCHEMA, SHOW_AT_SIGN_IN, StartRow, Status, app_status, is_low_battery,
    recorded_preinstalled,
};
use libadwaita::gio;
use libadwaita::gio::prelude::*;
use libadwaita::glib;
use std::path::Path;

const DBUS_PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const UPOWER_BUS: &str = "org.freedesktop.UPower";
const UPOWER_PATH: &str = "/org/freedesktop/UPower";
const UPOWER_DISPLAY_PATH: &str = "/org/freedesktop/UPower/devices/DisplayDevice";
const UPOWER_DEVICE_IFACE: &str = "org.freedesktop.UPower.Device";
const UPOWER_TIMEOUT_MS: i32 = 2_000;

/// Stamp written by `/usr/libexec/alder-flatpak-preinstall` once all default Flatpaks have been
/// installed (or recorded as removed by the user).
const FLATPAK_PREINSTALL_STAMP: &str = "/var/lib/alder/flatpak-preinstalled";
/// System Flatpak OSTree repo config holding `core.xa.preinstalled`.
const FLATPAK_REPO_CONFIG: &str = "/var/lib/flatpak/repo/config";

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

/// How one app stands now. Delegates the decision to `alder_welcome_model::app_status` using the
/// machine's live connectivity, battery, and preinstall-removal state (#1441).
pub fn status(key: AppKey, network_up: bool, metered: bool, low_battery: bool) -> Status {
    app_status(
        key,
        installed(key).is_some(),
        Environment {
            network_up,
            metered,
            low_battery,
            removed: removed(key),
        },
    )
}

/// Whether this app was already preinstalled and later removed by the user, so the first-run unit
/// will not install it again.
pub fn removed(key: AppKey) -> bool {
    removed_at(
        key,
        Path::new(FLATPAK_PREINSTALL_STAMP),
        Path::new(FLATPAK_REPO_CONFIG),
    )
}

fn removed_at(key: AppKey, stamp_path: &Path, repo_config_path: &Path) -> bool {
    match key {
        AppKey::Terminal => false,
        AppKey::Chrome => {
            stamp_path.is_file()
                || std::fs::read_to_string(repo_config_path)
                    .ok()
                    .is_some_and(|cfg| recorded_preinstalled(&cfg, "com.google.Chrome"))
        }
        AppKey::VsCode => std::fs::read_to_string(repo_config_path)
            .ok()
            .is_some_and(|cfg| recorded_preinstalled(&cfg, "com.visualstudio.code")),
    }
}

fn upower_property(
    conn: &gio::DBusConnection,
    path: &str,
    iface: &str,
    prop: &str,
) -> Option<glib::Variant> {
    let reply = conn
        .call_sync(
            Some(UPOWER_BUS),
            path,
            DBUS_PROPERTIES,
            "Get",
            Some(&(iface, prop).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            UPOWER_TIMEOUT_MS,
            gio::Cancellable::NONE,
        )
        .ok()?;
    reply.child_value(0).as_variant()
}

/// Whether the machine is on battery below 40% (`/usr/libexec/alder-download-rules`).
/// Returns `false` when the system bus or UPower is unavailable, matching the download rules.
pub fn low_battery() -> bool {
    let Ok(conn) = gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE) else {
        return false;
    };
    let on_battery =
        upower_property(&conn, UPOWER_PATH, UPOWER_BUS, "OnBattery").and_then(|v| v.get::<bool>());
    let percentage = if on_battery == Some(true) {
        upower_property(
            &conn,
            UPOWER_DISPLAY_PATH,
            UPOWER_DEVICE_IFACE,
            "Percentage",
        )
        .and_then(|v| v.get::<f64>())
    } else {
        None
    };
    is_low_battery(on_battery, percentage)
}

/// Watches UPower property changes on the system bus so plugging or unplugging power updates
/// Welcome live. Returns `None` gracefully when the system bus is unavailable.
pub fn watch_power(
    on_change: impl Fn() + 'static,
) -> Option<(gio::DBusConnection, gio::SignalSubscription)> {
    let conn = gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE).ok()?;
    let sub = conn.subscribe_to_signal(
        Some(UPOWER_BUS),
        Some(DBUS_PROPERTIES),
        Some("PropertiesChanged"),
        None,
        None,
        gio::DBusSignalFlags::NONE,
        move |_| on_change(),
    );
    Some((conn, sub))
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

    #[test]
    fn removed_detects_flatpak_preinstall_stamp_and_repo_record() -> std::io::Result<()> {
        let base =
            std::env::temp_dir().join(format!("alder-welcome-removed-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base)?;
        let stamp = base.join("flatpak-preinstalled");
        let repo_cfg = base.join("config");

        // Neither stamp nor repo record exists: nothing is considered removed.
        assert!(!removed_at(AppKey::Chrome, &stamp, &repo_cfg));
        assert!(!removed_at(AppKey::VsCode, &stamp, &repo_cfg));
        assert!(!removed_at(AppKey::Terminal, &stamp, &repo_cfg));

        // Stamp present: Chrome was preinstalled once and won't be auto-reinstalled;
        // native VS Code is governed by alder-vscode-sync, not the Flatpak preinstall stamp.
        std::fs::write(&stamp, "deadbeef\n")?;
        assert!(removed_at(AppKey::Chrome, &stamp, &repo_cfg));
        assert!(!removed_at(AppKey::VsCode, &stamp, &repo_cfg));
        assert!(!removed_at(AppKey::Terminal, &stamp, &repo_cfg));

        // Without the stamp, an explicit core.xa.preinstalled entry still marks the app removed.
        std::fs::remove_file(&stamp)?;
        std::fs::write(
            &repo_cfg,
            "[core]\nxa.preinstalled=app/com.google.Chrome/x86_64/stable;\n",
        )?;
        assert!(removed_at(AppKey::Chrome, &stamp, &repo_cfg));
        assert!(!removed_at(AppKey::VsCode, &stamp, &repo_cfg));

        let _ = std::fs::remove_dir_all(&base);
        Ok(())
    }
}
