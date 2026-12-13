//! A grove's doors belong to a particular browser listing and service row.
use crate::{EntryKey, Grove, Load, RequestId, State, groves::roots};
use alder_apps::{
    door::Place,
    open::{self, Offer, OpenLabel, PathTarget, Snapshot, Step, Target},
};
use alder_fileops::{EntryKind, GroveName, Path, Size, Stamp};
use alder_view::{ActionId, Job, OpenIn, OpenItem, Readiness, Text, Tone, ViewError};
use groves_core::{
    location::{Location, locate},
    port::{GroveInfo, GroveState},
};

/// Recorded facts for the home that are not part of GroveInfo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HomeNotes {
    /// Distribution and configured limits.
    pub detail: Text,
    /// Space used by the grove, not the filesystem.
    pub used: Size,
    /// Summary of omitted hidden entries.
    pub hidden: Text,
}

pub(crate) fn contains(home: &Path, folder: &Path, info: &GroveInfo) -> bool {
    let roots = roots(home);
    let path = folder.to_string();
    let path = std::path::Path::new(&path);
    matches!(locate(path, &roots), Location::Grove {name, path: relative}
        if info.name == name && info.home == roots.groves.join(name.as_str())
        && info.home.join(&relative) == path)
}

pub(crate) fn inside(offer: &Offer, name: &GroveName) -> bool {
    matches!(&offer.place, Place::Grove(g) if g == name)
        && matches!(offer.label, OpenLabel::Terminal | OpenLabel::Code)
}

/// The specific home or listed folder for which the doors were shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Doors {
    request: RequestId,
    info: GroveInfo,
    target: Target,
    folder: Path,
    child: Option<(EntryKey, Stamp)>,
}

/// A button chosen in a particular set of doors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    /// Explicit Start, only for a stopped grove at its home.
    Start,
    /// An action supplied by alder-apps.
    Open(ActionId),
}

impl State {
    pub(crate) fn active_grove(&self) -> Option<&Grove> {
        let home = self.places.home.as_ref()?;
        let path = self.current()?;
        self.places
            .groves
            .as_ref()?
            .iter()
            .find(|g| contains(home, path, &g.info))
    }

    /// None as the key means the header, available only at the exact grove root.
    pub fn doors(&self, key: Option<&EntryKey>) -> Option<Doors> {
        if self.load != Load::Idle {
            return None;
        }
        let grove = self.active_grove()?;
        let parent = self.current()?;
        let (folder, target, child) = if let Some(key) = key {
            let entry = &self.entries().get(self.position(key)?)?.entry;
            if entry.kind != EntryKind::Folder {
                return None;
            }
            let path = parent.join(&key.name);
            let target = Target::Path(PathTarget::new(
                path.to_string().into(),
                open::EntryKind::Folder,
                &roots(self.places.home.as_ref()?),
            ));
            (path, target, Some((key.clone(), entry.stamp)))
        } else {
            if parent != &grove.home {
                return None;
            }
            (parent.clone(), Target::Grove(grove.info.name.clone()), None)
        };
        Some(Doors {
            request: RequestId(self.sequence),
            info: grove.info.clone(),
            target,
            folder,
            child,
        })
    }
}

impl Doors {
    /// Selection can change while a menu is open. Never retarget it to a new row.
    pub fn current(&self, state: &State) -> bool {
        let key = self.child.as_ref().map(|(key, _)| key);
        key.is_none_or(|k| state.selection().contains(k)) && state.doors(key).as_ref() == Some(self)
    }

    /// A Start announcement can redraw the view before the launch completes.
    /// Follow that transition once, but never a stop, removal or new listing.
    pub fn follow_start(&mut self, state: &State) -> bool {
        if self.current(state) {
            return true;
        }
        if self.info.state == GroveState::Stopped {
            let running = self.started();
            if running.current(state) {
                *self = running;
                return true;
            }
        }
        false
    }

    /// The folder that must still exist when the action runs.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The displayed entry's stamp, if a child rather than the home.
    pub fn stamp(&self) -> Option<Stamp> {
        self.child.as_ref().map(|(_, stamp)| *stamp)
    }

    /// The state pill. Unknown wire words are not actionable.
    pub fn status(&self) -> (Tone, Text) {
        let (tone, label) = match self.info.state {
            GroveState::Running => (Tone::Ok, "Running"),
            GroveState::Stopped => (Tone::Neutral, "Stopped"),
            GroveState::Updating => (Tone::Info, "Updating"),
            GroveState::Creating => (Tone::Info, "Creating"),
            GroveState::Deleting => (Tone::Warn, "Deleting"),
            GroveState::ImageMissing => (Tone::Warn, "Image missing"),
            GroveState::Error => (Tone::Danger, "Error"),
            GroveState::Other(_) => (Tone::Neutral, "Unavailable"),
        };
        (tone, Text::new(label))
    }

    /// The grove's own Start button, separate from implicit start on handoff.
    pub fn can_start(&self) -> bool {
        self.child.is_none() && self.info.state == GroveState::Stopped
    }

    /// Home explanation; do not guess a distribution or resource limits.
    pub fn explanation(&self, notes: Option<&HomeNotes>) -> String {
        let mut text = format!(
            "The grove’s home folder: inside {} this is ~.",
            self.info.name
        );
        if let Some(notes) = notes {
            text.push(' ');
            text.push_str(notes.detail.as_str());
        }
        text
    }

    fn offers(&self, apps: &Snapshot, info: &GroveInfo) -> Vec<Offer> {
        open::offers(&self.target, apps, std::slice::from_ref(info))
            .into_iter()
            .filter(|offer| {
                inside(offer, &info.name)
                    || (self.child.is_none() && offer.label == OpenLabel::Groves)
            })
            .collect()
    }

    /// # Errors
    /// Reject duplicate actions from an inconsistent catalogue.
    pub fn open_in(&self, apps: &Snapshot) -> Result<OpenIn, ViewError> {
        let title = self
            .child
            .as_ref()
            .map(|_| Text::new(format!("In the {} grove", self.info.name)));
        open_in(title, &self.offers(apps, &self.info))
    }

    /// Expected row after a successful Start, to recheck before the next step.
    pub fn started(&self) -> Self {
        let mut next = self.clone();
        next.info.state = GroveState::Running;
        next
    }

    /// Rebuild against the latest service and catalogue. Even an identical name
    /// is not authority for a different home, state or application.
    pub fn plan(
        &self,
        pick: &Pick,
        shown: &Snapshot,
        apps: &Snapshot,
        rows: &[GroveInfo],
    ) -> Option<Vec<Step>> {
        let mut matching = rows.iter().filter(|row| row.name == self.info.name);
        let row = matching.next()?;
        if matching.next().is_some() || row.home != self.info.home || row.state != self.info.state {
            return None;
        }
        match pick {
            Pick::Start => self
                .can_start()
                .then(|| vec![Step::StartGrove(row.name.clone())]),
            Pick::Open(id) => {
                let offer = self
                    .offers(apps, row)
                    .into_iter()
                    .find(|o| o.action().is_some_and(|a| &a.id == id))?;
                let open::What::Role(role) = offer.what else {
                    return None;
                };
                if shown.resolve(role)? != apps.resolve(role)? {
                    return None;
                }
                open::plan(&offer, apps, rows).ok()
            }
        }
    }
}

pub(crate) fn open_in(title: Option<Text>, offers: &[Offer]) -> Result<OpenIn, ViewError> {
    let items = offers
        .iter()
        .filter_map(|offer| {
            let action = offer.action()?;
            let job = match offer.label {
                OpenLabel::Terminal => Job::Terminal,
                OpenLabel::Code => Job::VsCode,
                OpenLabel::Groves => Job::Groves,
                OpenLabel::Open
                | OpenLabel::OpenWith
                | OpenLabel::Editor
                | OpenLabel::ShowInFiles
                | OpenLabel::Monitor
                | OpenLabel::Settings
                | OpenLabel::Browser => return None,
            };
            Some(OpenItem {
                id: action.id,
                label: action.label,
                job,
                readiness: if offer.starts.is_some() {
                    Readiness::StartsGroveFirst
                } else {
                    Readiness::Ready
                },
            })
        })
        .collect();
    OpenIn::new(title, items)
}
