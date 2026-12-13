//! A per-pane recogniser. There is no command text, grid coordinate or clock
//! here: the edge supplies monotonic offsets and separately owns row validity.
use crate::{PaneId, State};
use std::time::Duration;

/// RFC `commands.notify-after` default until the preferences contract lands.
pub const NOTIFY_AFTER: Duration = Duration::from_secs(10);

/// Exit status reported by the shell, distinct from the PTY child's exit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status(pub u8);

/// One atomic observation, not the (unspecified) order of VTE signal callbacks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// A new prompt supersedes an incomplete command.
    Prompt,
    /// A command began at this monotonic offset.
    Start(Duration),
    /// End, possibly accompanied by the following prompt in the same batch.
    End {
        /// Monotonic offset at signal delivery.
        at: Duration,
        /// Missing or unsupported values do not imply success.
        status: Option<Status>,
        /// Whether the same batch also started the next prompt.
        prompt: bool,
    },
    /// Both edges and a new prompt in one verified, single-row batch. No clock interval.
    Coalesced(Status),
    /// Ambiguous or incomplete delivery: require another prompt.
    Lost,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(super) enum Phase {
    #[default]
    Unmarked,
    Ready,
    Running(Duration),
}

/// A completed command. A notification is a one-shot effect of this transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block {
    /// The end mark’s status, when known.
    pub status: Option<Status>,
    /// Absent for coalesced or out-of-order timestamps.
    pub elapsed: Option<Duration>,
    /// Duration to announce on this transition only.
    pub notification: Option<Duration>,
}

impl Block {
    /// Durations in the gutter are strictly over one second, including failures.
    pub fn time_label(self) -> Option<Duration> {
        self.elapsed.filter(|d| *d > Duration::from_secs(1))
    }
}

impl State {
    /// Consume a mark once, using tab visibility at completion, not keyboard focus.
    pub fn mark(&mut self, id: PaneId, mark: Mark, threshold: Duration) -> Option<Block> {
        let owner = self.owner(id)?;
        let tab = self.tabs.get_mut(&owner)?;
        let session = tab.root.get_mut(id)?;
        let previous = session.phase;
        session.phase = match mark {
            Mark::Prompt | Mark::End { prompt: true, .. } | Mark::Coalesced(_) => Phase::Ready,
            Mark::Start(at) if previous == Phase::Ready => Phase::Running(at),
            Mark::Start(_) | Mark::End { prompt: false, .. } | Mark::Lost => Phase::Unmarked,
        };
        session.running = matches!(session.phase, Phase::Running(_));
        let (status, elapsed) = match (previous, mark) {
            (Phase::Running(start), Mark::End { at, status, .. }) => {
                (status, at.checked_sub(start))
            }
            (Phase::Ready, Mark::Coalesced(status)) => (Some(status), None),
            _ => return None,
        };
        let hidden = self.active != Some(owner);
        tab.unseen_finish |= hidden;
        let notification = elapsed.filter(|time| hidden && status.is_some() && *time >= threshold);
        Some(Block {
            status,
            elapsed,
            notification,
        })
    }
}

#[cfg(test)]
mod tests;
