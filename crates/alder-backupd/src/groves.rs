//! Groves as Home backup's [`GroveSource`]: [`SessionGroves`] asks the Groves service over the
//! session bus.
//!
//! A backup or a restore runs on a worker thread, and a bus connection belongs to the thread
//! that made it, so each question opens its own `GroveClient` (the session bus connection is
//! shared underneath). When Groves cannot be reached the question fails and the caller treats
//! it as "no groves": the files are still backed up.

use alder_backup::{GroveRecord, GroveSource, SourceError};
use alder_fileops::Path;
use groves_client::GroveClient;
use groves_core::port::PortError;

/// How long a question waits for Groves to start and reach Podman.
const START_PATIENCE: std::time::Duration = std::time::Duration::from_secs(45);

type Connect = dyn Fn() -> Result<GroveClient, PortError> + Send + Sync;

/// Asks Groves, one connection per question.
pub struct SessionGroves {
    connect: Box<Connect>,
}

impl SessionGroves {
    /// Ask the Groves service on the session bus about the account at `home`.
    #[must_use]
    pub fn new(home: std::path::PathBuf) -> Self {
        let groves = home.join("Groves");
        Self::with(move || {
            GroveClient::connect(groves_core::location::Roots {
                home: home.clone(),
                groves: groves.clone(),
            })
            // Groves may not be running: the bus starts it, and the question waits for it.
            .map(|c| c.with_timeout(30_000).with_autostart(START_PATIENCE))
        })
    }

    /// Ask through whatever `connect` makes (a private connection in a test).
    #[must_use]
    pub fn with(
        connect: impl Fn() -> Result<GroveClient, PortError> + Send + Sync + 'static,
    ) -> Self {
        Self {
            connect: Box::new(connect),
        }
    }

    fn client(&self) -> Result<GroveClient, SourceError> {
        (self.connect)().map_err(|e| SourceError::Failed(e.to_string()))
    }
}

impl GroveSource for SessionGroves {
    fn records(&self) -> Result<Vec<GroveRecord>, SourceError> {
        self.client()?.records()
    }

    fn leave_out(&self) -> Result<Vec<Path>, SourceError> {
        self.client()?.leave_out()
    }

    fn rebuild(&self, record: &GroveRecord) -> Result<(), SourceError> {
        self.client()?.rebuild(record)
    }
}
