//! [`FakeConfig`]: a [`ConfigStore`] scripted from literal texts, for tests of everything that
//! reads or changes configuration.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use alder_fileops::Path;

use crate::config::{Config, Diagnostic, Layer, Source};
use crate::edit::{edit, unset};
use crate::reload::{Command, Event, State, step};
use crate::resolve::resolve;
use crate::schema::{Area, Key, Schema};
use crate::store::{ConfigStore, Publisher, SourceInfo, StoreError, Subscription, Update, Written};
use crate::value::Value;

#[derive(Default)]
struct Inner {
    files: BTreeMap<(Area, Source), String>,
    machines: BTreeMap<Area, (State, Vec<Publisher>)>,
    managed: BTreeMap<Area, (Path, Path)>,
    failing: bool,
}

/// A configuration store that lives in memory.
///
/// Script it with [`put`](FakeConfig::put) (a file changed on disk: subscribers hear of it),
/// [`remove`](FakeConfig::remove), [`manage`](FakeConfig::manage) (every `set` returns
/// [`StoreError::Managed`]) and [`fail_writes`](FakeConfig::fail_writes). The cases a test usually
/// wants are texts: no file at all (call nothing), a partial file, a file with a syntax error
/// (`"a = = 1"`), a file with one bad value, a file with unknown keys.
#[derive(Default)]
pub struct FakeConfig {
    inner: Mutex<Inner>,
}

fn user_path(area: Area) -> Path {
    Path::parse(&format!("/home/fake/.config/alder/{}", area.file()))
        .unwrap_or_else(|_| Path::root())
}

fn store_path(area: Area) -> Path {
    Path::parse(&format!("/home/fake/dotfiles/{}", area.file())).unwrap_or_else(|_| Path::root())
}

impl FakeConfig {
    pub fn new() -> FakeConfig {
        FakeConfig::default()
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The text of a layer's file for an area now, if there is one.
    pub fn text(&self, schema: &Schema, source: Source) -> Option<String> {
        self.lock().files.get(&(schema.area, source)).cloned()
    }

    /// A file appears or changes on disk (any layer). Subscribers are told.
    pub fn put(&self, schema: &Schema, source: Source, text: &str) {
        let mut g = self.lock();
        g.files.insert((schema.area, source), text.to_owned());
        deliver(
            &mut g,
            schema,
            Event::Text {
                source,
                text: text.to_owned(),
            },
        );
    }

    /// A file goes away.
    pub fn remove(&self, schema: &Schema, source: Source) {
        let mut g = self.lock();
        g.files.remove(&(schema.area, source));
        deliver(&mut g, schema, Event::Gone { source });
    }

    /// The area's file becomes a link into a read-only store.
    pub fn manage(&self, schema: &Schema) {
        self.lock().managed.insert(
            schema.area,
            (user_path(schema.area), store_path(schema.area)),
        );
    }

    /// Every write fails with an I/O error (or stops failing).
    pub fn fail_writes(&self, failing: bool) {
        self.lock().failing = failing;
    }

    fn change(
        &self,
        schema: &Schema,
        make: impl FnOnce(&str) -> Result<String, crate::edit::EditError>,
    ) -> Result<Written, StoreError> {
        let mut g = self.lock();
        if let Some((link, target)) = g.managed.get(&schema.area) {
            return Err(StoreError::Managed {
                link: link.clone(),
                target: target.clone(),
            });
        }
        if g.failing {
            return Err(StoreError::Io("the disk refused the write".to_owned()));
        }
        let before = g.files.get(&(schema.area, Source::User)).cloned();
        let new = make(before.as_deref().unwrap_or("")).map_err(StoreError::Edit)?;
        if before.as_deref() == Some(new.as_str()) || (before.is_none() && new.is_empty()) {
            return Ok(Written::Unchanged);
        }
        g.files.insert((schema.area, Source::User), new.clone());
        deliver(
            &mut g,
            schema,
            Event::Text {
                source: Source::User,
                text: new,
            },
        );
        Ok(Written::Changed)
    }
}

fn deliver(g: &mut Inner, schema: &Schema, event: Event) {
    let Some((state, subs)) = g.machines.get_mut(&schema.area) else {
        return;
    };
    let (next, commands) = step(state.clone(), event);
    *state = next;
    let mut changed = Vec::new();
    let mut speak = false;
    for c in commands {
        match c {
            Command::Apply { changed: keys, .. } => {
                changed = keys;
                speak = true;
            }
            Command::Report(_) => speak = true,
            Command::Rewatch(_) => {}
        }
    }
    if speak {
        let update = Update {
            config: state.config().clone(),
            changed,
            diagnostics: state.diagnostics().to_vec(),
        };
        subs.retain(|p| p.send(update.clone()));
    }
}

impl ConfigStore for FakeConfig {
    fn get(&self, schema: &Schema) -> (Config, Vec<Diagnostic>) {
        let g = self.lock();
        let layers: Vec<Layer<'_>> = g
            .files
            .iter()
            .filter(|((a, _), _)| *a == schema.area)
            .map(|((_, source), text)| Layer {
                source: *source,
                text,
            })
            .collect();
        resolve(schema, &layers)
    }

    fn set(&self, schema: &Schema, key: &Key, value: Value) -> Result<Written, StoreError> {
        self.change(schema, |text| edit(text, key, value))
    }

    fn unset(&self, schema: &Schema, key: &Key) -> Result<Written, StoreError> {
        self.change(schema, |text| unset(text, key))
    }

    fn source(&self, schema: &Schema) -> SourceInfo {
        let g = self.lock();
        if let Some((link, target)) = g.managed.get(&schema.area) {
            return SourceInfo::Managed {
                link: link.clone(),
                target: target.clone(),
            };
        }
        if g.files.contains_key(&(schema.area, Source::User)) {
            SourceInfo::File(user_path(schema.area))
        } else {
            SourceInfo::Absent
        }
    }

    fn watch(&self, schema: &Schema) -> Subscription {
        let mut g = self.lock();
        let (publisher, subscription) = Subscription::channel();
        if !g.machines.contains_key(&schema.area) {
            let mut state = State::new(*schema);
            for ((a, source), text) in &g.files {
                if *a == schema.area {
                    let (next, _) = step(
                        state,
                        Event::Text {
                            source: *source,
                            text: text.clone(),
                        },
                    );
                    state = next;
                }
            }
            g.machines.insert(schema.area, (state, Vec::new()));
        }
        if let Some((_, subs)) = g.machines.get_mut(&schema.area) {
            subs.push(publisher);
        }
        subscription
    }
}
