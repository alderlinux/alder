//! The reload machine: sans-IO, `step(State, Event) -> (State, Vec<Command>)`. The adapter
//! feeds it what it read; it says what to apply, what to report and what to watch.
//!
//! The state holds the last text of every layer that parsed and the last good value of every key,
//! so a file that breaks never changes the desk (claim CF2).

use std::collections::BTreeMap;

use alder_fileops::Path;

use crate::config::{Config, Diagnostic, Layer, Source};
use crate::resolve::{resolve, syntax_problem};
use crate::schema::Schema;
use crate::value::Severity;

/// What happened on disk.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// A layer's file was read; this is its text.
    Text { source: Source, text: String },
    /// A layer's file is gone (or was never there).
    Gone { source: Source },
    /// The chain of links behind the files changed: these are the places to watch now.
    Chain { places: Vec<Path> },
}

/// What the adapter does next.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Tell subscribers: the new configuration and the paths of the keys that changed. Only sent
    /// when at least one key changed.
    Apply {
        config: Config,
        changed: Vec<String>,
    },
    /// The diagnostics now in force (an empty list clears a banner). Only sent when they differ
    /// from the last report.
    Report(Vec<Diagnostic>),
    /// Watch these places instead of the ones watched before.
    Rewatch(Vec<Path>),
}

/// The machine's memory.
#[derive(Clone, Debug)]
pub struct State {
    schema: Schema,
    /// The last text of each layer that parsed.
    texts: BTreeMap<Source, String>,
    /// The syntax problem of a layer whose newest text did not parse.
    broken: BTreeMap<Source, Diagnostic>,
    config: Config,
    reported: Vec<Diagnostic>,
    watching: Vec<Path>,
    seen: bool,
}

impl State {
    /// A machine that knows nothing yet: every key at its default.
    pub fn new(schema: Schema) -> State {
        let (config, _) = resolve(&schema, &[]);
        State {
            schema,
            texts: BTreeMap::new(),
            broken: BTreeMap::new(),
            config,
            reported: Vec::new(),
            watching: Vec::new(),
            seen: false,
        }
    }

    /// The effective configuration now.
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// The diagnostics last reported.
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.reported
    }

    fn layers(&self) -> Vec<Layer<'_>> {
        self.texts
            .iter()
            .map(|(source, text)| Layer {
                source: *source,
                text,
            })
            .collect()
    }
}

/// One step of the machine. Total.
pub fn step(mut state: State, event: Event) -> (State, Vec<Command>) {
    let mut commands = Vec::new();
    match event {
        Event::Chain { places } => {
            if places != state.watching {
                state.watching = places.clone();
                commands.push(Command::Rewatch(places));
            }
            return (state, commands);
        }
        Event::Gone { source } => {
            state.texts.remove(&source);
            state.broken.remove(&source);
        }
        Event::Text { source, text } => match syntax_problem(source, &text) {
            None => {
                state.broken.remove(&source);
                state.texts.insert(source, text);
            }
            // The text before stays in force.
            Some(problem) => {
                state.broken.insert(source, problem);
            }
        },
    }
    let (resolved, mut diagnostics) = resolve(&state.schema, &state.layers());
    diagnostics.extend(state.broken.values().cloned());
    diagnostics.sort_by_key(|d| (d.source, d.line, d.column));
    let mut next = resolved;
    if state.seen {
        // A key whose value is wrong keeps the value it had, not the one below it.
        for d in diagnostics
            .iter()
            .filter(|d| d.severity() == Severity::Error)
        {
            if let Some(key) = d.key.as_deref().and_then(|k| state.schema.key(k))
                && let Some(prior) = state.config.values.get(key.path)
            {
                next.values.insert(key.path.to_owned(), prior.clone());
            }
        }
    }
    state.seen = true;
    let changed = next.changed_from(&state.config, &state.schema);
    state.config = next;
    if !changed.is_empty() {
        commands.push(Command::Apply {
            config: state.config.clone(),
            changed,
        });
    }
    if diagnostics != state.reported {
        state.reported = diagnostics.clone();
        commands.push(Command::Report(diagnostics));
    }
    (state, commands)
}
