//! Thread-safe channel delivering messages onto the default GLib main loop without `relm4` or
//! `tokio`. Uses `std::sync::mpsc` plus `glib::idle_add_once` so senders never run handlers
//! inline on the main thread (preventing re-entrant borrows).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, mpsc};

type Wake = Rc<dyn Fn()>;

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

thread_local! {
    static HANDLERS: RefCell<HashMap<u64, Wake>> = RefCell::new(HashMap::new());
}

struct WakeState {
    id: u64,
    pending: AtomicBool,
}

impl WakeState {
    fn schedule(self: &Arc<Self>) {
        if !self.pending.swap(true, Ordering::AcqRel) {
            let wake = Arc::clone(self);
            glib::idle_add_once(move || {
                wake.pending.store(false, Ordering::Release);
                let handler = HANDLERS.with(|h| h.borrow().get(&wake.id).cloned());
                if let Some(handler) = handler {
                    handler();
                }
            });
        }
    }
}

/// Cloneable, thread-safe handle for sending messages to the GTK main thread.
pub struct Sender<T> {
    tx: mpsc::Sender<T>,
    wake: Arc<WakeState>,
}

impl<T> Clone for Sender<T> {
    fn clone(&self) -> Self {
        Self {
            tx: self.tx.clone(),
            wake: Arc::clone(&self.wake),
        }
    }
}

impl<T: Send + 'static> Sender<T> {
    /// Enqueue `msg` and wake the default GLib main context.
    pub fn emit(&self, msg: T) {
        if self.tx.send(msg).is_ok() {
            self.wake.schedule();
        }
    }
}

/// Receiving half attached on the GTK main thread.
pub struct Receiver<T> {
    rx: mpsc::Receiver<T>,
    wake: Arc<WakeState>,
}

/// Keeps the main-loop handler registered until dropped.
pub struct Guard {
    id: u64,
}

impl Drop for Guard {
    fn drop(&mut self) {
        HANDLERS.with(|h| {
            h.borrow_mut().remove(&self.id);
        });
    }
}

impl<T: Send + 'static> Receiver<T> {
    /// Register `on_msg` to drain incoming messages on the GTK main loop.
    pub fn attach_local(self, on_msg: impl FnMut(T) + 'static) -> Guard {
        let id = self.wake.id;
        let rx = RefCell::new(self.rx);
        let on_msg = RefCell::new(on_msg);
        let wake_fn: Wake = Rc::new(move || {
            loop {
                let next = rx.borrow().try_recv();
                match next {
                    Ok(msg) => (on_msg.borrow_mut())(msg),
                    Err(mpsc::TryRecvError::Empty | mpsc::TryRecvError::Disconnected) => break,
                }
            }
        });
        HANDLERS.with(|h| {
            h.borrow_mut().insert(id, wake_fn);
        });
        // Drain anything emitted before `attach_local` ran.
        self.wake.schedule();
        Guard { id }
    }
}

/// Create a paired main-loop channel.
pub fn channel<T: Send + 'static>() -> (Sender<T>, Receiver<T>) {
    let (tx, rx) = mpsc::channel();
    let wake = Arc::new(WakeState {
        id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
        pending: AtomicBool::new(false),
    });
    (
        Sender {
            tx,
            wake: Arc::clone(&wake),
        },
        Receiver { rx, wake },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delivers_messages_from_background_and_reentrant_emit_in_order() {
        let (tx, rx) = channel::<u32>();
        let seen = Rc::new(RefCell::new(Vec::new()));
        let seen_c = Rc::clone(&seen);
        let tx_re = tx.clone();
        let _guard = rx.attach_local(move |n| {
            seen_c.borrow_mut().push(n);
            if n == 2 {
                tx_re.emit(3);
            }
        });
        tx.emit(1);
        let tx_bg = tx.clone();
        std::thread::spawn(move || tx_bg.emit(2)).join().unwrap();
        let ctx = glib::MainContext::default();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while seen.borrow().len() < 3 && std::time::Instant::now() < deadline {
            ctx.iteration(false);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(*seen.borrow(), vec![1, 2, 3]);
    }
}
