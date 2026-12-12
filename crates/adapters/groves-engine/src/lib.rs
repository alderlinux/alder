//! Groves engine: the edge that carries out what the lifecycle machine
//! decides. It owns the filesystem paths, the bundled Distrobox scripts, the
//! definition store, the host's launchers and the Podman client.
//!
//! Groves never runs the `distrobox` command. Entering a grove is
//! an exec with a terminal over Podman's socket (`groves enter`, and the
//! built-in terminal).

mod error;
mod export;
mod host;
mod launch;
mod ops;
mod paths;
mod scripts;
mod store;
mod vscode;

pub use error::EngineError;
pub use export::Export;
pub use host::{gather_host, FlatpakMode};
pub use launch::{diagnose, enable_podman_socket, which};
pub use ops::{Engine, Snapshot};
pub use paths::Paths;
pub use scripts::install_scripts;
pub use store::{
    append_history, default_name, forget_history, load_default, load_definitions, load_history,
    save_default, save_definitions, set_default_by_name,
};
pub use vscode::{Need as VscodeNeed, Setup as VscodeSetup, FLATPAK_ID as VSCODE_FLATPAK_ID};
