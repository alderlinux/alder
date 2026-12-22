//! Resolve both Overview and Apps through the same catalogue and shared launcher.
use alder_apps::{
    Apps,
    door::DoorApp,
    open::{self, OpenLabel, Snapshot, Target},
};
use alder_apps_gio::{Dirs, GioApps, GioLauncher};
use alder_proc::GroveKey;
use groves_core::{kernel::GroveName, port::Groves};
use libadwaita::{gio, glib};

fn launch(
    key: Option<&GroveKey>,
    apps: &Snapshot,
    launcher: &dyn open::Launcher,
    port: &dyn Groves,
) -> Result<(), String> {
    let (target, label) = if let Some(key) = key {
        let name =
            GroveName::parse(key.as_str()).map_err(|e| format!("Invalid grove name: {e:?}"))?;
        (Target::Grove(name), OpenLabel::Groves)
    } else {
        (Target::App(DoorApp::Groves.app_id()), OpenLabel::Open)
    };
    let offer = open::offers(&target, apps, &[])
        .into_iter()
        .find(|o| o.label == label)
        .ok_or("Groves is not installed")?;
    let steps =
        open::plan(&offer, apps, &[]).map_err(|e| format!("Groves is unavailable: {e:?}"))?;
    open::run(&steps, port, launcher).map_err(|e| e.to_string())
}

pub fn open(key: Option<GroveKey>) {
    let token = alder_ui::activation_token();
    glib::spawn_future_local(async move {
        let result = gio::spawn_blocking(move || {
            let apps = GioApps::new(Dirs::from_environment())
                .list()
                .map_err(|e| format!("Cannot read installed applications: {e}"))?;
            launch(
                key.as_ref(),
                &Snapshot {
                    apps,
                    ..Snapshot::default()
                },
                &GioLauncher::new(move || token.clone()),
                &crate::link::client().map_err(|e| format!("Groves is unreachable: {e:?}"))?,
            )
        })
        .await;
        match result {
            Ok(Ok(())) => (),
            Ok(Err(error)) => tracing::warn!(%error,"could not open Groves"),
            Err(_) => tracing::warn!("Groves launcher stopped"),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use alder_apps::{
        AppEntry,
        door::Door,
        open::{FakeLauncher, Launch},
    };

    #[test]
    fn named_open_preserves_the_door_and_generic_open_activates() {
        let mut apps = Snapshot::default();
        let launcher = FakeLauncher::new();
        let port = groves_core::fake::FakeGroves::unavailable();
        let key = GroveKey::new("rust");
        assert!(launch(Some(&key), &apps, &launcher, &port).is_err());
        let id = DoorApp::Groves.app_id();
        apps.apps.push(AppEntry::new(id.clone(), "Groves"));
        launch(None, &apps, &launcher, &port).unwrap();
        launch(Some(&key), &apps, &launcher, &port).unwrap();
        assert_eq!(
            launcher.launched(),
            [
                Launch::Activate(id),
                Launch::Door(Door::Groves(GroveName::parse("rust").unwrap()))
            ]
        );
    }
}
