//! The groves the launcher offers (`08e`): a row per grove and, for each, the handoffs of
//! `alder_apps::open` ("Open in Terminal", "Open in VS Code", "Show in Files"). Edge code: it asks
//! Groves over D-Bus, reads what is installed, and hands plain values to the model.

use std::collections::HashMap;
use std::path::Path;

use alder_apps::open::{EntryKind, Offer, OpenProvider, PathTarget, Snapshot, Target, entry_id};
use alder_apps::{Apps, Origin};
use alder_command::Provider;
use alder_shell_model::launcher::{Entry, GroveChip, Kind};
use alder_view::Dye;
use groves_core::curated::Tile;
use groves_core::location::Roots;
use groves_core::port::{GroveInfo, GroveState, Groves};

/// What Groves and the app list gave, ready for the launcher.
#[derive(Default)]
pub struct GroveRows {
    pub entries: Vec<Entry>,
    /// The offer behind each `Kind::Offer` entry, by its key.
    pub offers: HashMap<String, Offer>,
    pub infos: Vec<GroveInfo>,
    pub snapshot: Snapshot,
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

/// The chip of a grove.
pub fn chip(info: &GroveInfo) -> GroveChip {
    GroveChip {
        name: info.name.as_str().to_owned(),
        monogram: info.monogram,
        dye: dye(info.dye),
    }
}

fn state_words(state: &GroveState) -> String {
    let word = match state {
        GroveState::Running => "Running",
        GroveState::Stopped => "Stopped",
        GroveState::Creating => "Being created",
        GroveState::Updating => "Updating",
        GroveState::Error => "Needs attention",
        GroveState::ImageMissing => "Image missing",
        GroveState::Deleting => "Being removed",
        GroveState::Other(w) => w.as_str(),
    };
    word.to_owned()
}

/// The rows for the groves `source` lists. With Groves not on the bus (or nothing installed to
/// open with) the answer is empty: the launcher then shows no grove rows.
pub fn load(source: &dyn Groves, apps: &dyn Apps, home: &Path) -> GroveRows {
    let Ok(infos) = source.list() else {
        return GroveRows::default();
    };
    let snapshot = Snapshot::read(apps, &[]).unwrap_or_default();
    let roots = Roots {
        home: home.to_path_buf(),
        groves: home.join("Groves"),
    };
    let mut rows = GroveRows::default();
    for info in &infos {
        let chip = chip(info);
        let name = info.name.as_str();
        let mut grove = Entry::new(Kind::Grove, name, name);
        grove.detail = state_words(&info.state);
        grove.keywords = vec!["grove".to_owned()];
        grove.trailing = "Open in Terminal".to_owned();
        grove.chip = Some(chip.clone());
        rows.entries.push(grove);

        let target = Target::Path(PathTarget::new(
            info.home.clone(),
            EntryKind::Folder,
            &roots,
        ));
        let provider = OpenProvider::new(&target, &snapshot, &infos);
        let Ok(candidates) = provider.candidates() else {
            continue;
        };
        for candidate in candidates {
            let Some(offer) = provider.run(&candidate.entry.id) else {
                continue;
            };
            if !matches!(offer.place, alder_apps::door::Place::Grove(_)) {
                continue;
            }
            let key = entry_id(offer);
            let mut e = Entry::new(Kind::Offer, &key, candidate.entry.title.as_str());
            e.detail = candidate
                .entry
                .subtitle
                .as_ref()
                .map(|s| s.as_str().to_owned())
                .unwrap_or_default();
            e.keywords = candidate.keywords.clone();
            e.keywords.push(name.to_owned());
            e.chip = Some(chip.clone());
            rows.offers.insert(key, offer.clone());
            rows.entries.push(e);
        }
    }
    rows.infos = infos;
    rows.snapshot = snapshot;
    rows
}

/// The chip of the grove an app came from, if Groves knows it.
pub fn chip_of_app(origin: &Origin, infos: &[GroveInfo]) -> Option<GroveChip> {
    let Origin::Grove(name) = origin else {
        return None;
    };
    infos
        .iter()
        .find(|i| i.name.as_str() == name.to_string())
        .map(chip)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alder_apps::{AppEntry, FakeApps};
    use alder_domain::AppId;
    use groves_core::fake::FakeGroves;
    use groves_core::port::Row;

    fn app(id: &str, name: &str) -> AppEntry {
        AppEntry::new(AppId::new(id), name)
    }

    #[test]
    fn a_running_grove_has_a_row_and_its_handoffs_with_its_chip() {
        let groves = FakeGroves::new(
            "/home/u/Groves",
            &[Row {
                name: "rust".into(),
                image: "fedora".into(),
                state: "running".into(),
                updates: -1,
                is_default: false,
            }],
        );
        let apps = FakeApps::with_entries(vec![app("dev.alderlinux.Terminal", "Terminal")]);
        let rows = load(&groves, &apps, Path::new("/home/u"));
        let kinds: Vec<(Kind, &str)> = rows
            .entries
            .iter()
            .map(|e| (e.kind, e.name.as_str()))
            .collect();
        assert_eq!(kinds[0], (Kind::Grove, "rust"));
        assert!(
            kinds.contains(&(Kind::Offer, "Open in Terminal")),
            "{kinds:?}"
        );
        assert!(
            rows.entries
                .iter()
                .all(|e| e.chip.as_ref().is_some_and(|c| c.name == "rust"))
        );
        let terminal = rows.entries.iter().find(|e| e.kind == Kind::Offer);
        let key = terminal.map(|e| e.key.clone()).unwrap_or_default();
        assert!(rows.offers.contains_key(&key));
        assert!(key.ends_with("@rust"), "{key}");
    }

    #[test]
    fn no_groves_on_the_bus_means_no_rows() {
        let groves = FakeGroves::unavailable();
        let rows = load(&groves, &FakeApps::default(), Path::new("/home/u"));
        assert!(rows.entries.is_empty());
    }
}
