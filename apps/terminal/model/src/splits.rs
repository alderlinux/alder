//! Divider positions belong to the split, not either of the leaves it separates.
use crate::{Axis, Command, Event, GroveName, PaneId, State, Target, Tree};

#[cfg(test)]
mod tests;

/// Destination of an explicit, named choice, retained across the port read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    /// A new tab.
    Tab,
    /// Beside or below this particular leaf.
    Split(PaneId, Axis),
}

/// A direction in the displayed pane tree, without wrapping.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// Previous column.
    Left,
    /// Next column.
    Right,
    /// Previous row.
    Up,
    /// Next row.
    Down,
}

/// Unique for the lifetime of a split, even when one side gains or loses leaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DividerId(pub(crate) PaneId);

/// The first child's share of the space available to both children.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Share(i32, i32);

impl Share {
    pub(crate) const HALF: Self = Self(1, 2);

    /// Ignore unallocated widgets and never collapse either child.
    pub fn new(first: i32, total: i32) -> Option<Self> {
        let last = total.checked_sub(1)?;
        (last >= 1).then(|| Self(first.clamp(1, last), total))
    }

    /// First child length at the new allocation, in the caller's units.
    pub fn position(self, total: i32) -> Option<i32> {
        let scaled = i64::from(total)
            .checked_mul(i64::from(self.0))?
            .checked_div(i64::from(self.1))?;
        Some(Self::new(i32::try_from(scaled).ok()?, total)?.0)
    }
}

/// A branch in the binary layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Divider {
    /// Identity for drag events.
    pub id: DividerId,
    /// Which way its children are arranged.
    pub axis: Axis,
    /// Proportion assigned to the left or top child.
    pub share: Share,
}

#[derive(Clone, Copy)]
struct Bounds {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl Bounds {
    fn overlap(self, other: Self, direction: Direction) -> Option<i32> {
        let overlap = match direction {
            Direction::Right if self.right == other.left => self
                .bottom
                .min(other.bottom)
                .checked_sub(self.top.max(other.top)),
            Direction::Down if self.bottom == other.top => self
                .right
                .min(other.right)
                .checked_sub(self.left.max(other.left)),
            Direction::Left => other.overlap(self, Direction::Right),
            Direction::Up => other.overlap(self, Direction::Down),
            Direction::Right | Direction::Down => None,
        };
        overlap.filter(|n| *n > 0)
    }
}

impl Tree {
    pub(crate) fn resize(&mut self, id: DividerId, share: Share) -> bool {
        let Tree::Split(divider, a, b) = self else {
            return false;
        };
        if divider.id == id {
            divider.share = share;
            true
        } else {
            a.resize(id, share) || b.resize(id, share)
        }
    }

    fn bounds(&self, rect: Bounds, out: &mut Vec<(PaneId, Bounds)>) -> Option<()> {
        match self {
            Self::Pane(s) => out.push((s.id, rect)),
            Self::Split(divider, a, b) => {
                let (mut first, mut second) = (rect, rect);
                match divider.axis {
                    Axis::Horizontal => {
                        first.right = rect.left.checked_add(
                            divider.share.position(rect.right.checked_sub(rect.left)?)?,
                        )?;
                        second.left = first.right;
                    }
                    Axis::Vertical => {
                        first.bottom = rect.top.checked_add(
                            divider.share.position(rect.bottom.checked_sub(rect.top)?)?,
                        )?;
                        second.top = first.bottom;
                    }
                }
                a.bounds(first, out)?;
                b.bounds(second, out)?;
            }
        }
        Some(())
    }

    // Use a common normalised space. Cross the longest shared edge, breaking
    // ties in display order; a corner alone is not a neighbour.
    pub(crate) fn neighbour(&self, pane: PaneId, direction: Direction) -> Option<PaneId> {
        let mut leaves = Vec::new();
        self.bounds(
            Bounds {
                left: 0,
                top: 0,
                right: 1 << 30,
                bottom: 1 << 30,
            },
            &mut leaves,
        )?;
        let (_, origin) = *leaves.iter().find(|(id, _)| *id == pane)?;
        leaves
            .into_iter()
            .rev()
            .filter_map(|(id, rect)| Some((id, origin.overlap(rect, direction)?)))
            .max_by_key(|(_, length)| *length)
            .map(|(id, _)| id)
    }
}

impl State {
    /// Whether directional keys currently belong to Terminal rather than the shell.
    pub fn is_split(&self) -> bool {
        matches!(
            self.active.and_then(|id| self.tree(id)),
            Some(Tree::Split(..))
        )
    }

    pub(crate) fn split_choice(&mut self, axis: Axis, choice: Option<GroveName>) -> Command {
        let Some(pane) = self.focused() else {
            return Command::None;
        };
        let Some(source) = self
            .active
            .and_then(|id| self.tree(id))
            .and_then(|tree| tree.get(pane))
        else {
            return Command::None;
        };
        let name = match (&source.target, choice) {
            (Target::Grove { name, .. }, None) => Some(name.clone()),
            (_, choice) => choice,
        };
        match name {
            Some(name) => Command::ReadGrove(name, Placement::Split(pane, axis)),
            None => self.event(Event::Split {
                pane,
                axis,
                target: Target::Host,
            }),
        }
    }
}
