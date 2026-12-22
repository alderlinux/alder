//! Every configuration schema Alder ships, in one list: the desk's (`alder_config::areas`) and
//! each app's. `cargo xtask config-defaults`, `cargo xtask config-docs` and `alder-config` read
//! it, so an app's keys appear in validation, in the generated defaults and in the reference page
//! without a second copy of them.
//!
//! # Why a crate of its own
//!
//! `alder-config` cannot name an app's schema: the app's model crate depends on `alder-config`,
//! so that would be a cycle, and R5 forbids anything outside `apps/<name>/` from depending on an
//! app's crate. This crate sits above both: it depends on the model crates and on `alder-config`,
//! and the tools depend on it. `rings.toml` `[schemas]` names it, and `cargo xtask graph` allows
//! exactly those edges (and fails if it reaches an app's UI or binary crate).
//!
//! # Registering an app's schema (a change under `apps/` only)
//!
//! 1. Declare the schema in the app's model crate as a `pub static` [`Schema`], as Files and
//!    Welcome do. The keys live there and nowhere else.
//! 2. In `apps/schemas/Cargo.toml` add the model crate to `[dependencies]` and to `allowed-deps`.
//! 3. Add `&your_model::SCHEMA` to [`APPS`] below.
//! 4. Run `cargo xtask config-defaults` and `cargo xtask config-docs`, and commit the files they
//!    write (`image/rootfs/usr/share/alder/defaults/apps/<name>.toml`, the reference page).
//!
//! An area name that is already taken, by the desk or by another app, is refused: [`all`] returns
//! the error and a test fails. Nothing is discovered at run time: the list is compiled in.

use alder_config::{Schema, areas};

/// The apps' schemas, one line each. Keep them in the order the reference page lists them.
pub static APPS: [&Schema; 4] = [
    &alder_editor_model::settings::SCHEMA,
    &alder_files_model::project::FILES,
    &alder_terminal_model::settings::SCHEMA,
    &alder_welcome_model::SCHEMA,
];

/// Two schemas that claim the same area name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DuplicateArea(pub &'static str);

impl std::fmt::Display for DuplicateArea {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "the area `{}` is declared by more than one schema",
            self.0
        )
    }
}

impl std::error::Error for DuplicateArea {}

/// The desk's areas, then the apps', each name once.
pub fn all() -> Result<Vec<&'static Schema>, DuplicateArea> {
    merge(&areas::all(), &APPS)
}

/// The two lists joined in order; the first repeated area name is the error.
pub fn merge(
    desk: &[&'static Schema],
    apps: &[&'static Schema],
) -> Result<Vec<&'static Schema>, DuplicateArea> {
    let mut out: Vec<&'static Schema> = Vec::with_capacity(desk.len().saturating_add(apps.len()));
    for schema in desk.iter().chain(apps) {
        if out.iter().any(|s| s.area == schema.area) {
            return Err(DuplicateArea(schema.area.name()));
        }
        out.push(schema);
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
