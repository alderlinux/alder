//! Frost: blur behind a surface. GTK 4.24 asks KWin for it itself, with `ext-background-effect-v1`,
//! for a surface whose stylesheet draws a `backdrop-filter` (see `css.rs`); there is no protocol code
//! of Alder's in a shell process. What Alder decides is *whether* to be frosted: only when the
//! compositor can blur. Without it the stylesheet uses the opaque `solid-*` colours, so a
//! surface is never see-through and unblurred.
//!
//! Alder's own request for the same surface is a protocol error: GTK already holds the one effect
//! object a surface may have (measured on KWin 6.8.4 and GTK 4.24.2). Do not add one.
//!
//! The check uses its own, pure-Rust Wayland connection, not GTK's: linking `libwayland-client`
//! ahead of gtk4-layer-shell breaks layer surfaces.

use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry;
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols::ext::background_effect::v1::client::ext_background_effect_manager_v1::{
    self, Capability, ExtBackgroundEffectManagerV1,
};

#[derive(Default)]
struct Probe {
    blur: bool,
    changed: bool,
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Probe {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ExtBackgroundEffectManagerV1, ()> for Probe {
    fn event(
        state: &mut Self,
        _: &ExtBackgroundEffectManagerV1,
        event: ext_background_effect_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let ext_background_effect_manager_v1::Event::Capabilities { flags } = event {
            let next = flags
                .into_result()
                .is_ok_and(|f| f.contains(Capability::Blur));
            if next != state.blur {
                state.blur = next;
                state.changed = true;
            }
        }
    }
}

/// Whether the compositor can blur right now: it advertises `ext-background-effect-v1` *and* its
/// `capabilities` include blur. KWin 6.8.4 advertises the global with capabilities 0 while its blur
/// effect is not loaded (by default under a software renderer, as in the VM), so the global alone is
/// not enough.
pub fn supported() -> bool {
    let Ok(conn) = Connection::connect_to_env() else {
        return false;
    };
    let Ok((globals, mut queue)) = registry_queue_init::<Probe>(&conn) else {
        return false;
    };
    let qh = queue.handle();
    let Ok(_mgr) = globals.bind::<ExtBackgroundEffectManagerV1, _, _>(&qh, 1..=1, ()) else {
        return false;
    };
    let mut probe = Probe::default();
    queue.roundtrip(&mut probe).is_ok() && probe.blur
}

/// Watch `ext-background-effect-v1` `capabilities` events on a dedicated Wayland connection and
/// invoke `on_change` whenever compositor blur support flips dynamically (#1541).
///
/// Returns `None` when no compositor or background-effect global is available.
pub fn watch(on_change: impl Fn(bool) + Send + 'static) -> Option<std::thread::JoinHandle<()>> {
    let conn = Connection::connect_to_env().ok()?;
    let (globals, mut queue) = registry_queue_init::<Probe>(&conn).ok()?;
    let qh = queue.handle();
    let mgr = globals
        .bind::<ExtBackgroundEffectManagerV1, _, _>(&qh, 1..=1, ())
        .ok()?;
    let mut probe = Probe::default();
    queue.roundtrip(&mut probe).ok()?;
    probe.changed = false;
    Some(std::thread::spawn(move || {
        let _keep = mgr;
        while queue.blocking_dispatch(&mut probe).is_ok() {
            if probe.changed {
                probe.changed = false;
                on_change(probe.blur);
            }
        }
    }))
}
