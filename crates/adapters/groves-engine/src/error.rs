/// What can go wrong in the engine.
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    /// Podman said no.
    #[error(transparent)]
    Podman(#[from] groves_podman::Error),
    /// The filesystem said no.
    #[error("{what}: {source}")]
    Io {
        /// What was being done.
        what: String,
        /// Why it failed.
        source: std::io::Error,
    },
    /// The definition file is unreadable.
    #[error(transparent)]
    Definition(#[from] groves_core::definition::DefinitionError),
    /// The grove's setup did not finish.
    #[error("the grove's first start did not complete: {0}")]
    SetupFailed(String),
    /// A container with this name exists and is not this grove's.
    #[error("a container called {0} already exists; Groves does not touch it")]
    NameTaken(String),
    /// The user cancelled.
    #[error("cancelled")]
    Cancelled,
    /// There is no terminal on the host to open (or Groves may not start one).
    #[error("no terminal was found on this computer")]
    NoTerminal,
    /// An editor or terminal could not be launched.
    #[error("{0}")]
    Launch(String),
}

impl EngineError {
    pub(crate) fn io(what: impl Into<String>, source: std::io::Error) -> Self {
        Self::Io {
            what: what.into(),
            source,
        }
    }
}
