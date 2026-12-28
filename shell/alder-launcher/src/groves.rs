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
    /// List succeeded, independently of the number of groves or offers.
    pub available: bool,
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

/// The grove rows and which answer is current. The launcher shows [`Loader::rows`] at once (the
/// last answer, or nothing) and asks Groves on a worker; an answer is taken only if no newer
/// question was asked since, so a slow reply from an earlier open never overwrites a later one.
#[derive(Default)]
pub struct Loader {
    generation: u64,
    rows: GroveRows,
}

impl Loader {
    /// A question is about to be asked; its answer is `finish`ed with this ticket.
    pub fn start(&mut self) -> u64 {
        self.generation = self.generation.saturating_add(1);
        self.generation
    }

    /// Takes the answer if `ticket` is the latest question. True if it was taken.
    pub fn finish(&mut self, ticket: u64, rows: GroveRows) -> bool {
        let current = ticket == self.generation;
        if current {
            self.rows = rows;
        }
        current
    }

    /// What to show now.
    #[cfg(test)]
    pub fn rows(&self) -> &GroveRows {
        &self.rows
    }
}

impl std::ops::Deref for Loader {
    type Target = GroveRows;
    fn deref(&self) -> &GroveRows {
        &self.rows
    }
}

/// How long a worker waits for Groves: a grove list is one small call to a process on the same
/// machine, so a slow answer is no answer (the rows are then left out).
pub const ASK_TIMEOUT_MS: i32 = 500;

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

/// A failed List clears rows, metadata and availability together. Missing
/// apps can remove offers, but do not hide the groves themselves.
pub fn load(source: &dyn Groves, apps: &dyn Apps, home: &Path) -> GroveRows {
    let Ok(infos) = source.list() else {
        return GroveRows::default();
    };
    let snapshot = Snapshot::read(apps, &[]).unwrap_or_default();
    let roots = Roots {
        home: home.to_path_buf(),
        groves: home.join("Groves"),
    };
    let mut rows = GroveRows {
        available: true,
        ..GroveRows::default()
    };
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
        .find(|i| i.name.as_str() == name.as_str())
        .map(chip)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alder_apps::{AppEntry, FakeApps};
    use alder_domain::AppId;
    use groves_core::fake::FakeGroves;
    use groves_core::port::Row;

    #[test]
    fn every_offer_glyph_is_in_the_generated_set() {
        let theme = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../image/rootfs/usr/share/icons/Alder/symbolic"
        );
        for label in alder_apps::open::OpenLabel::ALL {
            let file = format!("{}-symbolic.svg", label.icon());
            let found = std::fs::read_dir(theme)
                .unwrap_or_else(|e| panic!("{theme}: {e}"))
                .any(|d| d.is_ok_and(|d| d.path().join(&file).is_file()));
            assert!(found, "{label:?}: {file}");
        }
    }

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

    /// A Groves that answers `List` slowly.
    struct Slow<G>(G, std::time::Duration);

    impl<G: Groves> Groves for Slow<G> {
        fn list(&self) -> Result<Vec<GroveInfo>, groves_core::port::PortError> {
            std::thread::sleep(self.1);
            self.0.list()
        }
        fn start(&self, n: &groves_kernel::GroveName) -> Result<(), groves_core::port::PortError> {
            self.0.start(n)
        }
        fn stop(&self, n: &groves_kernel::GroveName) -> Result<(), groves_core::port::PortError> {
            self.0.stop(n)
        }
        fn open_terminal(
            &self,
            n: &groves_kernel::GroveName,
        ) -> Result<(), groves_core::port::PortError> {
            self.0.open_terminal(n)
        }
        fn watch(
            &self,
            f: Box<dyn Fn(&groves_core::port::Change)>,
        ) -> groves_core::port::Subscription {
            self.0.watch(f)
        }
    }

    fn one_grove() -> FakeGroves {
        FakeGroves::new(
            "/home/u/Groves",
            &[Row {
                name: "rust".into(),
                image: "fedora".into(),
                state: "running".into(),
                updates: -1,
                is_default: false,
            }],
        )
    }

    #[test]
    fn a_slow_groves_never_holds_up_the_rows_already_shown() {
        use std::time::{Duration, Instant};
        let mut loader = Loader::default();
        // A first answer, then a second question whose answer is slow.
        let first = loader.start();
        let apps = FakeApps::default();
        assert!(loader.finish(first, load(&one_grove(), &apps, Path::new("/home/u"))));
        assert_eq!(loader.rows().entries.len(), 1);
        let second = loader.start();
        let worker = std::thread::spawn(move || {
            let slow = Slow(one_grove(), Duration::from_millis(300));
            load(&slow, &FakeApps::default(), Path::new("/home/u"))
        });
        // While the worker waits, the cached rows are there at once.
        let at = Instant::now();
        assert_eq!(loader.rows().entries.len(), 1);
        assert!(at.elapsed() < Duration::from_millis(50));
        let answer = worker.join().unwrap_or_default();
        assert!(loader.finish(second, answer));
    }

    #[test]
    fn a_late_answer_to_an_old_question_is_dropped() {
        let mut loader = Loader::default();
        let old = loader.start();
        let new = loader.start();
        let apps = FakeApps::default();
        let rows = load(&one_grove(), &apps, Path::new("/home/u"));
        assert!(!loader.finish(old, rows));
        assert!(loader.rows().entries.is_empty());
        assert!(loader.finish(new, GroveRows::default()));
    }

    #[test]
    fn only_the_latest_answer_can_change_availability_or_cached_metadata() {
        let mut loader = Loader::default();
        let apps = FakeApps::default();
        let home = Path::new("/home/u");
        let loaded = || load(&one_grove(), &apps, home);
        let failed = || load(&FakeGroves::unavailable(), &apps, home);
        assert!(!loader.available);
        let old = loader.start();
        let new = loader.start();
        assert!(loader.finish(new, loaded()));
        assert!(!loader.finish(old, failed()));
        assert!(loader.available);
        assert_eq!(loader.infos.len(), 1);

        let old = loader.start();
        let new = loader.start();
        assert!(loader.finish(new, failed()));
        assert!(!loader.finish(old, loaded()));
        assert!(!loader.available);
        assert!(loader.entries.is_empty() && loader.infos.is_empty() && loader.offers.is_empty());

        let empty = FakeGroves::new("/home/u/Groves", &[]);
        let ticket = loader.start();
        assert!(loader.finish(ticket, load(&empty, &apps, home)));
        assert!(loader.available);
        assert!(loader.entries.is_empty() && loader.infos.is_empty());
    }

    #[test]
    fn no_groves_on_the_bus_means_no_rows() {
        let groves = FakeGroves::unavailable();
        let rows = load(&groves, &FakeApps::default(), Path::new("/home/u"));
        assert!(rows.entries.is_empty());
    }
}
