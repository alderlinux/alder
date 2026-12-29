//! [`Watch`] over GIO file monitors.
//!
//! Each subscription gets a thread of its own, running a GLib main loop on a private main
//! context, so the caller needs no loop. Dropping the [`Subscription`] quits that loop and ends
//! the thread. A watch on a file is a watch on its folder, filtered to that file, so an atomic
//! save (a rename onto the file) is seen as one.

use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;

use alder_fileops::{Change, EntryKind, FsError, Path, Publisher, Subscription, Tree, Watch};
use gio::prelude::*;

use crate::convert;
use crate::fs::GioFs;

struct ThreadSlot(Mutex<Option<JoinHandle<()>>>);

impl ThreadSlot {
    fn new() -> Self {
        Self(Mutex::new(None))
    }

    fn set(&self, handle: JoinHandle<()>) {
        if let Ok(mut guard) = self.0.lock() {
            if let Some(prev) = guard.replace(handle) {
                let _ = prev.join();
            }
        } else {
            let _ = handle.join();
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
        {
            let _ = handle.join();
        }
    }
}

/// Quits the monitor's loop and joins its thread when the subscription is dropped (`TAU-A020`).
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
        {
            let _ = handle.join();
        }
    }
}

fn stamp_of(path: &Path) -> Option<alder_fileops::Stamp> {
    GioFs::new().stat(path).ok().map(|e| e.stamp)
}

fn translate(
    event: gio::FileMonitorEvent,
    file: &gio::File,
    other: Option<&gio::File>,
    place: &Path,
) -> Option<Change> {
    let path = convert::path_of(&file.path()?)?;
    let other_path = other
        .and_then(|o| o.path())
        .and_then(|p| convert::path_of(&p));
    match event {
        gio::FileMonitorEvent::Created | gio::FileMonitorEvent::MovedIn => Some(Change::Appeared {
            stamp: stamp_of(&path)?,
            path,
        }),
        gio::FileMonitorEvent::Changed | gio::FileMonitorEvent::AttributeChanged => {
            Some(Change::Changed {
                stamp: stamp_of(&path)?,
                path,
            })
        }
        gio::FileMonitorEvent::Deleted | gio::FileMonitorEvent::MovedOut => {
            Some(Change::Gone { path })
        }
        gio::FileMonitorEvent::Renamed => Some(Change::Renamed {
            from: path,
            to: other_path?,
        }),
        gio::FileMonitorEvent::Unmounted | gio::FileMonitorEvent::PreUnmount => {
            if event == gio::FileMonitorEvent::Unmounted {
                Some(Change::PlaceGone {
                    place: place.clone(),
                })
            } else {
                None
            }
        }
        // `ChangesDoneHint` only says a burst ended; the changes were already reported.
        gio::FileMonitorEvent::ChangesDoneHint => None,
        _ => None,
    }
}

fn run(
    place: Path,
    watched: Path,
    context: glib::MainContext,
    main_loop: glib::MainLoop,
    publisher: Publisher,
    ready: mpsc::Sender<Result<(), FsError>>,
) {
    let outcome = context.with_thread_default(|| {
        let monitor = convert::file(&watched)
            .monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE);
        let monitor = match monitor {
            Ok(m) => m,
            Err(e) => {
                // If nobody is listening there is nobody to tell.
                if let Err(_gone) = ready.send(Err(crate::error::map(&e, &watched))) {}
                return;
            }
        };
        let quit = main_loop.clone();
        let wanted = place.clone();
        monitor.connect_changed(move |_, file, other, event| {
            if let Some(change) = translate(event, file, other, &wanted)
                && change.concerns(&wanted)
                && !publisher.send(change)
            {
                quit.quit();
            }
        });
        // Report readiness from inside the loop, so a guard dropped at once finds it running.
        context.invoke(move || if let Err(_gone) = ready.send(Ok(())) {});
        main_loop.run();
        drop(monitor);
    });
    // A new context is not owned by another thread, so this cannot fail; if it did, `ready`
    // would be dropped unsent and the caller reports the failure.
    if let Err(_owned) = outcome {}
}

impl Watch for GioFs {
    fn watch(&mut self, place: &Path) -> Result<Subscription, FsError> {
        let kind = if place.is_root() {
            EntryKind::Folder
        } else {
            self.stat(place)?.kind
        };
        let watched = match kind {
            EntryKind::File | EntryKind::Link => place.parent().ok_or(FsError::IsRoot)?,
            EntryKind::Folder => place.clone(),
        };
        let context = glib::MainContext::new();
        let main_loop = glib::MainLoop::new(Some(&context), false);
        let slot = Arc::new(ThreadSlot::new());
        let (publisher, subscription) = Subscription::channel_guarded(Some(Box::new(Stop {
            main_loop: main_loop.clone(),
            slot: Arc::clone(&slot),
        })));
        let (tx, rx) = mpsc::channel();
        let place = place.clone();
        let handle = std::thread::Builder::new()
            .name("alder-fileops-watch".to_string())
            .spawn(move || run(place, watched, context, main_loop, publisher, tx))
            .map_err(|_| FsError::Io)?;
        slot.set(handle);
        match rx.recv() {
            Ok(Ok(())) => Ok(subscription),
            Ok(Err(e)) => Err(e),
            Err(_closed) => Err(FsError::Io),
        }
    }
}
