//! Following an area through links: the folders of the file's chain are watched, the chain is
//! traced again after every event, and what is read goes through the reload machine.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::task::{Poll, Waker};
use std::time::Duration;

use alder_config::reload::{Command, Event, State, step};
use alder_config::{Publisher, Schema, Source, Subscription, Update};
use gio::prelude::*;

use crate::store::Store;
use crate::trace;

/// How long the folders must be quiet before the files are read. A `git checkout` writes its
/// files in one burst; reading after the burst means one read of the final state. A `git
/// checkout` of 20 files (12 areas and 8 under `apps/`) measured 2 to 3 ms from first to last
/// inotify event on the development machine, so 150 ms leaves a wide margin and the desk still
/// follows well inside a second.
pub const SETTLE: Duration = Duration::from_millis(150);

const SOURCES: [Source; 3] = [Source::User, Source::Admin, Source::Image];

/// Quits the loop when the subscription is dropped.
struct Stop(glib::MainLoop);

impl Drop for Stop {
    fn drop(&mut self) {
        self.0.quit();
    }
}

/// Wakes the follower when the watch thread has sent an update, or when it is dropped. A follower
/// that waited by asking again every so often would wake an idle desk for nothing (#1459).
#[derive(Default)]
struct Bell(Mutex<Option<Waker>>);

impl Bell {
    fn listener(&self) -> MutexGuard<'_, Option<Waker>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn ring(&self) {
        if let Some(waker) = self.listener().take() {
            waker.wake();
        }
    }
}

struct Watcher {
    store: Store,
    schema: Schema,
    state: Option<State>,
    publisher: Publisher,
    bell: Arc<Bell>,
    monitors: Vec<(PathBuf, gio::FileMonitor)>,
    ticket: u64,
    context: glib::MainContext,
    quit: glib::MainLoop,
}

pub(crate) fn watch(store: &Store, schema: &Schema) -> Subscription {
    watch_ringing(store, schema, Arc::default())
}

fn watch_ringing(store: &Store, schema: &Schema, bell: Arc<Bell>) -> Subscription {
    let state = store.initial_state(schema);
    let context = glib::MainContext::new();
    let main_loop = glib::MainLoop::new(Some(&context), false);
    let (publisher, subscription) =
        Subscription::channel_guarded(Some(Box::new(Stop(main_loop.clone()))));
    let (ready_tx, ready_rx) = mpsc::channel();
    let store = store.clone();
    let schema = *schema;
    let spawned = std::thread::Builder::new()
        .name("alder-config-watch".to_owned())
        .spawn(move || {
            let outcome = context.with_thread_default(|| {
                let w = Rc::new(RefCell::new(Watcher {
                    store,
                    schema,
                    state: Some(state),
                    publisher,
                    bell,
                    monitors: Vec::new(),
                    ticket: 0,
                    context: glib::MainContext::ref_thread_default(),
                    quit: main_loop.clone(),
                }));
                // Watch first, then read: what changed in between is delivered.
                refresh(&w);
                if ready_tx.send(()).is_err() {
                    return;
                }
                main_loop.run();
            });
            if outcome.is_err() {
                tracing::warn!("the configuration watch could not take its main context");
            }
        });
    if spawned.is_err() {
        tracing::warn!("could not start the configuration watch");
    } else if ready_rx.recv().is_err() {
        tracing::warn!("the configuration watch did not start");
    }
    subscription
}

/// Reads every layer, feeds the machine, publishes, and watches what the links now lead to.
fn refresh(w: &Rc<RefCell<Watcher>>) {
    if read_and_watch(w) {
        // New folders are watched now; anything that happened in them while they were not is
        // found by reading once more.
        schedule(w);
    }
}

/// One pass; true if monitors were added.
fn read_and_watch(w: &Rc<RefCell<Watcher>>) -> bool {
    let mut g = w.borrow_mut();
    let layers = g.store.read_layers(&g.schema);
    let Some(mut state) = g.state.take() else {
        return false;
    };
    let mut changed: Vec<String> = Vec::new();
    let mut speak = false;
    for (source, text) in layers {
        let event = match text {
            Some(text) => Event::Text { source, text },
            None => Event::Gone { source },
        };
        let (next, commands) = step(state, event);
        state = next;
        for c in commands {
            match c {
                Command::Apply { changed: keys, .. } => {
                    for k in keys {
                        if !changed.contains(&k) {
                            changed.push(k);
                        }
                    }
                    speak = true;
                }
                Command::Report(_) => speak = true,
                Command::Rewatch(_) => {}
            }
        }
    }
    let mut places: BTreeSet<PathBuf> = BTreeSet::new();
    for s in SOURCES {
        places.extend(trace::trace(&g.store.file(&g.schema, s)).places);
    }
    let wanted: Vec<alder_fileops::Path> =
        places.iter().filter_map(|p| trace::to_path(p)).collect();
    let (next, commands) = step(state, Event::Chain { places: wanted });
    state = next;
    let rewatch = commands.iter().any(|c| matches!(c, Command::Rewatch(_)));
    if speak {
        let update = Update {
            config: state.config().clone(),
            changed,
            diagnostics: state.diagnostics().to_vec(),
        };
        if g.publisher.send(update) {
            g.bell.ring();
        } else {
            g.quit.quit();
        }
    }
    g.state = Some(state);
    if rewatch {
        let mut added = false;
        let w2 = w.clone();
        g.monitors.retain(|(p, _)| places.contains(p));
        for place in places {
            if g.monitors.iter().any(|(p, _)| *p == place) {
                continue;
            }
            let m = gio::File::for_path(&place)
                .monitor_directory(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE);
            match m {
                Ok(m) => {
                    let w3 = w2.clone();
                    m.connect_changed(move |_, _, _, _| schedule(&w3));
                    g.monitors.push((place, m));
                    added = true;
                }
                Err(e) => tracing::warn!("cannot watch {}: {e}", place.display()),
            }
        }
        return added;
    }
    false
}

/// Reads once the folders have been quiet for [`SETTLE`]: a new event pushes the read back.
fn schedule(w: &Rc<RefCell<Watcher>>) {
    let (ticket, context) = {
        let mut g = w.borrow_mut();
        g.ticket = g.ticket.wrapping_add(1);
        (g.ticket, g.context.clone())
    };
    let w2 = w.clone();
    context.spawn_local(async move {
        glib::timeout_future(SETTLE).await;
        if w2.borrow().ticket == ticket {
            refresh(&w2);
        }
    });
}

/// Stops a [`follow`](crate::Store::follow) when dropped.
pub struct Followed {
    stop: Arc<AtomicBool>,
    bell: Arc<Bell>,
}

impl Drop for Followed {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.bell.ring();
    }
}

/// Calls `f` on the thread-default GLib main context for every update of `schema`, until the
/// returned [`Followed`] is dropped. The watch itself runs on a thread of its own; only `f`, which
/// need not be `Send`, runs on the caller's loop. Nothing on that loop runs while nothing changes.
pub(crate) fn follow<F: Fn(Update) + 'static>(store: &Store, schema: &Schema, f: F) -> Followed {
    let bell: Arc<Bell> = Arc::default();
    let sub = watch_ringing(store, schema, bell.clone());
    let stop: Arc<AtomicBool> = Arc::default();
    let followed = Followed {
        stop: stop.clone(),
        bell: bell.clone(),
    };
    glib::spawn_future_local(async move {
        loop {
            let next = std::future::poll_fn(|context| {
                // Listen first, then look: what arrives in between rings the bell.
                *bell.listener() = Some(context.waker().clone());
                if stop.load(Ordering::Acquire) {
                    return Poll::Ready(None);
                }
                sub.next()
                    .map_or(Poll::Pending, |update| Poll::Ready(Some(update)))
            })
            .await;
            let Some(update) = next else { return };
            f(update);
        }
    });
    followed
}
