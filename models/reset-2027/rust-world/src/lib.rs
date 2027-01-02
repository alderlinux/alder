//! Design sketch — Step 4 world before Step 5 crate wiring.
//!
//! Standalone executable model for the cleaved 2027 Alder Reset daemons:
//! - `alder-updated`: digest-pinned `bootc` staging, post-stage digest verification,
//!   pre-greeter `Dark` and trial health rollback preserving last known-good.
//! - `alder-lockd`: fail-closed session lock, screen blanking, pre-greeter `Dark`
//!   input gating, `SIGKILL` helper death, per-step typist key routing, and
//!   displays/settings degraded-state faithfulness.

#![forbid(unsafe_code)]

pub mod oracle;
pub mod traced_fs;
pub mod world;
