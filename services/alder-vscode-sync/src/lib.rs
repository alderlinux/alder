//! Per-user installer and updater for native VS Code (RFC 2026-12-27-native-vscode, #1520).
//!
//! Pure decision logic lives in [`core`]: Microsoft metadata JSON parsing, URL host allowlist
//! checks, SHA-256 digest verification, commit comparison, archive path and link confinement,
//! download-rule evaluation, process matching, and desktop-entry rendering.
//!
//! Filesystem staging, safe archive extraction, atomic directory exchange, and orchestration
//! live in [`sync`]. Host adapters (`curl`, `busctl`, `/proc`) live in [`system`].

pub mod core;
pub mod sync;
pub mod system;
