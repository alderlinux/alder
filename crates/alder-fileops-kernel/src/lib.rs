//! The decisions of file operations, as total functions over plain data.
//!
//! Ring 0: `no_std`, no dependencies, no floats, no panics. The caller (`alder-fileops`' job
//! machine) walks the filesystem and hands this crate integers, names and flags; this crate
//! decides, and the caller carries it out.
//!
//! # Public API
//!
//! - [`plan`]`(op, sources, destination, policy) -> Result<`[`Plan`]`, `[`Refusal`]`>`: one
//!   [`Step`] per source [`Source`], each an [`Action`].
//! - The answers of mockup `15d`: [`Answer`] (`Skip`, `Replace`, `KeepBoth`), [`Rest`] ("do the
//!   same for the rest") and [`Policy`]; [`ReplacePermit`], which only the dialog's Replace
//!   handler constructs; [`offered`] says which answers a [`Conflict`] accepts.
//! - [`fresh_name`], the name "Keep both" chooses.
//!
//! # Claims
//!
//! - F1 `plan_total`: every input has a result; there is one step per source entry.
//! - F2 `no_silent_overwrite`: an existing destination entry is replaced only by an
//!   [`Action::Replace`] carrying the [`ReplacePermit`] of an answer.
//! - F3 `identical_is_skipped`: byte-identical files are [`SkipReason::Identical`], whatever
//!   the answers.
//! - F4 `keep_both_is_fresh`: the chosen name exists neither at the destination nor among the
//!   plan's other outputs, and is the same for the same inputs.
//! - F6 `no_self_nesting`: a destination inside a selected folder is [`Refusal::IntoItself`].
//!
//! They are property-tested; the Lean proofs come with the proof toolchain (#78).
//!
//! What this crate assumes: that the caller's `identical` flag is a real byte comparison, and
//! that names compare as bytes (a case-insensitive filesystem needs the caller to fold case
//! before it interns names).

#![cfg_attr(not(test), no_std)]

extern crate alloc;

mod name;
mod plan;
mod step;
mod types;

pub use name::fresh_name;
pub use plan::{offered, plan};
pub use step::{Command, Event, Job, Progress, progress, step};
pub use types::{
    Action, Answer, Conflict, DeletePermit, Destination, EntryId, Kind, Name, Offered, Op, Plan,
    Policy, Refusal, ReplacePermit, Rest, SkipReason, Source, Step, Suggested, Target, Transfer,
};

#[cfg(test)]
extern crate std;

#[cfg(test)]
mod tests;
// measurement only
