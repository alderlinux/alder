//! Groves as Home backup's [`GroveSource`]: [`SessionGroves`] asks the Groves service over the
//! session bus.
//!
//! A backup or a restore runs on a worker thread, and a bus connection belongs to the thread
//! that made it, so each question opens its own `GroveClient` (the session bus connection is
//! shared underneath). When Groves cannot be reached the question fails and the caller treats
//! it as "no groves": the files are still backed up.

use alder_backup::{GroveRecord, GroveSettings, GroveSource, SourceError};
use alder_fileops::{Name, Path};
use groves_client::GroveClient;
use groves_core::port::{GroveRecords, GroveState, Groves, PortError};
use groves_core::record::Record;

/// How long a question waits for Groves to start and reach Podman.
const START_PATIENCE: std::time::Duration = std::time::Duration::from_secs(45);

/// How long a rebuilt grove may take to come up (an image to pull), and how long Groves may take to
/// list it at all.
const BUILD_PATIENCE: std::time::Duration = std::time::Duration::from_secs(20 * 60);
const LISTED_PATIENCE: std::time::Duration = std::time::Duration::from_secs(15);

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

/// Wait until the grove called `name` is no longer being created; a grove that ends in
/// error is a failure, whatever `Rebuild` answered.
fn until_built(client: &GroveClient, name: &str) -> Result<(), SourceError> {
    let failed = |words: &str| SourceError::Failed(words.to_owned());
    let started = std::time::Instant::now();
    loop {
        let seen = client
            .list()
            .map_err(|e| SourceError::Failed(e.to_string()))?
            .into_iter()
            .find(|g| g.name.as_str() == name);
        match seen.map(|g| g.state) {
            Some(GroveState::Running | GroveState::Stopped | GroveState::Updating) => {
                return Ok(());
            }
            Some(GroveState::Error | GroveState::ImageMissing) => {
                return Err(failed(
                    "Groves could not create it. Open Groves to see why and try again.",
                ));
            }
            Some(GroveState::Creating | GroveState::Deleting | GroveState::Other(_)) => {
                if started.elapsed() > BUILD_PATIENCE {
                    return Err(failed(
                        "It was still being created when Home backup stopped waiting.",
                    ));
                }
            }
            None => {
                if started.elapsed() > LISTED_PATIENCE {
                    return Err(failed("Groves did not list it after taking it on."));
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
}

impl GroveSource for SessionGroves {
    fn records(&self) -> Result<Vec<GroveRecord>, SourceError> {
        let failed = |e: PortError| SourceError::Failed(e.to_string());
        self.client()?
            .definitions()
            .map_err(failed)?
            .into_iter()
            .map(|r| {
                let name = Name::new(&r.name)
                    .map_err(|e| SourceError::Failed(format!("{}: {e:?}", r.name)))?;
                Ok(GroveRecord {
                    name,
                    image: r.image,
                    settings: GroveSettings::new(r.settings),
                })
            })
            .collect()
    }

    fn leave_out(&self) -> Result<Vec<Path>, SourceError> {
        GroveRecords::leave_out(&self.client()?)
            .map_err(|e| SourceError::Failed(e.to_string()))?
            .into_iter()
            .map(|p| Path::parse(&p).map_err(|e| SourceError::Failed(format!("{p}: {e:?}"))))
            .collect()
    }

    fn rebuild(&self, record: &GroveRecord) -> Result<(), SourceError> {
        let client = self.client()?;
        let wire = Record {
            name: record.name.as_str().to_owned(),
            image: record.image.clone(),
            settings: record.settings.json().clone(),
        };
        GroveRecords::rebuild(&client, &wire).map_err(|e| match e {
            PortError::NameTaken(_) => SourceError::NameTaken(record.name.clone()),
            other => SourceError::Failed(other.to_string()),
        })?;
        // `Rebuild` returns once Groves has taken the grove on; the image is pulled afterwards.
        // Rebuilt means it came up, so wait for that (#842).
        until_built(&client, record.name.as_str())
    }
}
