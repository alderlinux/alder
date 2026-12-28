//! Groves backend: Podman REST client, container engine, toolkit-free coordinator service,
//! and D-Bus service host (#1531). Private to `apps/groves/` (enforced by R5).

pub mod engine;
pub mod host;
pub mod podman;
pub mod service;
