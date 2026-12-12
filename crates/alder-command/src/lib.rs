//! Commands, chords, contexts, the keymap and the one ranking function.
//!
//! The launcher and every app's command palette are the same machinery with different
//! providers. This crate holds it, with no toolkit and no world:
//!
//! - [`CommandId`], [`Context`], [`Chord`]: nominal types, a chord parsed from and
//!   formatted to the form shown on a keycap (`Ctrl+Shift+P`).
//! - [`Command`] and [`CommandTable`]: what an app can be told to do, and the JSON file
//!   the table is generated into (`/usr/share/alder/commands/<app-id>.json`).
//! - [`Keymap`]: the table's chords with the user's overrides.
//! - [`Provider`], [`rank`] and [`search`]: palette entries from any source, and the one
//!   function that orders them for a query.
//!
//! # Claims
//!
//! Each is property-tested in `tests`, and listed in `docs/verification.md`.
//!
//! - **KB1 `no_ambiguous_chord`.** In one context at most one enabled command answers a
//!   chord. A table or keymap that violates it cannot be built; an override that would is
//!   refused with [`CommandError::InTheWay`], naming the command in the way.
//! - **KB2 `palette_is_complete`.** [`Keymap::palette`] has an entry for every enabled
//!   command, and the keys beside it are the chord that [`Keymap::resolve`] runs it by.
//! - **KB3 `rank_is_a_function`.** [`rank`] gives the same order for the same query over
//!   the same candidates, however they are arranged; an exact prefix ranks above a
//!   subsequence.
//!
//! Global shortcuts stay KWin's. This crate knows only what an app does with a key once
//! the app has it.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod chord;
mod command;
mod error;
mod keymap;
mod rank;

pub use chord::Chord;
pub use command::{Command, CommandId, CommandTable, Context, FILE_VERSION};
pub use error::{ChordError, CommandError};
pub use keymap::Keymap;
pub use rank::{Candidate, Provider, Ranked, marks, rank, score, search};

#[cfg(test)]
mod tests;
