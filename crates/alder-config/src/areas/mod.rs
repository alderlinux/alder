//! The desk's own areas: what the shell, Settings and the appearance service all read. An app's
//! area is declared in that app's model crate with the same types, so this crate never learns an
//! app's keys.
//!
//! # What is deliberately not a key
//!
//! Each of these has a better owner, so a second copy here would be a second source of truth:
//!
//! - **Default apps** are `~/.config/mimeapps.list`, and **startup apps** are
//!   `~/.config/autostart/*.desktop`: plain text that every toolkit already reads.
//! - **The display arrangement** (which screen is where, scale, refresh rate) is KScreen's.
//! - **Networks, paired devices, sound devices and power profiles** (the power *mode*; idle, lid
//!   and the power button are `power.toml`) are NetworkManager's,
//!   BlueZ's, PipeWire's and power-profiles-daemon's; Settings talks to them.
//! - **State**: window sizes, recent files and history are state, not configuration.

pub mod appearance;
pub mod apps;
pub mod backup;
pub mod desk;
pub mod input;
pub mod keys;
pub mod power;

use crate::Schema;

/// Every registered area (the desk's, then each core app's), in the order the reference page
/// lists them.
pub fn all() -> [&'static Schema; 10] {
    [
        &appearance::SCHEMA,
        &desk::SCHEMA,
        &input::SCHEMA,
        &keys::SCHEMA,
        &power::SCHEMA,
        &backup::SCHEMA,
        &apps::editor::SCHEMA,
        &apps::files::FILES,
        &apps::terminal::SCHEMA,
        &apps::welcome::SCHEMA,
    ]
}
