//! Join Groves' identity and accounting snapshots by name, never row order.
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;

use alder_proc::{Bytes, CgroupPath, GroveKey};
use alder_view::{Chip, Dye, EmptyState, IconName, Monogram, Text, Tone};
use groves_core::curated::Tile;
use groves_core::jobs::{Pin, Readiness, Snapshot};
use groves_core::port::{GroveInfo, GroveState, Resources};

use crate::{Activity, Grove, GroveView, MilliCores};

/// Only running entries participate in attribution. A failed lookup is
/// distinct from a successful reply with no groves.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Directory {
    pub(crate) running: BTreeMap<GroveKey, Grove>,
    pub(crate) inactive: Vec<GroveView>,
    pub(crate) updating: BTreeSet<GroveKey>,
    pub(crate) pins: BTreeMap<GroveKey, Pin>,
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

fn is_hex_64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn container_id_from_cgroup(path: &CgroupPath) -> Option<&str> {
    path.segments().iter().find_map(|segment| {
        if is_hex_64(segment) {
            Some(segment.as_str())
        } else {
            segment
                .strip_prefix("libpod-")
                .and_then(|rest| rest.strip_suffix(".scope"))
                .filter(|id| is_hex_64(id))
        }
    })
}

impl Directory {
    /// Take a snapshot through the supplied port. Never carry a previous
    /// identity or limit across a failed call.
    pub fn from_port(
        port: &(
             impl groves_core::port::Groves
             + groves_core::port::GroveResources
             + groves_core::port::GroveJobs
         ),
    ) -> Self {
        let Ok(entries) = port.list() else {
            return Self::default();
        };
        let Ok(resources) = port.resources() else {
            return Self::default();
        };
        match port.snapshot() {
            Ok(snapshot) => {
                Self::join_with_snapshot(entries, resources, &snapshot).unwrap_or_default()
            }
            Err(_) => Self::join(entries, resources).unwrap_or_default(),
        }
    }

    /// Join `List`, `Resources` and a version-4 `Snapshot` so each confirmed running
    /// grove carries its exact [`Pin`] (#1402). Any mismatch across the three replies
    /// is treated as torn (`None`).
    pub fn join_with_snapshot(
        entries: Vec<GroveInfo>,
        resources: Vec<Resources>,
        snapshot: &Snapshot,
    ) -> Option<Self> {
        if snapshot.readiness != Readiness::Ready {
            return None;
        }
        let mut result = Self::join(entries, resources)?;
        let expected = result.running.len().checked_add(result.inactive.len())?;
        if snapshot.rows.len() != expected {
            return None;
        }
        let mut by_name = BTreeMap::new();
        for row in &snapshot.rows {
            if by_name.insert(row.name.as_str(), row).is_some() {
                return None;
            }
        }
        for (key, grove) in &result.running {
            let row = by_name.remove(key.as_str())?;
            let is_updating = result.updating.contains(key);
            let state_ok = if is_updating {
                row.state == GroveState::Updating
            } else {
                row.state == GroveState::Running
            };
            if !state_ok {
                return None;
            }
            if !is_updating && let Some(pin) = &row.pin {
                if let Some(id) = container_id_from_cgroup(&grove.cgroup)
                    && !id.eq_ignore_ascii_case(&pin.container)
                {
                    return None;
                }
                result.pins.insert(key.clone(), pin.clone());
            }
        }
        for inactive in &result.inactive {
            let row = by_name.remove(inactive.key.as_str())?;
            if matches!(row.state, GroveState::Running | GroveState::Updating) {
                return None;
            }
        }
        by_name.is_empty().then_some(result)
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

    /// Exact container identity for stopping a confirmed running grove (#1402).
    /// Returns `None` when the directory is unavailable, read-only, updating, or
    /// came from an interface without container pins.
    #[must_use]
    pub fn stop_target(&self, key: &GroveKey) -> Option<crate::apps::StopTarget> {
        if !self.available || self.read_only || self.updating.contains(key) {
            return None;
        }
        if !self.running.contains_key(key) {
            return None;
        }
        let pin = self.pins.get(key)?;
        Some(crate::apps::StopTarget {
            key: key.clone(),
            pin: pin.clone(),
        })
    }

    /// Whether any running grove in this directory carries a stoppable identity pin.
    #[must_use]
    pub fn stoppable(&self) -> bool {
        !self.read_only && self.available && !self.pins.is_empty()
    }

    pub(crate) fn available(&self) -> bool {
        self.available
    }
}
