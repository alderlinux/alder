//! What opens where, with which app: the targets, the offers, the plan and the port that carries
//! it out. See the crate documentation.
//!
//! Claims (property-tested, in `tests`): OP1 `plan_total`, OP2 `grove_stays_grove`, OP4
//! `one_label`; OP3 `door_round_trips` is in [`crate::door`].

mod choose;
mod launcher;
mod offer;
mod plan;
mod provider;
mod target;

pub use crate::door::{NewGroveDraft, StarterDistro};
pub use choose::{Choice, Choices, choices, plan_many};
pub use launcher::{FakeLauncher, LaunchError, Launcher, RunError, run};
pub use offer::{Detail, Offer, OpenLabel, Snapshot, What, offers};
pub use plan::{CODE_COMMAND, Launch, Refused, Step, plan};
pub use provider::{OpenProvider, command, commands, entry_id};
pub use target::{EntryKind, PathTarget, Role, Target, Url};

#[cfg(test)]
mod tests;
