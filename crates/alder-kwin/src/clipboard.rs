//! Put a picture on the clipboard from a process that has no window, over
//! `ext_data_control_v1`. A Wayland selection lives in the process that set it, so a thread stays
//! to answer pastes until something else is copied.

use std::fs::File;
use std::io::Write;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;

use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_seat::{self, WlSeat};
use wayland_client::{Connection, Dispatch, QueueHandle, event_created_child};
use wayland_protocols::ext::data_control::v1::client::{
    ext_data_control_device_v1::{self, ExtDataControlDeviceV1},
    ext_data_control_manager_v1::ExtDataControlManagerV1,
    ext_data_control_offer_v1::{self, ExtDataControlOfferV1},
    ext_data_control_source_v1::{self, ExtDataControlSourceV1},
};

const PNG: &str = "image/png";

struct State {
    bytes: Arc<[u8]>,
    /// Something else was copied, or the device is gone: the thread ends.
    done: bool,
    writers: Vec<JoinHandle<()>>,
}

impl State {
    fn reap_writers(&mut self) {
        while let Some(pos) = self.writers.iter().position(JoinHandle::is_finished) {
            let handle = self.writers.swap_remove(pos);
            if handle.join().is_err() {
                tracing::debug!("clipboard: writer thread panicked");
            }
        }
    }
}

impl Drop for State {
    fn drop(&mut self) {
        for handle in self.writers.drain(..) {
            if handle.join().is_err() {
                tracing::debug!("clipboard: writer thread panicked");
            }
        }
    }
}

static CLIPBOARD_WORKERS: OnceLock<Mutex<Vec<JoinHandle<()>>>> = OnceLock::new();

fn reap_clipboard_workers(pool: &Mutex<Vec<JoinHandle<()>>>) {
    loop {
        let next = pool.lock().ok().and_then(|mut guard| {
            let pos = guard.iter().position(JoinHandle::is_finished)?;
            Some(guard.swap_remove(pos))
        });
        let Some(handle) = next else {
            break;
        };
        if handle.join().is_err() {
            tracing::debug!("clipboard: background thread panicked");
        }
    }
}

/// Offer `png` as the clipboard's content, as `image/png`. Returns once the compositor has it.
///
/// # Errors
///
/// A sentence saying why the clipboard was not set: no Wayland session, or a compositor without
/// `ext_data_control_v1`.
pub fn copy_png(png: Arc<[u8]>) -> Result<(), String> {
    let conn = Connection::connect_to_env().map_err(|e| e.to_string())?;
    let (globals, mut queue) = registry_queue_init::<State>(&conn).map_err(|e| e.to_string())?;
    let qh = queue.handle();
    let seat: WlSeat = globals.bind(&qh, 1..=1, ()).map_err(|e| e.to_string())?;
    let manager: ExtDataControlManagerV1 =
        globals.bind(&qh, 1..=1, ()).map_err(|e| e.to_string())?;
    let device = manager.get_data_device(&seat, &qh, ());
    let source = manager.create_data_source(&qh, ());
    source.offer(PNG.to_owned());
    device.set_selection(Some(&source));
    let mut state = State {
        bytes: png,
        done: false,
        writers: Vec::new(),
    };
    queue.roundtrip(&mut state).map_err(|e| e.to_string())?;
    let pool = CLIPBOARD_WORKERS.get_or_init(|| Mutex::new(Vec::new()));
    reap_clipboard_workers(pool);
    let handle = std::thread::Builder::new()
        .name("alder-clipboard".to_owned())
        .spawn(move || {
            while !state.done {
                if let Err(e) = queue.blocking_dispatch(&mut state) {
                    tracing::warn!("clipboard: {e}");
                    break;
                }
            }
            source.destroy();
            device.destroy();
            if let Err(e) = conn.flush() {
                tracing::debug!("clipboard: {e}");
            }
        })
        .map_err(|e| e.to_string())?;
    if let Ok(mut guard) = pool.lock() {
        guard.push(handle);
    } else if handle.join().is_err() {
        tracing::debug!("clipboard: background thread panicked");
    }
    Ok(())
}

impl Dispatch<ExtDataControlSourceV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ExtDataControlSourceV1,
        event: ext_data_control_source_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_data_control_source_v1::Event::Send { mime_type, fd } => {
                if mime_type != PNG {
                    return;
                }
                let bytes = state.bytes.clone();
                state.reap_writers();
                // A slow reader must not stop the next paste or the cancel.
                match std::thread::Builder::new().spawn(move || {
                    if let Err(e) = File::from(fd).write_all(&bytes) {
                        tracing::debug!("clipboard: the reader went away: {e}");
                    }
                }) {
                    Ok(handle) => state.writers.push(handle),
                    Err(e) => tracing::warn!("clipboard: {e}"),
                }
            }
            ext_data_control_source_v1::Event::Cancelled => state.done = true,
            _ => {}
        }
    }
}

impl Dispatch<ExtDataControlDeviceV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ExtDataControlDeviceV1,
        event: ext_data_control_device_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            // Other clients' offers are not read.
            ext_data_control_device_v1::Event::Selection { id: Some(offer) }
            | ext_data_control_device_v1::Event::PrimarySelection { id: Some(offer) } => {
                offer.destroy();
            }
            ext_data_control_device_v1::Event::Finished => state.done = true,
            _ => {}
        }
    }

    event_created_child!(State, ExtDataControlDeviceV1, [
        ext_data_control_device_v1::EVT_DATA_OFFER_OPCODE => (ExtDataControlOfferV1, ()),
    ]);
}

impl Dispatch<ExtDataControlOfferV1, ()> for State {
    fn event(
        _: &mut Self,
        _: &ExtDataControlOfferV1,
        _: ext_data_control_offer_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ExtDataControlManagerV1, ()> for State {
    fn event(
        _: &mut Self,
        _: &ExtDataControlManagerV1,
        _: <ExtDataControlManagerV1 as wayland_client::Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlSeat, ()> for State {
    fn event(
        _: &mut Self,
        _: &WlSeat,
        _: wl_seat::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
