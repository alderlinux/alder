//! Groves engine: the edge that carries out what the lifecycle machine
//! decides. It owns the filesystem paths, the bundled Distrobox scripts, the
//! definition store, the host's launchers and the Podman client.
//!
//! Groves never runs the `distrobox` command. Entering a grove with a
//! terminal runs `podman exec` in a host terminal for now; the embedded
//! terminal over a hijacked connection is backlog #13 and #21.

mod error;
mod host;
mod launch;
mod ops;
mod paths;
mod scripts;
mod store;

pub use error::EngineError;
pub use host::{gather_host, FlatpakMode};
pub use launch::{exec_shell_argv, open_terminal, open_vscode, which};
pub use ops::{Engine, Snapshot};
pub use paths::Paths;
pub use scripts::install_scripts;
pub use store::{load_default, load_definitions, save_default, save_definitions};
