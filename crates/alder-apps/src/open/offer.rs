use alder_domain::AppId;
use alder_view::{Action, ActionId, Label, Text};
use groves_core::kernel::GroveName;
use groves_core::location::Location;
use groves_core::port::{GroveInfo, GroveState};

use super::target::{EntryKind, Role, Target};
use crate::catalog::{AppEntry, Apps, AppsError, MimeType, Origin};
use crate::door::{DoorApp, Place};

/// The words of an offer. A closed set: the same offer has the same label in every app (claim OP4
/// `one_label`), and a label names the job, never the product (except "VS Code", which the owner
/// named as a job on 12 December 2026).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OpenLabel {
    /// "Open": the default app for the thing.
    Open,
    /// "Open with…": choose an app.
    OpenWith,
    /// "Open in Terminal".
    Terminal,
    /// "Open in Editor".
    Editor,
    /// "Open in VS Code".
    Code,
    /// "Show in Files".
    ShowInFiles,
    /// "Open in Monitor".
    Monitor,
    /// "Open in Groves".
    Groves,
    /// "Open in Settings".
    Settings,
    /// "Open in Browser".
    Browser,
}

impl OpenLabel {
    /// Every label.
    pub const ALL: [OpenLabel; 10] = [
        Self::Open,
        Self::OpenWith,
        Self::Terminal,
        Self::Editor,
        Self::Code,
        Self::ShowInFiles,
        Self::Monitor,
        Self::Groves,
        Self::Settings,
        Self::Browser,
    ];

    /// The words.
    pub const fn text(self) -> &'static str {
        match self {
            Self::Open => "Open",
            Self::OpenWith => "Open with…",
            Self::Terminal => "Open in Terminal",
            Self::Editor => "Open in Editor",
            Self::Code => "Open in VS Code",
            Self::ShowInFiles => "Show in Files",
            Self::Monitor => "Open in Monitor",
            Self::Groves => "Open in Groves",
            Self::Settings => "Open in Settings",
            Self::Browser => "Open in Browser",
        }
    }

    /// The icon name in the kit's set.
    pub const fn icon(self) -> &'static str {
        match self {
            Self::Open => "external-link",
            Self::OpenWith => "git-branch",
            Self::Terminal => "terminal",
            Self::Editor | Self::Code => "file-code",
            Self::ShowInFiles => "folder-open",
            Self::Monitor => "activity",
            Self::Groves => "boxes",
            Self::Settings => "settings",
            Self::Browser => "globe",
        }
    }

    const fn slug(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::OpenWith => "open-with",
            Self::Terminal => "terminal",
            Self::Editor => "editor",
            Self::Code => "code",
            Self::ShowInFiles => "show-in-files",
            Self::Monitor => "monitor",
            Self::Groves => "groves",
            Self::Settings => "settings",
            Self::Browser => "browser",
        }
    }
}

/// What an offer does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What {
    /// Open it in the app for this role.
    Role(Role),
    /// Open it with this app (the default handler, or an app that was chosen).
    Open(AppId),
    /// Ask which app: the kit's Open with dialog, which then offers [`What::Open`].
    Choose,
}

/// The second line of an offer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Detail {
    /// Nothing to add.
    None,
    /// "On this computer".
    OnThisComputer,
    /// "In rust".
    InGrove(GroveName),
    /// "rust is stopped; starts it first".
    StartsGrove(GroveName),
}

impl Detail {
    /// The words, or `None`.
    pub fn text(&self) -> Option<String> {
        match self {
            Self::None => None,
            Self::OnThisComputer => Some("On this computer".to_owned()),
            Self::InGrove(g) => Some(format!("In {g}")),
            Self::StartsGrove(g) => Some(format!("{g} is stopped; starts it first")),
        }
    }
}

/// One thing the user can do with a [`Target`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    /// What it is about.
    pub target: Target,
    /// What it does.
    pub what: What,
    /// Where it runs.
    pub place: Place,
    /// The grove [`plan`](super::plan) starts first, if the offer was made while it was stopped.
    pub starts: Option<GroveName>,
    /// Its words.
    pub label: OpenLabel,
    /// Its second line.
    pub detail: Detail,
}

impl Offer {
    /// The kit's action for this offer: its label, its detail in the accessible name, its icon.
    /// `None` only if the kit refuses the fixed text, which it does not.
    pub fn action(&self) -> Option<Action> {
        let place = match &self.place {
            Place::Host => "host".to_owned(),
            Place::Grove(g) => format!("grove-{g}"),
        };
        let id = ActionId::new(format!("open-{}-{place}", self.label.slug())).ok()?;
        let accessible = match self.detail.text() {
            Some(d) => format!("{}, {d}", self.label.text()),
            None => self.label.text().to_owned(),
        };
        let action = Action::new(
            id,
            Text::new(self.label.text()),
            Label::new(accessible).ok()?,
        );
        Some(match alder_view::IconName::new(self.label.icon()) {
            Ok(icon) => action.with_icon(icon),
            Err(_) => action,
        })
    }
}

/// What is installed, as plain data: the input of [`offers`](super::offers) and
/// [`plan`](super::plan). Read it from the [`Apps`] port with [`Snapshot::read`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    /// Every installed app.
    pub apps: Vec<AppEntry>,
    /// The user's terminal.
    pub terminal: Option<AppId>,
    /// The default app of the types that matter.
    pub defaults: Vec<(MimeType, AppId)>,
}

/// The type whose handler is the code editor.
const CODE_SCHEME: &str = "x-scheme-handler/vscode";
/// The type whose handler is the browser.
const BROWSER_SCHEME: &str = "x-scheme-handler/https";

impl Snapshot {
    /// Reads the catalogue: the list, the terminal, and the default for each of `mimes` plus the
    /// two scheme handlers roles need.
    ///
    /// # Errors
    /// Whatever the port says.
    pub fn read(apps: &dyn Apps, mimes: &[MimeType]) -> Result<Self, AppsError> {
        let mut wanted: Vec<MimeType> = mimes.to_vec();
        wanted.extend(
            [CODE_SCHEME, BROWSER_SCHEME]
                .iter()
                .filter_map(|m| MimeType::parse(m).ok()),
        );
        let mut defaults = Vec::new();
        for m in wanted {
            if let Some(app) = apps.default_for(&m)? {
                defaults.push((m, app.id));
            }
        }
        Ok(Self {
            apps: apps.list()?,
            terminal: apps.default_terminal()?.map(|t| t.id),
            defaults,
        })
    }

    /// The installed app with this id.
    pub fn find(&self, id: &AppId) -> Option<&AppEntry> {
        self.apps.iter().find(|a| &a.id == id)
    }

    /// The app that opens `mime` on this computer: the recorded default if installed and not a
    /// grove's, else the first shown app that lists the type and is not a grove's. An app a grove
    /// exported is never the host's handler: launching it would start the grove unasked (see
    /// [`choices`](super::choices) for the grove's own list).
    pub fn handler(&self, mime: &MimeType) -> Option<&AppEntry> {
        let host = |a: &&AppEntry| !matches!(a.origin, Origin::Grove(_));
        let chosen = self
            .defaults
            .iter()
            .find(|(m, _)| m == mime)
            .and_then(|(_, id)| self.find(id))
            .filter(host);
        chosen.or_else(|| {
            self.apps
                .iter()
                .filter(host)
                .find(|a| a.shown && a.opens(mime))
        })
    }

    /// The app for a role, if one is installed.
    pub fn resolve(&self, role: Role) -> Option<AppId> {
        let own = |app: DoorApp| self.find(&app.app_id()).map(|a| a.id.clone());
        let scheme = |s: &str| {
            MimeType::parse(s)
                .ok()
                .and_then(|m| self.handler(&m))
                .map(|a| a.id.clone())
        };
        match role {
            Role::Terminal => self
                .terminal
                .as_ref()
                .and_then(|t| self.find(t))
                .map(|a| a.id.clone())
                .or_else(|| own(DoorApp::Terminal)),
            Role::Editor => own(DoorApp::Editor),
            Role::Files => own(DoorApp::Files),
            Role::Groves => own(DoorApp::Groves),
            Role::Monitor => own(DoorApp::Monitor),
            Role::Settings => own(DoorApp::Settings),
            Role::Code => scheme(CODE_SCHEME),
            Role::Browser => scheme(BROWSER_SCHEME),
        }
    }
}

/// How a grove can be used as a place.
pub(super) enum GroveUse {
    /// Running: use it.
    Ready,
    /// Stopped: start it first.
    Stopped,
    /// Not usable now (creating, deleting, in error) or unknown.
    No,
}

pub(super) fn grove_use(name: &GroveName, groves: &[GroveInfo]) -> GroveUse {
    match groves.iter().find(|g| &g.name == name).map(|g| &g.state) {
        Some(GroveState::Running | GroveState::Updating) => GroveUse::Ready,
        Some(GroveState::Stopped) => GroveUse::Stopped,
        _ => GroveUse::No,
    }
}

/// What can be done with `target`, in the order a menu shows it. Pure and total.
///
/// - A folder: Terminal and VS Code (inside the grove if the folder is in one that is running or
///   stopped, else on this computer), then Show in Files.
/// - A file: Open with its default app, Editor, Open with, Show in Files.
/// - A link: Open in Browser. An app: Open. A grove: Terminal and VS Code inside it, Groves,
///   Monitor. A Settings page: Open in Settings.
///
/// A role whose app is not installed is not offered. A grove that is neither running nor stopped
/// offers nothing inside it. Which other groves share a path is not known to [`GroveInfo`], so
/// only the grove the path is in is offered.
pub fn offers(target: &Target, snap: &Snapshot, groves: &[GroveInfo]) -> Vec<Offer> {
    let mut out: Vec<Offer> = Vec::new();
    let mut add = |what: What, place: Place, label: OpenLabel, starts: bool| {
        let (starts, detail) = match &place {
            Place::Grove(g) if starts => (Some(g.clone()), Detail::StartsGrove(g.clone())),
            Place::Grove(g) => (None, Detail::InGrove(g.clone())),
            Place::Host if matches!(label, OpenLabel::Terminal | OpenLabel::Code) => {
                (None, Detail::OnThisComputer)
            }
            Place::Host => (None, Detail::None),
        };
        out.push(Offer {
            target: target.clone(),
            what,
            place,
            starts,
            label,
            detail,
        });
    };
    let has = |role: Role| snap.resolve(role).is_some();
    // Where a folder-shaped thing is opened: the grove it is in, if usable, else the host.
    let place_of = |name: Option<&GroveName>| match name.map(|n| (n, grove_use(n, groves))) {
        Some((n, GroveUse::Ready)) => (Place::Grove(n.clone()), false),
        Some((n, GroveUse::Stopped)) => (Place::Grove(n.clone()), true),
        _ => (Place::Host, false),
    };
    match target {
        Target::Path(p) => match p.kind {
            EntryKind::Folder => {
                let name = match &p.location {
                    Location::Grove { name, .. } => Some(name),
                    Location::Home { .. }
                    | Location::Device { .. }
                    | Location::Network { .. }
                    | Location::System => None,
                };
                let (place, starts) = place_of(name);
                if has(Role::Terminal) {
                    add(
                        What::Role(Role::Terminal),
                        place.clone(),
                        OpenLabel::Terminal,
                        starts,
                    );
                }
                if has(Role::Code) {
                    add(What::Role(Role::Code), place, OpenLabel::Code, starts);
                }
                if has(Role::Files) {
                    add(
                        What::Role(Role::Files),
                        Place::Host,
                        OpenLabel::ShowInFiles,
                        false,
                    );
                }
            }
            EntryKind::File => {
                let handler = p
                    .mime
                    .as_ref()
                    .and_then(|m| snap.handler(m))
                    .map(|a| a.id.clone());
                if let Some(app) = &handler {
                    add(What::Open(app.clone()), Place::Host, OpenLabel::Open, false);
                }
                if has(Role::Editor) && handler != snap.resolve(Role::Editor) {
                    add(
                        What::Role(Role::Editor),
                        Place::Host,
                        OpenLabel::Editor,
                        false,
                    );
                }
                add(What::Choose, Place::Host, OpenLabel::OpenWith, false);
                if has(Role::Files) {
                    add(
                        What::Role(Role::Files),
                        Place::Host,
                        OpenLabel::ShowInFiles,
                        false,
                    );
                }
            }
        },
        Target::Url(_) => {
            if has(Role::Browser) {
                add(
                    What::Role(Role::Browser),
                    Place::Host,
                    OpenLabel::Browser,
                    false,
                );
            }
        }
        Target::App(id) => {
            if snap.find(id).is_some() {
                add(What::Open(id.clone()), Place::Host, OpenLabel::Open, false);
            }
        }
        Target::Grove(name) => {
            if let (GroveUse::Ready | GroveUse::Stopped, (place, starts)) =
                (grove_use(name, groves), place_of(Some(name)))
            {
                if has(Role::Terminal) {
                    add(
                        What::Role(Role::Terminal),
                        place.clone(),
                        OpenLabel::Terminal,
                        starts,
                    );
                }
                if has(Role::Code) {
                    add(What::Role(Role::Code), place, OpenLabel::Code, starts);
                }
            }
            if has(Role::Groves) {
                add(
                    What::Role(Role::Groves),
                    Place::Host,
                    OpenLabel::Groves,
                    false,
                );
            }
            if has(Role::Monitor) {
                add(
                    What::Role(Role::Monitor),
                    Place::Host,
                    OpenLabel::Monitor,
                    false,
                );
            }
        }
        Target::NewGrove(_) => {
            if has(Role::Groves) {
                add(
                    What::Role(Role::Groves),
                    Place::Host,
                    OpenLabel::Groves,
                    false,
                );
            }
        }
        Target::Settings(_) => {
            if has(Role::Settings) {
                add(
                    What::Role(Role::Settings),
                    Place::Host,
                    OpenLabel::Settings,
                    false,
                );
            }
        }
    }
    out
}
