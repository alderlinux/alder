//! The Wayland half: bind the screencast global, ask for a window's stream, wait for its node.

use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

use wayland_client::{
    Connection, Dispatch, QueueHandle,
    globals::{GlobalListContents, registry_queue_init},
    protocol::wl_registry::WlRegistry,
};

use crate::{Update, Updates, pw};

mod proto {
    #[expect(
        clippy::single_component_path_imports,
        reason = "the generated code names it as `super::wayland_client`"
    )]
    use wayland_client;
    use wayland_client::protocol::*;

    pub mod __interfaces {
        use wayland_client::backend as wayland_backend;
        use wayland_client::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("protocols/zkde-screencast.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_client_code!("protocols/zkde-screencast.xml");
}
use proto::zkde_screencast_stream_unstable_v1::{
    self as stream_ev, ZkdeScreencastStreamUnstableV1,
};
use proto::zkde_screencast_unstable_v1::ZkdeScreencastUnstableV1;

/// The newest version we use; `stream_window` is in version 1.
const MAX_VERSION: u32 = 3;
/// `pointer`: the cursor is not drawn into the picture.
const POINTER_HIDDEN: u32 = 0;
const POLL_MS: i32 = 100;

struct State {
    updates: Updates,
    done: bool,
    reader: Option<(pw::Quit, JoinHandle<()>)>,
}

pub fn run(uuid: &str, stop: &AtomicBool, updates: &Updates) {
    let fail = |why: String| {
        tracing::warn!("screencast {uuid}: {why}");
        crate::say(updates, Update::Failed(why));
    };
    let conn = match Connection::connect_to_env() {
        Ok(c) => c,
        Err(e) => return fail(format!("no Wayland connection: {e}")),
    };
    let (globals, mut queue) = match registry_queue_init::<State>(&conn) {
        Ok(g) => g,
        Err(e) => return fail(format!("no registry: {e}")),
    };
    let qh = queue.handle();
    let Ok(screencast) = globals.bind::<ZkdeScreencastUnstableV1, _, _>(&qh, 1..=MAX_VERSION, ())
    else {
        return fail("the compositor has no zkde_screencast_unstable_v1".to_owned());
    };
    let stream = screencast.stream_window(uuid.to_owned(), POINTER_HIDDEN, &qh, ());
    let mut state = State {
        updates: updates.clone(),
        done: false,
        reader: None,
    };
    while !stop.load(Ordering::Relaxed) && !state.done {
        if queue.dispatch_pending(&mut state).is_err() || conn.flush().is_err() {
            fail("the Wayland connection broke".to_owned());
            break;
        }
        if let Some(guard) = conn.prepare_read() {
            let mut p = libc::pollfd {
                fd: guard.connection_fd().as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            // SAFETY: `p` is one valid pollfd and the count says so.
            let n = unsafe { libc::poll(&mut p, 1, POLL_MS) };
            if n > 0 {
                if guard.read().is_err() {
                    fail("the Wayland connection broke".to_owned());
                    break;
                }
            } else {
                drop(guard);
            }
        }
    }
    stream.close();
    if conn.flush().is_err() {
        tracing::debug!("the Wayland connection was already gone");
    }
    if let Some((quit, thread)) = state.reader.take() {
        quit.send();
        if thread.join().is_err() {
            tracing::warn!("the PipeWire reader panicked");
        }
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wayland_client::protocol::wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZkdeScreencastUnstableV1, ()> for State {
    fn event(
        _: &mut Self,
        _: &ZkdeScreencastUnstableV1,
        _: proto::zkde_screencast_unstable_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZkdeScreencastStreamUnstableV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ZkdeScreencastStreamUnstableV1,
        event: stream_ev::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            stream_ev::Event::Created { node } => {
                if state.reader.is_none() {
                    state.reader = pw::start(node, state.updates.clone());
                }
            }
            stream_ev::Event::Failed { error } => {
                crate::say(&state.updates, Update::Failed(error));
                state.done = true;
            }
            stream_ev::Event::Closed => {
                crate::say(&state.updates, Update::Closed);
                state.done = true;
            }
        }
    }
}
