use alder_domain::AppId;
use core::fmt;
use groves_core::entry::EntryRequest;
use groves_core::kernel::GroveName;
use groves_core::launch::vscode_folder_uri;
use groves_core::location::Location;
use groves_core::port::{GroveInfo, GroveState};
use std::path::{Path, PathBuf};

use super::offer::{Offer, Snapshot, What};
use super::target::{EntryKind, Role, Target, Url};
use crate::catalog::Origin;
use crate::door::{Door, DoorApp, FileAt, MonitorDoor, Place};

/// The command that opens a folder in VS Code attached to a grove. It is the one product-named
/// command in the crate, because that is what the editor's own documentation says to run.
pub const CODE_COMMAND: &str = "code";

/// One thing to carry out. A closed set: the adapter implements exactly these.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Launch {
    /// Start (or bring forward) an Alder app with this door.
    Door(Door),
    /// Start (or bring forward) an app, with nothing to open.
    Activate(AppId),
    /// Run one of an app's desktop actions (`[Desktop Action id]`): "New Window".
    Action {
        /// The app.
        app: AppId,
        /// The action's id, as the entry's `Actions=` lists it.
        action: String,
    },
    /// Open items with an app (it appears as that app's "open" request).
    OpenWith {
        /// The app.
        app: AppId,
        /// The files or folders.
        paths: Vec<PathBuf>,
    },
    /// Run a program: the argument vector, never a shell string.
    Spawn {
        /// Program and arguments.
        argv: Vec<String>,
        /// Working directory.
        cwd: Option<PathBuf>,
    },
    /// Open a terminal app running `argv` (a login shell if empty) in `cwd`.
    RunInTerminal {
        /// The terminal app.
        terminal: AppId,
        /// What to run in it.
        argv: Vec<String>,
        /// Where it starts.
        cwd: Option<PathBuf>,
    },
    /// Show these items in the file manager (the `FileManager1.ShowItems` request).
    ShowItems(Vec<PathBuf>),
    /// Open a link with the default handler.
    OpenUrl(Url),
}

/// One step of a plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// Start a stopped grove, and wait until it runs.
    StartGrove(GroveName),
    /// Then carry this out.
    Launch(Launch),
}

/// Why an offer cannot be carried out now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// No app is installed for the role.
    NotInstalled(Role),
    /// The app is no longer installed.
    AppGone(AppId),
    /// The offer does not fit its target (a folder-only action on a link).
    TargetMismatch,
    /// The grove no longer exists.
    GroveGone(GroveName),
    /// The grove is neither running nor stopped (it is being created or removed, or has failed).
    GroveNotReady(GroveName),
    /// The path is not in the grove the offer is placed in.
    PathOutsidePlace,
    /// The offer asks the user to choose an app first.
    NeedsChoice,
    /// The grove stopped after the offer was made without "starts it first"; choose again.
    GroveStopped(GroveName),
    /// The app is not the one the offer's place can run: a grove's app belongs to that grove
    /// alone, and a host offer never starts a grove by launching an exported app.
    AppNotHere(AppId),
    /// The paths are not several files of one known type, or the offers differ in more than the
    /// path.
    MixedSelection,
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotInstalled(r) => write!(f, "no app is installed for {r:?}"),
            Self::AppGone(a) => write!(f, "{a} is not installed"),
            Self::TargetMismatch => f.write_str("that does not apply here"),
            Self::GroveGone(g) => write!(f, "there is no grove called {g}"),
            Self::GroveNotReady(g) => write!(f, "{g} cannot be used right now"),
            Self::PathOutsidePlace => f.write_str("that path is not in the grove"),
            Self::NeedsChoice => f.write_str("choose an app first"),
            Self::GroveStopped(g) => write!(f, "{g} has stopped since you chose; choose again"),
            Self::AppNotHere(a) => write!(f, "{a} cannot open that from here"),
            Self::MixedSelection => f.write_str("those files are not one kind of file"),
        }
    }
}

impl std::error::Error for Refused {}

/// The folder a role acts on, and where it is, as the place sees it. A grove mounts its home at
/// the same path as on the host (`groves_core::spec::container_spec` binds the home onto itself),
/// so the two are the same path.
struct Folder {
    /// On the host.
    host: PathBuf,
    /// As seen in `place`.
    seen: PathBuf,
}

fn folder_of(target: &Target, place: &Place, groves: &[GroveInfo]) -> Result<Folder, Refused> {
    match (target, place) {
        (Target::Path(p), Place::Host) => {
            let host = match p.kind {
                EntryKind::Folder => p.path.clone(),
                EntryKind::File => p.path.parent().map(Path::to_path_buf).unwrap_or_default(),
            };
            Ok(Folder {
                seen: host.clone(),
                host,
            })
        }
        (Target::Path(p), Place::Grove(g)) => match &p.location {
            Location::Grove { name, path } if name == g => {
                let rel = match p.kind {
                    EntryKind::Folder => path.clone(),
                    EntryKind::File => path.parent().map(Path::to_path_buf).unwrap_or_default(),
                };
                let home = groves
                    .iter()
                    .find(|i| &i.name == g)
                    .map(|i| i.home.clone())
                    .ok_or_else(|| Refused::GroveGone(g.clone()))?;
                Ok(Folder {
                    host: home.join(&rel),
                    seen: home.join(rel),
                })
            }
            Location::Grove { .. }
            | Location::Home { .. }
            | Location::Device { .. }
            | Location::Network { .. }
            | Location::System => Err(Refused::PathOutsidePlace),
        },
        (Target::Grove(g), Place::Grove(p)) if g == p => {
            let home = groves
                .iter()
                .find(|i| &i.name == g)
                .map(|i| i.home.clone())
                .ok_or_else(|| Refused::GroveGone(g.clone()))?;
            Ok(Folder {
                host: home.clone(),
                seen: home.clone(),
            })
        }
        _ => Err(Refused::TargetMismatch),
    }
}

/// Whether `app` may open `path` in `place`. A grove's exported app opens only a file of that
/// grove, at the path the grove's home has on the host (the home is bound onto itself); nothing
/// else is mapped, and the host never launches a grove's app, which would start the grove unasked.
fn open_path_check(
    app: &AppId,
    p: &super::target::PathTarget,
    place: &Place,
    snap: &Snapshot,
    groves: &[GroveInfo],
) -> Result<(), Refused> {
    let origin = snap.find(app).map(|a| &a.origin);
    match (place, origin) {
        (Place::Host, Some(Origin::Grove(_))) => Err(Refused::AppNotHere(app.clone())),
        (Place::Host, _) => Ok(()),
        (Place::Grove(g), Some(Origin::Grove(n))) if n.as_str() == g.as_str() => {
            let Location::Grove { name, path } = &p.location else {
                return Err(Refused::PathOutsidePlace);
            };
            let home = groves
                .iter()
                .find(|i| &i.name == g)
                .map(|i| &i.home)
                .ok_or_else(|| Refused::GroveGone(g.clone()))?;
            if name == g && p.path == home.join(path) {
                Ok(())
            } else {
                Err(Refused::PathOutsidePlace)
            }
        }
        (Place::Grove(_), _) => Err(Refused::AppNotHere(app.clone())),
    }
}

/// The steps that carry out `offer`, from the state of the groves now. Pure and total (claim OP1
/// `plan_total`).
///
/// An offer placed in a grove enters that grove and no other, and only with a path that grove
/// holds (claim OP2 `grove_stays_grove`); a stopped grove is started first, a grove that is gone or
/// not usable refuses. A terminal in a grove is the user's terminal running `groves enter NAME`;
/// VS Code in a grove is `code --folder-uri` with the folder as the grove sees it.
///
/// # Errors
/// [`Refused`] says why nothing should be started.
pub fn plan(offer: &Offer, snap: &Snapshot, groves: &[GroveInfo]) -> Result<Vec<Step>, Refused> {
    let mut steps = Vec::new();
    let mut unconsented = None;
    if let Place::Grove(g) = &offer.place {
        let state = groves
            .iter()
            .find(|i| &i.name == g)
            .map(|i| &i.state)
            .ok_or_else(|| Refused::GroveGone(g.clone()))?;
        match state {
            GroveState::Running | GroveState::Updating => {}
            // Only an offer that said "starts it first" may start it: a grove that stopped after a
            // choice was made is a changed situation, not a consent.
            GroveState::Stopped if offer.starts.as_ref() == Some(g) => {
                steps.push(Step::StartGrove(g.clone()));
            }
            GroveState::Stopped => unconsented = Some(g.clone()),
            GroveState::Creating
            | GroveState::Error
            | GroveState::ImageMissing
            | GroveState::Deleting
            | GroveState::Other(_) => return Err(Refused::GroveNotReady(g.clone())),
        }
    }
    if let Place::Grove(g) = &offer.place {
        // Whatever the offer does, it is about this grove and nothing else.
        match &offer.target {
            Target::Path(p) if p.location.grove() == Some(g) => {}
            Target::Path(_) => return Err(Refused::PathOutsidePlace),
            Target::Grove(t) if t == g => {}
            Target::Url(_)
            | Target::App(_)
            | Target::Settings(_)
            | Target::Grove(_)
            | Target::NewGrove(_) => {
                return Err(Refused::TargetMismatch);
            }
        }
    }
    if let Some(g) = unconsented {
        return Err(Refused::GroveStopped(g));
    }
    let app_for = |role: Role| snap.resolve(role).ok_or(Refused::NotInstalled(role));
    let launch = match &offer.what {
        What::Choose => return Err(Refused::NeedsChoice),
        What::Open(app) => {
            if snap.find(app).is_none() {
                return Err(Refused::AppGone(app.clone()));
            }
            match &offer.target {
                Target::Path(p) => {
                    open_path_check(app, p, &offer.place, snap, groves)?;
                    Launch::OpenWith {
                        app: app.clone(),
                        paths: vec![p.path.clone()],
                    }
                }
                Target::App(_) => Launch::Activate(app.clone()),
                Target::Url(_) | Target::Grove(_) | Target::NewGrove(_) | Target::Settings(_) => {
                    return Err(Refused::TargetMismatch);
                }
            }
        }
        What::Role(Role::Terminal) => {
            let terminal = app_for(Role::Terminal)?;
            let folder = folder_of(&offer.target, &offer.place, groves)?;
            if terminal == DoorApp::Terminal.app_id() {
                Launch::Door(Door::Terminal {
                    place: offer.place.clone(),
                    folder: Some(folder.seen),
                })
            } else {
                let (argv, cwd) = match &offer.place {
                    Place::Host => (Vec::new(), Some(folder.host)),
                    Place::Grove(g) => {
                        let argv = EntryRequest::new(g.clone())
                            .with_folder(folder.seen)
                            .to_command_argv()
                            .map_err(|_| Refused::PathOutsidePlace)?;
                        (argv, None)
                    }
                };
                Launch::RunInTerminal {
                    terminal,
                    argv,
                    cwd,
                }
            }
        }
        What::Role(Role::Code) => {
            let app = app_for(Role::Code)?;
            let folder = folder_of(&offer.target, &offer.place, groves)?;
            match &offer.place {
                Place::Host => Launch::OpenWith {
                    app,
                    paths: vec![folder.host],
                },
                Place::Grove(g) => Launch::Spawn {
                    argv: vec![
                        CODE_COMMAND.to_owned(),
                        "--folder-uri".to_owned(),
                        vscode_folder_uri(g.as_str(), &folder.seen.to_string_lossy()),
                    ],
                    cwd: None,
                },
            }
        }
        What::Role(Role::Editor) => match &offer.target {
            Target::Path(p) if p.kind == EntryKind::File => {
                app_for(Role::Editor)?;
                Launch::Door(Door::Editor(vec![FileAt {
                    path: p.path.clone(),
                    at: p.at,
                }]))
            }
            Target::Path(_)
            | Target::Url(_)
            | Target::App(_)
            | Target::Grove(_)
            | Target::NewGrove(_)
            | Target::Settings(_) => return Err(Refused::TargetMismatch),
        },
        What::Role(Role::Files) => match &offer.target {
            Target::Path(p) => {
                app_for(Role::Files)?;
                Launch::ShowItems(vec![p.path.clone()])
            }
            Target::Url(_)
            | Target::App(_)
            | Target::Grove(_)
            | Target::NewGrove(_)
            | Target::Settings(_) => {
                return Err(Refused::TargetMismatch);
            }
        },
        What::Role(Role::Groves) => match &offer.target {
            Target::Grove(g) => {
                app_for(Role::Groves)?;
                Launch::Door(Door::Groves(g.clone()))
            }
            Target::NewGrove(draft) => {
                app_for(Role::Groves)?;
                Launch::Door(Door::GrovesNew(draft.clone()))
            }
            Target::Path(_) | Target::Url(_) | Target::App(_) | Target::Settings(_) => {
                return Err(Refused::TargetMismatch);
            }
        },
        What::Role(Role::Monitor) => match &offer.target {
            Target::Grove(g) => {
                app_for(Role::Monitor)?;
                Launch::Door(Door::Monitor(MonitorDoor::Grove(g.clone())))
            }
            Target::App(a) => {
                app_for(Role::Monitor)?;
                Launch::Door(Door::Monitor(MonitorDoor::App(a.clone())))
            }
            Target::Path(_) | Target::Url(_) | Target::NewGrove(_) | Target::Settings(_) => {
                return Err(Refused::TargetMismatch);
            }
        },
        What::Role(Role::Settings) => match &offer.target {
            Target::Settings(page) => {
                app_for(Role::Settings)?;
                Launch::Door(Door::Settings(page.clone()))
            }
            Target::Path(_)
            | Target::Url(_)
            | Target::App(_)
            | Target::Grove(_)
            | Target::NewGrove(_) => {
                return Err(Refused::TargetMismatch);
            }
        },
        What::Role(Role::Browser) => match &offer.target {
            Target::Url(u) => {
                app_for(Role::Browser)?;
                Launch::OpenUrl(u.clone())
            }
            Target::Path(_)
            | Target::App(_)
            | Target::Grove(_)
            | Target::NewGrove(_)
            | Target::Settings(_) => {
                return Err(Refused::TargetMismatch);
            }
        },
    };
    steps.push(Step::Launch(launch));
    Ok(steps)
}
