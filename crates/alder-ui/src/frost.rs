//! Frost: asking KWin to blur what is behind a surface, with `ext-background-effect-v1`
//! (KWin 6.7 and later). The surface keeps its translucent frost colour; the compositor blurs the
//! wallpaper and windows behind it. Without the protocol the stylesheet's opaque `solid-*` colours
//! are used instead ([`crate::stylesheet`] with `blur` false), so a surface is never see-through
//! and unblurred.

use gdk4_wayland::prelude::*;
use gdk4_wayland::{WaylandDisplay, WaylandSurface};
use gtk::prelude::*;
use gtk4 as gtk;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_compositor, wl_region, wl_registry};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols::ext::background_effect::v1::client::{
    ext_background_effect_manager_v1::{self, Capability, ExtBackgroundEffectManagerV1},
    ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1,
};

#[derive(Default)]
struct State {
    blur: bool,
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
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
impl Dispatch<ExtBackgroundEffectManagerV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ExtBackgroundEffectManagerV1,
        event: ext_background_effect_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let ext_background_effect_manager_v1::Event::Capabilities { flags } = event else {
            return;
        };
        state.blur = flags
            .into_result()
            .is_ok_and(|f| f.contains(Capability::Blur));
    }
}
impl Dispatch<ExtBackgroundEffectSurfaceV1, ()> for State {
    fn event(
        _: &mut Self,
        _: &ExtBackgroundEffectSurfaceV1,
        _: <ExtBackgroundEffectSurfaceV1 as wayland_client::Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
impl Dispatch<wl_compositor::WlCompositor, ()> for State {
    fn event(
        _: &mut Self,
        _: &wl_compositor::WlCompositor,
        _: wl_compositor::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
impl Dispatch<wl_region::WlRegion, ()> for State {
    fn event(
        _: &mut Self,
        _: &wl_region::WlRegion,
        _: wl_region::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

fn connection() -> Option<Connection> {
    let display = gtk::gdk::Display::default()?
        .downcast::<WaylandDisplay>()
        .ok()?;
    let backend = display.wl_display()?.backend().upgrade()?;
    Some(Connection::from_backend(backend))
}

/// Whether the compositor offers blur. Asks once; cheap.
pub fn supported() -> bool {
    let Some(conn) = connection() else {
        return false;
    };
    let Ok((globals, mut queue)) = registry_queue_init::<State>(&conn) else {
        return false;
    };
    let qh = queue.handle();
    let Ok(_mgr) = globals.bind::<ExtBackgroundEffectManagerV1, _, _>(&qh, 1..=1, ()) else {
        return false;
    };
    let mut state = State::default();
    queue.roundtrip(&mut state).is_ok() && state.blur
}

/// A blur request held for as long as the surface lives. Keep it with the window.
pub struct Frost {
    _effect: ExtBackgroundEffectSurfaceV1,
}

/// Blur everything behind `window`'s whole surface. Call once the window has a surface (after
/// `present`, or in its `map` handler: a layer surface that hides and shows again is a new surface).
pub fn apply(window: &gtk::Window) -> Option<Frost> {
    let conn = connection()?;
    let surface = window
        .surface()?
        .downcast::<WaylandSurface>()
        .ok()?
        .wl_surface()?;
    let compositor = gtk::prelude::WidgetExt::display(window)
        .downcast::<WaylandDisplay>()
        .ok()?
        .wl_compositor()?;
    let (globals, mut queue) = registry_queue_init::<State>(&conn).ok()?;
    let qh = queue.handle();
    let mgr = globals
        .bind::<ExtBackgroundEffectManagerV1, _, _>(&qh, 1..=1, ())
        .ok()?;
    let effect = mgr.get_background_effect(&surface, &qh, ());
    let region = compositor.create_region(&qh, ());
    // The whole surface, however large it grows: the compositor clips to it.
    region.add(0, 0, i32::MAX, i32::MAX);
    effect.set_blur_region(Some(&region));
    region.destroy();
    let mut state = State::default();
    queue.roundtrip(&mut state).ok()?;
    Some(Frost { _effect: effect })
}
