//! Groves-private pure model: card views, diagnosis, history, resource limits,
//! export formatting, reconciliation and coordinator logic (#1531).
//!
//! Shared cross-app types (`location`, `port`, `fake`, `record`, `definition`,
//! `jobs`, `curated`, `spec`, `wire`) stay in `groves-core`.

pub mod coordinator;
pub mod diagnosis;
pub mod export;
pub mod format;
pub mod history;
pub mod library;
pub mod limits;
pub mod profile;
pub mod reconcile;
pub mod stats;
pub mod update;
pub mod view;
