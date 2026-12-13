//! Locate the file's containing folder. A displayed chip alone is never launch authority.
use crate::{Origin, State};
use alder_apps::{
    Apps,
    door::Place,
    open::{self, EntryKind, Launcher, PathTarget, Role, Snapshot, Target, What},
};
use alder_fileops::Path;
use alder_view::{Chip, Dye, Monogram, Text};
use groves_core::{
    curated::Tile,
    kernel::GroveName,
    location::{Roots, locate},
    port::{GroveInfo, Groves},
};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CodeError {
    Unavailable(groves_core::port::PortError),
    Gone,
    Catalogue(alder_apps::AppsError),
    NoOffer,
    Refused(open::Refused),
    Launch(open::RunError),
}

impl CodeError {
    /// Keep port diagnostics out of user-facing messages.
    pub fn message(&self) -> &'static str {
        match self {
            Self::Unavailable(_) => "Groves is unavailable.",
            Self::Gone => "The grove is no longer available.",
            Self::Catalogue(_) => "Cannot list installed apps.",
            Self::NoOffer => "VS Code is unavailable in this grove.",
            Self::Refused(_) => "Cannot open this folder in VS Code.",
            Self::Launch(_) => "Could not open this folder in VS Code.",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroveFolder {
    name: GroveName,
    folder: PathTarget,
}

impl GroveFolder {
    pub(crate) fn locate(file: &Path, roots: &Roots) -> Option<Self> {
        let path = PathBuf::from(file.to_string());
        let location = locate(&path, roots);
        let name = location.grove()?.clone();
        let folder = PathTarget::new(path.parent()?.to_owned(), EntryKind::Folder, roots);
        (folder.location.grove() == Some(&name)).then_some(Self { name, folder })
    }

    fn confirmed<'a>(&self, list: &'a [GroveInfo]) -> Option<&'a GroveInfo> {
        let mut matching = list.iter().filter(|info| info.name == self.name);
        let info = matching.next()?;
        let groves_core::location::Location::Grove { path, .. } = &self.folder.location else {
            return None;
        };
        (matching.next().is_none() && info.home.join(path) == self.folder.path).then_some(info)
    }

    pub(crate) fn chip(&self, list: &[GroveInfo]) -> Option<Chip> {
        let info = self.confirmed(list)?;
        Some(Chip::Grove {
            monogram: Monogram::new(info.monogram).ok()?,
            name: Text::new(info.name.as_str()),
            dye: match info.dye {
                Tile::Ochre => Dye::Ochre,
                Tile::Fen => Dye::Fen,
                Tile::Slate => Dye::Slate,
                Tile::Clay => Dye::Clay,
                Tile::Moss => Dye::Moss,
                Tile::Heather => Dye::Heather,
            },
        })
    }

    pub fn breadcrumb(&self) -> String {
        self.folder
            .location
            .segments()
            .into_iter()
            .skip(1)
            .collect::<Vec<_>>()
            .join(" / ")
    }

    /// Recheck the service at activation. The shared offers may include a host fallback
    /// when a grove disappears or cannot be used; Editor must not accept that offer.
    pub fn open_in_code(
        &self,
        groves: &dyn Groves,
        apps: &dyn Apps,
        launcher: &dyn Launcher,
    ) -> Result<(), CodeError> {
        let list = groves.list().map_err(CodeError::Unavailable)?;
        self.confirmed(&list).ok_or(CodeError::Gone)?;
        let snapshot = Snapshot::read(apps, &[]).map_err(CodeError::Catalogue)?;
        let target = Target::Path(self.folder.clone());
        let offer = open::offers(&target, &snapshot, &list)
            .into_iter()
            .find(|offer| {
                offer.what == What::Role(Role::Code)
                    && offer.place == Place::Grove(self.name.clone())
            })
            .ok_or(CodeError::NoOffer)?;
        let steps = open::plan(&offer, &snapshot, &list).map_err(CodeError::Refused)?;
        open::run(&steps, groves, launcher).map_err(CodeError::Launch)
    }
}

impl State {
    pub fn current_folder(&self, roots: &Roots, list: &[GroveInfo]) -> Option<GroveFolder> {
        let Origin::File(file, _) = &self.docs.get(&self.current?)?.origin else {
            return None;
        };
        let folder = GroveFolder::locate(&file.path, roots)?;
        folder.confirmed(list)?;
        Some(folder)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;
    use alder_apps::{
        FakeApps,
        open::{FakeLauncher, Launch, LaunchError},
    };
    use groves_core::{
        fake::{FakeGroves, Request},
        launch::vscode_folder_uri,
        port::GroveState,
    };

    #[test]
    fn code_opens_the_containing_folder_attached_to_the_confirmed_grove() {
        let fixtures::Script {
            roots,
            groves,
            apps,
        } = fixtures::rust_ports().unwrap();
        let list = groves.list().unwrap();
        let (state, _) = fixtures::rust_code().unwrap();
        let folder = state.current_folder(&roots, &list).unwrap();
        assert_eq!(
            folder.breadcrumb(),
            "Projects / alder / crates / alder-shell-model / src"
        );
        let name = GroveName::parse("rust").unwrap();
        groves.set_state(&name, GroveState::Stopped, None);
        let launcher = FakeLauncher::new();
        folder.open_in_code(&groves, &apps, &launcher).unwrap();
        assert_eq!(groves.requests(), [Request::Start(name)]);
        let uri = vscode_folder_uri(
            "rust",
            "/home/example/Groves/rust/Projects/alder/crates/alder-shell-model/src",
        );
        assert_eq!(
            launcher.launched(),
            [Launch::Spawn {
                argv: vec![open::CODE_COMMAND.into(), "--folder-uri".into(), uri],
                cwd: None
            }]
        );
        assert!(
            fixtures::lisbon()
                .unwrap()
                .0
                .current_folder(&roots, &list)
                .is_none()
        );
    }

    #[test]
    fn unavailable_refused_or_disappeared_never_falls_back_to_host() {
        let fixtures::Script {
            roots,
            groves,
            apps,
        } = fixtures::rust_ports().unwrap();
        let mut list = groves.list().unwrap();
        let (state, _) = fixtures::rust_code().unwrap();
        let folder = state.current_folder(&roots, &list).unwrap();
        list[0].home = "/elsewhere".into();
        assert!(state.current_folder(&roots, &list).is_none());
        let launcher = FakeLauncher::new();
        assert!(matches!(
            folder.open_in_code(&FakeGroves::unavailable(), &apps, &launcher),
            Err(CodeError::Unavailable(
                groves_core::port::PortError::Unavailable(_)
            ))
        ));
        assert_eq!(
            folder.open_in_code(&groves, &FakeApps::default(), &launcher),
            Err(CodeError::NoOffer)
        );
        launcher.fail_next(LaunchError::Failed("refused".into()));
        assert_eq!(
            folder.open_in_code(&groves, &apps, &launcher),
            Err(CodeError::Launch(open::RunError::Launch {
                at: 0,
                error: LaunchError::Failed("refused".into()),
            }))
        );
        let name = GroveName::parse("rust").unwrap();
        groves.set_state(&name, GroveState::Deleting, None);
        assert_eq!(
            folder.open_in_code(&groves, &apps, &launcher),
            Err(CodeError::NoOffer)
        );
        groves.remove(&name);
        assert_eq!(
            folder.open_in_code(&groves, &apps, &launcher),
            Err(CodeError::Gone)
        );
        assert!(launcher.launched().is_empty());
        assert!(groves.requests().is_empty());
    }
}
