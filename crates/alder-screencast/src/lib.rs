//! Edge, adapter: a live picture of one window, for the taskbar's hover cards (#245).
//!
//! KWin's `zkde_screencast_unstable_v1` turns a window (named by its uuid) into a PipeWire node;
//! this crate asks for that node on its own Wayland connection, reads the node with a PipeWire
//! stream, and hands the frames to the caller as [`Update`]s. Two threads do the work, so the
//! caller's main loop never waits on either: the Wayland one asks for the stream and watches for
//! `closed` and `failed`, the PipeWire one reads frames. The caller [`Stream::poll`]s.
//!
//! A stream that fails says so with [`Update::Failed`] or [`Update::Closed`]; what to show
//! instead is the caller's decision (`alder_shell_model::live`). Frames are shrunk
//! ([`frame::decimate`]) and rate-limited here, since a card is a few hundred pixels wide.
//!
//! Only SHM buffers are asked for (no modifiers offered), which KWin serves on any GPU, and
//! on llvmpipe, where there is no GPU path. Whether dmabuf import is worth it on real hardware is
//! a follow-up measured there.

pub mod frame;
mod pw;
mod wl;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

pub use frame::{Frame, PixelFormat};

/// What a stream tells its owner.
#[derive(Debug)]
pub enum Update {
    /// A frame (the newest; older ones that were not read yet are dropped).
    Frame(Frame),
    /// The compositor refused the stream, or reading it broke.
    Failed(String),
    /// The stream ended (the window closed, or the compositor stopped it).
    Closed,
}

/// How wide a delivered frame may be, in pixels. A card is about 216 logical pixels.
pub const MAX_WIDTH: u32 = 640;

/// A running stream of one window. Dropping it stops the threads (they end on their own, soon).
pub struct Stream {
    rx: Receiver<Update>,
    stop: Arc<AtomicBool>,
}

impl Stream {
    /// Asks KWin for a stream of the window with `uuid` (without braces) and returns at once.
    /// Whether it works is told by [`Stream::poll`].
    pub fn open(uuid: &str) -> Stream {
        let (tx, rx) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        // The thread ends by itself within a poll interval of the stop flag: nothing waits for it.
        let started = {
            let (uuid, stop, tx) = (uuid.to_owned(), stop.clone(), tx.clone());
            std::thread::Builder::new()
                .name("alder-screencast".to_owned())
                .spawn(move || wl::run(&uuid, &stop, &tx))
        };
        if let Err(e) = started {
            crate::say(&tx, Update::Failed(format!("cannot start the thread: {e}")));
        }
        Stream { rx, stop }
    }

    /// Everything that arrived since the last call, with only the newest frame kept.
    pub fn poll(&self) -> Vec<Update> {
        let mut out: Vec<Update> = Vec::new();
        while let Ok(u) = self.rx.try_recv() {
            if matches!(u, Update::Frame(_)) && matches!(out.last(), Some(Update::Frame(_))) {
                out.pop();
            }
            out.push(u);
        }
        out
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub(crate) type Updates = Sender<Update>;

/// Sends an update. The receiver is gone when the card was closed: nothing to tell, nobody to tell.
pub(crate) fn say(to: &Updates, update: Update) {
    if to.send(update).is_err() {
        tracing::debug!("a stream's owner is gone");
    }
}
