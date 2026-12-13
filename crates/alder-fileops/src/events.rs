//! A feed of events for the ports that tell the app when something changes by itself: devices
//! (#782) and servers (#783). [`Watch`](crate::Watch) has its own, older pair for [`Change`].
//!
//! An implementation keeps the [`Sender`]s of its subscribers and sends every event to each;
//! [`Sender::send`] says whether the subscriber is still there. The app keeps the [`Feed`] and
//! reads it when it is woken (`next`, `drain`); dropping it ends the subscription. Nothing blocks.
//!
//! [`Change`]: crate::Change

use std::sync::mpsc::{self, Receiver, Sender as Tx};

/// The receiving end of a subscription.
pub struct Feed<T> {
    events: Receiver<T>,
    /// Whatever the implementation needs dropped when the feed is (a monitor's stop signal).
    _guard: Option<Box<dyn Send>>,
}

impl<T> std::fmt::Debug for Feed<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Feed")
    }
}

/// The sending end an implementation keeps.
#[derive(Debug)]
pub struct Sender<T> {
    events: Tx<T>,
}

impl<T> Clone for Sender<T> {
    fn clone(&self) -> Self {
        Sender {
            events: self.events.clone(),
        }
    }
}

impl<T> Feed<T> {
    /// A connected pair.
    pub fn channel() -> (Sender<T>, Feed<T>) {
        Feed::channel_guarded(None)
    }

    /// A connected pair whose feed owns `guard`: dropping the feed drops it.
    pub fn channel_guarded(guard: Option<Box<dyn Send>>) -> (Sender<T>, Feed<T>) {
        let (events, rx) = mpsc::channel();
        (
            Sender { events },
            Feed {
                events: rx,
                _guard: guard,
            },
        )
    }

    /// The next event if one is waiting; never blocks.
    pub fn next(&self) -> Option<T> {
        self.events.try_recv().ok()
    }

    /// Every event waiting, oldest first.
    pub fn drain(&self) -> Vec<T> {
        self.events.try_iter().collect()
    }
}

impl<T> Sender<T> {
    /// Delivers an event; `false` if the feed was dropped.
    pub fn send(&self, event: T) -> bool {
        self.events.send(event).is_ok()
    }
}
