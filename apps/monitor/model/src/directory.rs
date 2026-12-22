//! Join Groves' identity and accounting snapshots by name, never row order.
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;

use alder_proc::{Bytes, CgroupPath, GroveKey};
use alder_view::{Chip, Dye, EmptyState, IconName, Monogram, Text, Tone};
use groves_core::curated::Tile;
use groves_core::port::{GroveInfo, GroveState, Resources};

use crate::{Activity, Grove, GroveView, MilliCores};

/// Only running entries participate in attribution. A failed lookup is
/// distinct from a successful reply with no groves.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Directory {
    pub(crate) running: BTreeMap<GroveKey, Grove>,
    pub(crate) inactive: Vec<GroveView>,
    pub(crate) updating: BTreeSet<GroveKey>,
    pub(crate) stopped: usize,
    available: bool,
    read_only: bool,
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

impl Directory {
    /// Take a snapshot through the supplied port. Never carry a previous
    /// identity or limit across a failed call.
    pub fn from_port(
        port: &(impl groves_core::port::Groves + groves_core::port::GroveResources),
    ) -> Self {
        port.list()
            .ok()
            .and_then(|entries| Self::join(entries, port.resources().ok()?))
            .unwrap_or_default()
    }

    /// A torn reply must not assign one container's resources to another
    /// grove. Return unavailable until a coherent pair of snapshots arrives.
    pub fn join(entries: Vec<GroveInfo>, resources: Vec<Resources>) -> Option<Self> {
        let mut by_name = BTreeMap::new();
        for r in resources {
            if by_name.insert(r.name.clone(), r).is_some() {
                return None;
            }
        }
        let mut result = Self {
            available: true,
            ..Self::default()
        };
        for entry in entries {
            let resource = by_name.remove(&entry.name)?;
            let key = GroveKey::new(entry.name.as_str());
            let monogram = Monogram::new(entry.monogram).ok()?;
            let dye = dye(entry.dye);
            let (tone, state) = match entry.state {
                GroveState::Running | GroveState::Updating => {
                    let cgroup = CgroupPath::parse(resource.cgroup?.as_str()).ok()?;
                    if cgroup.depth() == 0
                        || result
                            .running
                            .values()
                            .any(|g| g.cgroup.starts_with(&cgroup) || cgroup.starts_with(&g.cgroup))
                    {
                        return None;
                    }
                    if entry.state == GroveState::Updating {
                        result.updating.insert(key.clone());
                    }
                    result.running.insert(
                        key,
                        Grove {
                            cgroup,
                            monogram,
                            dye,
                            processor_limit: resource
                                .cpu_limit
                                .and_then(|n| NonZeroU32::new(n.get()))
                                .map(MilliCores),
                            memory_limit: resource.memory_limit.map(|n| Bytes::new(n.get())),
                            activity: Activity::Unknown,
                        },
                    );
                    continue;
                }
                GroveState::Stopped => {
                    result.stopped = result.stopped.checked_add(1)?;
                    (Tone::Neutral, "Stopped")
                }
                GroveState::Creating => (Tone::Info, "Creating"),
                GroveState::Deleting => (Tone::Warn, "Deleting"),
                GroveState::ImageMissing => (Tone::Warn, "Image missing"),
                GroveState::Error => (Tone::Danger, "Error"),
                GroveState::Other(_) => (Tone::Neutral, "Unavailable"),
            };
            if resource.cgroup.is_some() {
                return None;
            }
            result.inactive.push(GroveView {
                key,
                chip: Chip::Grove {
                    monogram,
                    dye,
                    name: Text::new(entry.name.as_str()),
                },
                status: Chip::Pill {
                    tone,
                    text: Text::new(state),
                },
                processor: None,
                memory: None,
            });
        }
        by_name.is_empty().then_some(result)
    }

    pub(crate) fn empty(&self) -> Option<EmptyState> {
        if !self.running.is_empty() || !self.inactive.is_empty() {
            return None;
        }
        Some(EmptyState {
            icon: IconName::new("boxes").ok()?,
            title: Text::new(if self.available {
                "No groves yet"
            } else {
                "Groves is unavailable"
            }),
            body: None,
            actions: Vec::new(),
        })
    }

    /// Groves to show but not to act on: a stop asked by name alone could reach
    /// a replacement of the same name (#438's boundary).
    #[must_use]
    pub fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }

    pub(crate) fn stoppable(&self) -> bool {
        !self.read_only
    }

    pub(crate) fn available(&self) -> bool {
        self.available
    }
}
