//! Following an area through links: the folders of the file's chain are watched, the chain is
//! traced again after every event, and what is read goes through the reload machine.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::thread::JoinHandle;
use std::time::Duration;

use alder_config::reload::{Command, Event, State, step};
use alder_config::{ConfigStore, Publisher, Schema, Source, Subscription, Update};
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

struct ThreadSlot(Mutex<Option<JoinHandle<()>>>);

impl ThreadSlot {
    fn new() -> Self {
        Self(Mutex::new(None))
    }

    fn set(&self, handle: JoinHandle<()>) {
        if let Ok(mut guard) = self.0.lock() {
            if let Some(prev) = guard.replace(handle)
                && prev.join().is_err()
            {
                tracing::warn!("the previous configuration watch thread panicked");
            }
        } else if handle.join().is_err() {
            tracing::warn!("the configuration watch thread panicked");
        }
    }

    fn take(&self) -> Option<JoinHandle<()>> {
        self.0.lock().ok().and_then(|mut guard| guard.take())
    }
}

impl Drop for ThreadSlot {
    fn drop(&mut self) {
        if let Some(handle) = self.take()
            && handle.thread().id() != std::thread::current().id()
            && handle.join().is_err()
        {
            tracing::warn!("the configuration watch thread panicked");
        }
    }
}

/// Quits the loop and joins the watcher thread when the subscription is dropped (`TAU-A020`).
struct Stop {
    main_loop: glib::MainLoop,
    slot: Arc<ThreadSlot>,
}

impl Drop for Stop {
    fn drop(&mut self) {
        let ml = self.main_loop.clone();
        self.main_loop.context().invoke(move || ml.quit());
        self.main_loop.quit();
        if let Some(handle) = self.slot.take()
            && handle.thread().id() != std::thread::current().id()
            && handle.join().is_err()
        {
            tracing::warn!("the configuration watch thread panicked");
        }
    }
}

struct SettleTask(Option<glib::JoinHandle<()>>);

impl Drop for SettleTask {
    fn drop(&mut self) {
        if let Some(handle) = self.0.take() {
            handle.abort();
        }
    }
}

struct Watcher {
    store: Store,
    schema: Schema,
    state: Option<State>,
    publisher: Publisher,
    monitors: Vec<(PathBuf, gio::FileMonitor)>,
    ticket: u64,
    context: glib::MainContext,
    settle: Option<SettleTask>,
    quit: glib::MainLoop,
}

pub(crate) fn watch(store: &Store, schema: &Schema) -> Subscription {
    let state = store.initial_state(schema);
    let context = glib::MainContext::new();
    let main_loop = glib::MainLoop::new(Some(&context), false);
    let slot = Arc::new(ThreadSlot::new());
    let (publisher, subscription) = Subscription::channel_guarded(Some(Box::new(Stop {
        main_loop: main_loop.clone(),
        slot: Arc::clone(&slot),
    })));
    let (ready_tx, ready_rx) = mpsc::channel();
    let store = store.clone();
    let schema = *schema;
    fn spawn_watcher(slot: &ThreadSlot, f: impl FnOnce() + Send + 'static) -> std::io::Result<()> {
        let handle = std::thread::Builder::new()
            .name("alder-config-watch".to_owned())
            .spawn(f)?;
        slot.set(handle);
        Ok(())
    }

    if spawn_watcher(&slot, move || {
        let outcome = context.with_thread_default(|| {
            let w = Rc::new(RefCell::new(Watcher {
                store,
                schema,
                state: Some(state),
                publisher,
                monitors: Vec::new(),
                ticket: 0,
                context: glib::MainContext::ref_thread_default(),
                settle: None,
                quit: main_loop.clone(),
            }));
            // Watch first, then read: what changed in between is delivered.
            refresh(&w);
            // Report readiness from inside the loop, so a guard dropped at once finds it running
            // and never misses `MainLoop::quit()` before `MainLoop::run()` starts.
            context.invoke(move || {
                let _ = ready_tx.send(());
            });
            main_loop.run();
        });
        if outcome.is_err() {
            tracing::warn!("the configuration watch could not take its main context");
        }
    })
    .is_ok()
    {
        if ready_rx.recv().is_err() {
            tracing::warn!("the configuration watch did not start");
        }
    } else {
        tracing::warn!("could not start the configuration watch");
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
        if !g.publisher.send(update) {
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
    let handle = context.spawn_local(async move {
        glib::timeout_future(SETTLE).await;
        if w2.borrow().ticket == ticket {
            refresh(&w2);
        }
    });
    w.borrow_mut().settle = Some(SettleTask(Some(handle)));
}

static FOLLOW_POOL: OnceLock<glib::ThreadPool> = OnceLock::new();

fn follow_pool() -> Result<&'static glib::ThreadPool, glib::Error> {
    if let Some(pool) = FOLLOW_POOL.get() {
        return Ok(pool);
    }
    let pool = glib::ThreadPool::shared(None)?;
    Ok(FOLLOW_POOL.get_or_init(|| pool))
}

/// Stops a [`follow`](crate::Store::follow) and aborts its local task when dropped (`TAU-A020`).
pub struct Followed {
    stop: Arc<std::sync::atomic::AtomicBool>,
    task: Option<glib::JoinHandle<()>>,
}

impl Drop for Followed {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}

/// Calls `f` on the thread-default GLib main context for every update of `schema`, until the
/// returned [`Followed`] is dropped. The watch itself runs on a thread of its own; only `f`, which
/// need not be `Send`, runs on the caller's loop.
pub(crate) fn follow<F: Fn(Update) + 'static>(store: &Store, schema: &Schema, f: F) -> Followed {
    let mut sub = store.watch(schema);
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = stop.clone();
    let task = glib::spawn_future_local(async move {
        while !flag.load(std::sync::atomic::Ordering::Relaxed) {
            // The wait is on a pool thread; the subscription goes there and comes back.
            let waited = match follow_pool().and_then(|pool| {
                pool.push_future(move || {
                    let update = sub.next_within(Duration::from_millis(300));
                    (sub, update)
                })
            }) {
                Ok(fut) => fut.await,
                Err(_) => {
                    tracing::warn!("the configuration follower stopped");
                    return;
                }
            };
            let Ok((back, update)) = waited else {
                tracing::warn!("the configuration follower stopped");
                return;
            };
            sub = back;
            if let Some(update) = update
                && !flag.load(std::sync::atomic::Ordering::Relaxed)
            {
                f(update);
            }
        }
    });
    Followed {
        stop,
        task: Some(task),
    }
}
