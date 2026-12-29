//! What a job reports, and where it goes.

use crate::engine::{Engine, Export, Snapshot, VscodeNeed};
use groves_core::definition::Definition;
use groves_core::wire::{ContainerInspect, ContainerStats};
use groves_kernel::GroveId;
use std::sync::Arc;
use std::time::Duration;

/// The result of one background job, or an observation from a watcher. The presentation maps
/// each to its own message; the service never looks at how.
#[derive(Debug)]
pub enum Outcome {
    /// The engine connected, or why not.
    Connected(Result<Arc<Engine>, groves_model::diagnosis::Diagnosis>),
    /// Podman's socket was enabled; connect again.
    SocketEnabled,
    /// A container event: the picture is stale.
    PodmanChanged,
    /// Definitions and what Podman reports, or the error.
    Snapshot(Result<(Vec<Definition>, Snapshot), String>),
    /// Live samples of the running groves.
    Stats(Vec<ContainerStats>),
    /// A running container's inspection (its id, and the answer).
    Inspected(GroveId, String, Option<Box<ContainerInspect>>),
    /// A writable layer's size.
    Disk {
        /// The container.
        container_id: String,
        /// Bytes, when known.
        rw: Option<u64>,
    },
    /// How many updates a grove's container has, when known (#1020).
    Updates {
        /// The grove.
        id: GroveId,
        /// The container ID the reading came from.
        container_id: String,
        /// Available package updates, or `None` when the package manager could not be read.
        updates: Option<u32>,
    },
    /// A step of a long job: what and how far.
    Progress(GroveId, String, String),
    /// A create or rebuild ended.
    CreateDone(GroveId, Result<(), String>),
    /// A start ended.
    Started(GroveId, Result<(), String>),
    /// A line of the package manager's output.
    UpdateLog(GroveId, String),
    /// An update ended, after this long.
    UpdateDone(GroveId, Result<u32, String>, Duration),
    /// A removal ended; the note says what could not be tidied.
    Removed(GroveId, Result<(), String>, Option<String>),
    /// Something to tell the user.
    Toast(String),
    /// The exports on the host.
    Exports(Vec<Export>),
    /// The apps a grove offers to export.
    ExportChoices(GroveId, Result<Vec<groves_model::export::App>, String>),
    /// An export ended: what was done.
    ExportDone(GroveId, Result<Vec<String>, String>),
    /// A limits change ended, with what was asked for.
    LimitsDone(GroveId, Result<(), String>, Option<u32>, Option<u64>),
    /// What a running grove holds against its limit.
    LimitsUse(GroveId, Option<u64>),
    /// What VS Code still needs, and whether the user agreed before.
    CodeChecked(GroveId, VscodeNeed, bool, Option<String>),
    /// VS Code was set up, or why not.
    CodePrepared(GroveId, Result<(), String>, Option<String>),
}

/// Where outcomes go: a window's message queue, a test's channel, a service's own loop. Cheap to
/// clone, since every job takes one.
pub trait Sink: Clone + Send + 'static {
    /// Deliver one outcome. Never blocks on the receiver.
    fn emit(&self, outcome: Outcome);
}

impl Sink for std::sync::mpsc::Sender<Outcome> {
    fn emit(&self, outcome: Outcome) {
        // The receiver is gone when the service is shutting down; nobody is left to tell.
        drop(self.send(outcome));
    }
}
