//! The door as an event: "Show in Files" for items and "open this folder".
//!
//! The command line and the bus both end in an [`alder_apps::door::FilesDoor`], read by
//! `alder_apps::door::parse` and nothing else. [`plan`] turns one into the folders to open and
//! the names to select in each; a location that is not an absolute, normalised UTF-8 path is
//! refused and counted, never repaired.
use alder_apps::door::FilesDoor;
use alder_fileops::{Name, Path};

/// One tab to open: a folder and the entries to select in it once it is listed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reveal {
    /// The folder to list.
    pub folder: Path,
    /// Names to select and scroll to, in the order asked. Empty: just the folder.
    pub names: Vec<Name>,
}

/// What a door asks for, and how much of it was refused.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// Tabs to open, the first to be shown.
    pub requests: Vec<Reveal>,
    /// Locations that were not usable. The edge reports the count and ignores them.
    pub refused: usize,
}

fn location(path: &std::path::Path) -> Option<Path> {
    Path::parse(path.to_str()?).ok()
}

/// Group a door's items by the folder that holds them, in the order first seen.
pub fn plan(door: &FilesDoor) -> Plan {
    let mut plan = Plan::default();
    match door {
        FilesDoor::Open(folder) => match location(folder) {
            Some(folder) => plan.requests.push(Reveal {
                folder,
                names: Vec::new(),
            }),
            None => plan.refused = plan.refused.saturating_add(1),
        },
        FilesDoor::Show(items) => {
            for item in items {
                let Some(path) = location(item) else {
                    plan.refused = plan.refused.saturating_add(1);
                    continue;
                };
                // The root has no parent: showing it is opening it.
                let (folder, name) = match (path.parent(), path.name()) {
                    (Some(parent), Some(name)) => (parent, Some(name.clone())),
                    _ => (path, None),
                };
                let at = plan.requests.iter().position(|r| r.folder == folder);
                let request = match at {
                    Some(i) => plan.requests.get_mut(i),
                    None => {
                        plan.requests.push(Reveal {
                            folder,
                            names: Vec::new(),
                        });
                        plan.requests.last_mut()
                    }
                };
                if let (Some(request), Some(name)) = (request, name)
                    && !request.names.contains(&name)
                {
                    request.names.push(name);
                }
            }
        }
    }
    plan
}
