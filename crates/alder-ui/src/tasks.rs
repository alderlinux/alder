//! Structured local-loop and blocking-pool tasks for GTK surfaces.
//!
//! Replaces detached `glib::spawn_future_local` and `gio::spawn_blocking` handles with
//! supervised [`LocalTask`] / [`TaskScope`] cancellation on teardown and GLib's shared
//! [`glib::ThreadPool`] for blocking work (`TAU-A020`).

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::{Arc, Mutex, OnceLock};
use std::task::{Context, Poll, Waker};
use std::thread::JoinHandle;

use gtk4::glib;

/// A blocking task already scheduled on GLib's shared thread pool.
pub type BlockingTask<T> = Pin<Box<dyn Future<Output = std::thread::Result<T>> + Send + 'static>>;

static BLOCKING_POOL: OnceLock<glib::ThreadPool> = OnceLock::new();

fn shared_pool() -> Result<&'static glib::ThreadPool, glib::Error> {
    if let Some(pool) = BLOCKING_POOL.get() {
        return Ok(pool);
    }
    let created = glib::ThreadPool::shared(None)?;
    Ok(BLOCKING_POOL.get_or_init(|| created))
}

/// Starts blocking work immediately on GLib's shared thread pool and returns an awaitable handle.
pub fn start_blocking<T, F>(func: F) -> BlockingTask<T>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    match shared_pool().and_then(|pool| pool.push_future(func)) {
        Ok(fut) => Box::pin(fut),
        Err(err) => Box::pin(std::future::ready(
            Err(Box::new(err) as Box<dyn Any + Send>),
        )),
    }
}

/// Runs blocking work on GLib's shared thread pool and awaits its result on the calling executor.
pub async fn spawn_blocking<T, F>(func: F) -> std::thread::Result<T>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    let pool = match shared_pool() {
        Ok(pool) => pool,
        Err(err) => return Err(Box::new(err)),
    };
    match pool.push_future(func) {
        Ok(fut) => fut.await,
        Err(err) => Err(Box::new(err)),
    }
}

/// Schedules blocking work on GLib's shared thread pool without detaching a raw OS thread.
pub fn push_blocking<F>(func: F) -> Result<(), glib::Error>
where
    F: FnOnce() + Send + 'static,
{
    let pool = shared_pool()?;
    let _queued = pool.push(func)?;
    Ok(())
}

/// Tracks dedicated background worker threads, reaping completed handles and joining remaining
/// ones when dropped (`TAU-A020`).
#[derive(Default)]
pub struct WorkerBag {
    handles: Mutex<Vec<JoinHandle<()>>>,
}

impl WorkerBag {
    /// Creates an empty worker bag.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Joins any worker threads that have already finished.
    pub fn reap(&self) {
        loop {
            let next = self.handles.lock().ok().and_then(|mut guard| {
                let pos = guard.iter().position(JoinHandle::is_finished)?;
                Some(guard.swap_remove(pos))
            });
            let Some(handle) = next else {
                break;
            };
            if let Err(_panic) = handle.join() {
                tracing::warn!("background worker thread panicked");
            }
        }
    }

    /// Spawns a tracked worker thread, reaping already-finished handles first.
    pub fn spawn<F>(&self, name: &str, func: F) -> std::io::Result<()>
    where
        F: FnOnce() + Send + 'static,
    {
        self.reap();
        let handle = std::thread::Builder::new()
            .name(name.to_owned())
            .spawn(func)?;
        if let Ok(mut guard) = self.handles.lock() {
            guard.push(handle);
        } else if let Err(_panic) = handle.join() {
            tracing::warn!("background worker thread panicked");
        }
        Ok(())
    }
}

impl Drop for WorkerBag {
    fn drop(&mut self) {
        let handles = match self.handles.get_mut() {
            Ok(vec) => std::mem::take(vec),
            Err(poisoned) => std::mem::take(poisoned.into_inner()),
        };
        for handle in handles {
            if handle.thread().id() != std::thread::current().id()
                && let Err(_panic) = handle.join()
            {
                tracing::warn!("background worker thread panicked");
            }
        }
    }
}

/// A single task running on a GLib main context; dropping it aborts the task if still running.
pub struct LocalTask {
    handle: Option<glib::JoinHandle<()>>,
    completed: Rc<Cell<bool>>,
}

impl LocalTask {
    /// Spawns `fut` on the thread-default GLib main context.
    pub fn spawn<F>(fut: F) -> Self
    where
        F: Future<Output = ()> + 'static,
    {
        let completed = Rc::new(Cell::new(false));
        let mark = Rc::clone(&completed);
        let handle = glib::spawn_future_local(async move {
            fut.await;
            mark.set(true);
        });
        Self {
            handle: Some(handle),
            completed,
        }
    }

    /// Cancels the task if it has not yet completed.
    pub fn abort(&mut self) {
        if !self.completed.get()
            && let Some(handle) = &self.handle
        {
            handle.abort();
            self.completed.set(true);
        }
    }
}

impl Drop for LocalTask {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take()
            && !self.completed.get()
        {
            handle.abort();
        }
    }
}

/// Owns a group of local GLib tasks, pruning finished ones automatically and aborting any
/// remaining in-flight tasks when dropped.
#[derive(Default)]
pub struct TaskScope {
    next_id: Cell<u64>,
    active: Rc<RefCell<BTreeMap<u64, LocalTask>>>,
}

impl TaskScope {
    /// Creates an empty task scope.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Spawns `fut` on the thread-default GLib main context under this scope.
    pub fn spawn<F>(&self, fut: F)
    where
        F: Future<Output = ()> + 'static,
    {
        let id = self.next_id.get().wrapping_add(1);
        self.next_id.set(id);
        let active = Rc::clone(&self.active);
        let task = LocalTask::spawn(async move {
            fut.await;
            let _done = active.borrow_mut().remove(&id);
        });
        self.active.borrow_mut().insert(id, task);
    }
}

thread_local! {
    static LOCAL_SCOPE: TaskScope = TaskScope::new();
}

/// Spawns `fut` on the thread-default GLib main context supervised by the thread-local
/// [`TaskScope`]. Completed tasks are pruned automatically; pending tasks are aborted on exit.
pub fn spawn_local<F>(fut: F)
where
    F: Future<Output = ()> + 'static,
{
    LOCAL_SCOPE.with(|scope| scope.spawn(fut));
}

struct InvokeSlot<T> {
    value: Option<T>,
    waker: Option<Waker>,
    done: bool,
}

struct InvokeFuture<T> {
    slot: Arc<Mutex<InvokeSlot<T>>>,
}

impl<T> Future for InvokeFuture<T> {
    type Output = Option<T>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let Ok(mut guard) = self.slot.lock() else {
            return Poll::Ready(None);
        };
        if guard.done {
            Poll::Ready(guard.value.take())
        } else {
            guard.waker = Some(cx.waker().clone());
            Poll::Pending
        }
    }
}

/// Runs `func` on `ctx` at `priority` and awaits its result without dropping a `glib::JoinHandle`.
pub async fn invoke_on<T, F>(
    ctx: &glib::MainContext,
    priority: glib::Priority,
    func: F,
) -> Option<T>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    let slot = Arc::new(Mutex::new(InvokeSlot {
        value: None,
        waker: None,
        done: false,
    }));
    let send = Arc::clone(&slot);
    ctx.invoke_with_priority(priority, move || {
        let value = func();
        if let Ok(mut guard) = send.lock() {
            guard.value = Some(value);
            guard.done = true;
            if let Some(waker) = guard.waker.take() {
                waker.wake();
            }
        }
    });
    InvokeFuture { slot }.await
}

static PROCESS_WORKERS: OnceLock<WorkerBag> = OnceLock::new();

/// Spawns a named background OS thread tracked by the process [`WorkerBag`], reaping finished
/// threads automatically.
pub fn spawn_thread<F>(name: &str, func: F) -> std::io::Result<()>
where
    F: FnOnce() + Send + 'static,
{
    PROCESS_WORKERS
        .get_or_init(WorkerBag::new)
        .spawn(name, func)
}
