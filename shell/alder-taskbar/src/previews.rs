//! The hover cards over a taskbar icon: one card for each window of the app, with its title, a
//! picture of the window and the workspace it is on (`03-taskbar.png`, "Hover preview").
//!
//! When to show and hide is `alder_shell_model::preview` (a sans-IO machine); this file owns the
//! timer that machine asks for, the popover, and the pictures. The pictures are stills from KWin's
//! `ScreenShot2`, taken when the cards open and again every second while they stay, until the
//! live stream of that window (`alder_screencast`, KWin's screencast through PipeWire) delivers
//! its first frame; from then on the card shows the stream. A stream that fails, closes or does not
//! start in time sends the card back to the stills (`alder_shell_model::live` decides). A window
//! KWin will not capture (minimised, say) shows the app's icon on the same card, as the mockup's
//! fallback does.

use std::collections::HashMap;
use std::time::Duration;

use crate::screencast::{Frame, PixelFormat, Stream, Update};
use alder_kwin::thumbnail::{self, Format, Thumbnail};
use alder_shell_model::live::{self, Source};
use alder_shell_model::preview::{self, Card, Command, Event, Hover};
use alder_shell_model::{AppId, TaskbarItem, WindowId};
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use gtk4 as gtk;

use crate::{Shared, bar};

/// The glyph sizes of the cards in `03-taskbar.png`, in logical pixels.
const CLOSE_GLYPH: i32 = 13;
const DESKTOP_GLYPH: i32 = 12;

/// Which periodic timers the preview popover needs right now (#1459).
///
/// Neither timer runs while the popover is hidden or empty. The 1 s still capture stops once
/// every card is live, and the 100 ms stream poller stops once no card has an active stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TimerPlan {
    refresh: bool,
    live_poll: bool,
}

fn timer_plan(visible: bool, slots: impl IntoIterator<Item = (Source, bool)>) -> TimerPlan {
    if !visible {
        return TimerPlan {
            refresh: false,
            live_poll: false,
        };
    }
    let mut refresh = false;
    let mut live_poll = false;
    for (source, has_stream) in slots {
        if live::wants_still(source) {
            refresh = true;
        }
        if has_stream && source != Source::Still {
            live_poll = true;
        }
    }
    TimerPlan { refresh, live_poll }
}

/// What the taskbar keeps for the cards.
pub struct Previews {
    popover: gtk::Popover,
    row: gtk::Box,
    /// The icon the pointer entered last: where the popover is parented.
    anchor: Option<gtk::Widget>,
    slots: HashMap<WindowId, Slot>,
    /// Windows with a capture in flight: a slow capture is not piled on by the next tick.
    busy: std::collections::HashSet<WindowId>,
    conn: Option<gio::DBusConnection>,
    /// Whether the hover cards are currently shown (gates periodic timers).
    shown: bool,
    timer: Option<glib::SourceId>,
    refresh: Option<glib::SourceId>,
    /// Reads the live streams of the cards that are up.
    live_poll: Option<glib::SourceId>,
    /// Bumped when the cards are rebuilt or hidden, so a late picture for old cards is dropped.
    generation: u64,
}

impl Drop for Previews {
    fn drop(&mut self) {
        if let Some(t) = self.timer.take() {
            t.remove();
        }
        if let Some(r) = self.refresh.take() {
            r.remove();
        }
        if let Some(t) = self.live_poll.take() {
            t.remove();
        }
    }
}

struct Slot {
    stack: gtk::Stack,
    picture: gtk::Picture,
    /// Where the picture comes from now (`alder_shell_model::live`).
    source: Source,
    /// The live stream while there is one.
    stream: Option<Stream>,
}

pub fn now() -> alder_shell_model::notify::Millis {
    alder_shell_model::notify::Millis(u64::try_from(glib::monotonic_time() / 1000).unwrap_or(0))
}

impl Previews {
    pub fn new(shared: &Shared) -> Previews {
        let popover = gtk::Popover::new();
        popover.add_css_class("preview-pop");
        popover.set_position(gtk::PositionType::Top);
        popover.set_has_arrow(false);
        popover.set_offset(0, -8);
        popover.set_autohide(false);
        popover.set_can_focus(false);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        row.add_css_class("preview-row");
        popover.set_child(Some(&row));
        let motion = gtk::EventControllerMotion::new();
        let s = shared.clone();
        motion.connect_enter(move |_, _, _| send(&s, Event::CardsEnter));
        let s = shared.clone();
        motion.connect_leave(move |_| send(&s, Event::CardsLeave));
        row.add_controller(motion);
        // If GTK or the compositor closes the popover outside `hide()`, stop periodic timers
        // and drop streams immediately so nothing wakes up while hidden (#1459).
        let s = shared.clone();
        popover.connect_closed(move |_| stop_active_timers(&s));
        Previews {
            popover,
            row,
            anchor: None,
            slots: HashMap::new(),
            busy: Default::default(),
            conn: gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).ok(),
            shown: false,
            timer: None,
            refresh: None,
            live_poll: None,
            generation: 0,
        }
    }

    fn desired_timers(&self) -> TimerPlan {
        let visible = self.shown && self.popover.is_visible();
        timer_plan(
            visible,
            self.slots.values().map(|s| (s.source, s.stream.is_some())),
        )
    }

    fn stop_periodic(&mut self) {
        if let Some(r) = self.refresh.take() {
            r.remove();
        }
        if let Some(t) = self.live_poll.take() {
            t.remove();
        }
    }
}

fn stop_active_timers(shared: &Shared) {
    let Ok(mut a) = shared.try_borrow_mut() else {
        let s = shared.clone();
        glib::idle_add_local_once(move || stop_active_timers(&s));
        return;
    };
    let Some(p) = a.previews.as_mut() else { return };
    if !p.shown && p.refresh.is_none() && p.live_poll.is_none() && p.slots.is_empty() {
        return;
    }
    p.shown = false;
    p.generation = p.generation.wrapping_add(1);
    p.stop_periodic();
    let slots = std::mem::take(&mut p.slots);
    drop(a);
    drop(slots);
}

fn sync_refresh(shared: &Shared) {
    let mut a = shared.borrow_mut();
    let Some(p) = a.previews.as_mut() else { return };
    let want_refresh = p.desired_timers().refresh;
    if !want_refresh {
        if let Some(r) = p.refresh.take() {
            r.remove();
        }
    } else if p.refresh.is_none() {
        let s = shared.clone();
        p.refresh = Some(glib::timeout_add_seconds_local(1, move || {
            let keep = {
                let mut a = s.borrow_mut();
                match a.previews.as_mut() {
                    Some(p) if p.desired_timers().refresh => true,
                    Some(p) => {
                        p.refresh = None;
                        false
                    }
                    None => false,
                }
            };
            if !keep {
                return glib::ControlFlow::Break;
            }
            capture_all(&s);
            glib::ControlFlow::Continue
        }));
    }
}

fn sync_timers(shared: &Shared) {
    sync_refresh(shared);
    let mut a = shared.borrow_mut();
    let Some(p) = a.previews.as_mut() else { return };
    let want_live = p.desired_timers().live_poll;
    if !want_live {
        if let Some(t) = p.live_poll.take() {
            t.remove();
        }
    } else if p.live_poll.is_none() {
        let s = shared.clone();
        p.live_poll = Some(glib::timeout_add_local(
            Duration::from_millis(100),
            move || {
                let keep = {
                    let mut a = s.borrow_mut();
                    match a.previews.as_mut() {
                        Some(p) if p.desired_timers().live_poll => true,
                        Some(p) => {
                            p.live_poll = None;
                            false
                        }
                        None => false,
                    }
                };
                if !keep {
                    return glib::ControlFlow::Break;
                }
                poll_live(&s);
                sync_refresh(&s);
                let still_wanted = {
                    let mut a = s.borrow_mut();
                    match a.previews.as_mut() {
                        Some(p) if p.desired_timers().live_poll => true,
                        Some(p) => {
                            p.live_poll = None;
                            false
                        }
                        None => false,
                    }
                };
                if still_wanted {
                    glib::ControlFlow::Continue
                } else {
                    glib::ControlFlow::Break
                }
            },
        ));
    }
}

/// The pointer entered the icon `button` of `app` (which has windows).
pub fn enter(shared: &Shared, app: &AppId, button: &gtk::Button) {
    // GTK sends enter to the buttons of a bar while `App::apply` rebuilds it, with `shared`
    // borrowed: do it on the next idle then (#859).
    let Ok(mut inner) = shared.try_borrow_mut() else {
        let (s, a, b) = (shared.clone(), app.clone(), button.clone());
        glib::idle_add_local_once(move || enter(&s, &a, &b));
        return;
    };
    if let Some(p) = inner.previews.as_mut() {
        p.anchor = Some(button.clone().upcast());
    }
    drop(inner);
    send(shared, Event::Enter(app.clone()));
}

/// Feed the hover machine, act on what it says, and arm its timer.
pub fn send(shared: &Shared, event: Event) {
    let command = {
        let Ok(mut a) = shared.try_borrow_mut() else {
            let (s, e) = (shared.clone(), event);
            glib::idle_add_local_once(move || send(&s, e));
            return;
        };
        let (next, command) = preview::step(&a.hover, &event, now());
        a.hover = next;
        command
    };
    match command {
        Command::Show(app) => show(shared, &app),
        Command::Hide => hide(shared),
        Command::None => {}
    }
    arm(shared);
}

fn arm(shared: &Shared) {
    let mut a = shared.borrow_mut();
    let deadline = preview::deadline(&a.hover);
    let Some(p) = a.previews.as_mut() else { return };
    if let Some(t) = p.timer.take() {
        t.remove();
    }
    if let Some(d) = deadline {
        let wait = d.0.saturating_sub(now().0);
        let s = shared.clone();
        p.timer = Some(glib::timeout_add_local_once(
            Duration::from_millis(wait),
            move || {
                {
                    let mut a = s.borrow_mut();
                    if let Some(p) = a.previews.as_mut() {
                        p.timer = None;
                    }
                }
                send(&s, Event::Tick);
            },
        ));
    }
}

fn item_for(shared: &Shared, app: &AppId) -> Option<TaskbarItem> {
    let a = shared.borrow();
    a.list.taskbar(&a.pins).into_iter().find(|i| &i.app == app)
}

fn show(shared: &Shared, app: &AppId) {
    let Some(item) = item_for(shared, app) else {
        hide(shared);
        return;
    };
    let (cards, anchor) = {
        let a = shared.borrow();
        (
            preview::cards(&item.windows, &a.list, &a.desktops),
            a.previews.as_ref().and_then(|p| p.anchor.clone()),
        )
    };
    if cards.is_empty() {
        hide(shared);
        return;
    }
    // Widget calls can deliver pointer events at once (an enter or leave), which come back into
    // `send`; so no borrow of the shared state is held while they run.
    let (popover, row) = {
        let mut a = shared.borrow_mut();
        let Some(p) = a.previews.as_mut() else { return };
        p.generation = p.generation.wrapping_add(1);
        p.slots.clear();
        p.stop_periodic();
        (p.popover.clone(), p.row.clone())
    };
    if let Some(w) = anchor
        && popover.parent().as_ref() != Some(&w)
    {
        if popover.parent().is_some() {
            popover.unparent();
        }
        popover.set_parent(&w);
    }
    while let Some(c) = row.first_child() {
        row.remove(&c);
    }
    let mut slots = HashMap::new();
    for card in &cards {
        let (widget, mut slot) = card_widget(card, &item, shared);
        row.append(&widget);
        // The live stream, asked for now; the stills cover the card until its first frame.
        let kwin = shared.borrow().kwin.clone();
        let uuid = kwin.and_then(|k| k.borrow().uuid(card.window).map(str::to_owned));
        if let Some(uuid) = uuid {
            slot.stream = Some(Stream::open(uuid.trim_matches(['{', '}'])));
            slot.source = Source::Starting { since: now() };
        }
        slots.insert(card.window, slot);
    }
    {
        let mut a = shared.borrow_mut();
        if let Some(p) = a.previews.as_mut() {
            p.stop_periodic();
            p.slots = slots;
            p.shown = true;
        }
    }
    popover.popup();
    sync_timers(shared);
    capture_all(shared);
}

fn hide(shared: &Shared) {
    let popover = {
        let mut a = shared.borrow_mut();
        let Some(p) = a.previews.as_mut() else { return };
        p.shown = false;
        p.generation = p.generation.wrapping_add(1);
        p.stop_periodic();
        // The cards are gone: so are their streams.
        let slots = std::mem::take(&mut p.slots);
        let popover = p.popover.clone();
        drop(a);
        drop(slots);
        popover
    };
    popover.popdown();
}

/// The window list changed: redraw the cards if they are up (a title, a closed window).
pub fn on_windows_changed(shared: &Shared) {
    let app = {
        let a = shared.borrow();
        match &a.hover {
            Hover::Shown { app } | Hover::Leaving { app, .. } => Some(app.clone()),
            _ => None,
        }
    };
    if let Some(app) = app {
        // The icon buttons were rebuilt: the anchor is a stale widget now.
        let button = bar::button_for(shared, &app);
        {
            let mut a = shared.borrow_mut();
            if let Some(p) = a.previews.as_mut() {
                p.anchor = button.map(|b| b.upcast());
            }
        }
        show(shared, &app);
    }
}

fn capture_all(shared: &Shared) {
    let (conn, generation, windows) = {
        let mut a = shared.borrow_mut();
        let uuids: HashMap<WindowId, String> = match (&a.kwin, &a.previews) {
            (Some(k), Some(p)) => {
                let k = k.borrow();
                p.slots
                    .keys()
                    .filter_map(|w| k.uuid(*w).map(|u| (*w, u.to_owned())))
                    .collect()
            }
            _ => return,
        };
        let Some(p) = a.previews.as_mut() else { return };
        let todo: Vec<(WindowId, String)> = uuids
            .into_iter()
            // A card with a live picture needs no still.
            .filter(|(w, _)| p.slots.get(w).is_none_or(|s| live::wants_still(s.source)))
            .filter(|(w, _)| p.busy.insert(*w))
            .collect();
        (p.conn.clone(), p.generation, todo)
    };
    let Some(conn) = conn else { return };
    for (window, uuid) in windows {
        let (s, conn) = (shared.clone(), conn.clone());
        alder_ui::tasks::spawn_local(async move {
            let shot = thumbnail::capture_window(&conn, &uuid).await;
            let target = {
                let mut a = s.borrow_mut();
                let Some(p) = a.previews.as_mut() else { return };
                p.busy.remove(&window);
                if p.generation != generation {
                    return;
                }
                p.slots
                    .get(&window)
                    .map(|slot| (slot.picture.clone(), slot.stack.clone()))
            };
            if let (Some((picture, stack)), Some(tex)) = (target, shot.as_ref().and_then(texture)) {
                picture.set_paintable(Some(&tex));
                stack.set_visible_child_name("pic");
            }
        });
    }
}

/// Reads what the cards' streams delivered, shows the newest frames, and moves a card whose
/// stream failed (or never started) back to the stills.
fn poll_live(shared: &Shared) {
    let mut shown: Vec<(gtk::Picture, gtk::Stack, gdk::MemoryTexture)> = Vec::new();
    {
        let mut a = shared.borrow_mut();
        let Some(p) = a.previews.as_mut() else { return };
        for slot in p.slots.values_mut() {
            let updates = slot.stream.as_ref().map(Stream::poll).unwrap_or_default();
            let mut latest: Option<Frame> = None;
            for u in updates {
                let event = match u {
                    Update::Frame(f) => {
                        latest = Some(f);
                        live::Event::Frame
                    }
                    Update::Failed(why) => {
                        tracing::warn!("live preview: {why}");
                        live::Event::Failed
                    }
                    Update::Closed => live::Event::Closed,
                };
                let was = slot.source;
                slot.source = live::step(slot.source, event);
                if matches!(was, Source::Starting { .. }) && slot.source == Source::Live {
                    tracing::info!("live preview: first frame after {} ms", {
                        let Source::Starting { since } = was else {
                            continue;
                        };
                        now().0.saturating_sub(since.0)
                    });
                }
            }
            let was = slot.source;
            slot.source = live::step(slot.source, live::Event::Tick(now()));
            if was != slot.source && slot.source == Source::Still {
                tracing::info!("live preview: back to stills");
            }
            if slot.source == Source::Still {
                // Fell back: the stream is no use now.
                slot.stream = None;
            } else if let Some(f) = latest {
                shown.push((slot.picture.clone(), slot.stack.clone(), frame_texture(&f)));
            }
        }
    }
    for (picture, stack, tex) in shown {
        picture.set_paintable(Some(&tex));
        stack.set_visible_child_name("pic");
    }
}

fn frame_texture(f: &Frame) -> gdk::MemoryTexture {
    let format = match f.format {
        PixelFormat::Bgrx => gdk::MemoryFormat::B8g8r8x8,
        PixelFormat::Bgra => gdk::MemoryFormat::B8g8r8a8Premultiplied,
        PixelFormat::Rgbx => gdk::MemoryFormat::R8g8b8x8,
        PixelFormat::Rgba => gdk::MemoryFormat::R8g8b8a8Premultiplied,
    };
    let bytes = glib::Bytes::from(&f.bytes);
    let width = i32::try_from(f.width).unwrap_or(0);
    let stride = usize::try_from(f.width).unwrap_or(0).saturating_mul(4);
    gdk::MemoryTexture::new(
        width,
        i32::try_from(f.height).unwrap_or(0),
        format,
        &bytes,
        stride,
    )
}

fn texture(t: &Thumbnail) -> Option<gdk::MemoryTexture> {
    let format = match t.format {
        // QImage::Format_RGB32 keeps 0xff in the unused byte.
        Format::Rgb32 => gdk::MemoryFormat::B8g8r8a8,
        Format::Argb32 => gdk::MemoryFormat::B8g8r8a8,
        Format::Argb32Premultiplied => gdk::MemoryFormat::B8g8r8a8Premultiplied,
        // The fourth byte of RGBX is 0xff, as in RGB32.
        Format::Rgbx8888 | Format::Rgba8888 => gdk::MemoryFormat::R8g8b8a8,
        Format::Rgba8888Premultiplied => gdk::MemoryFormat::R8g8b8a8Premultiplied,
    };
    let bytes = glib::Bytes::from(&t.bytes);
    Some(gdk::MemoryTexture::new(
        t.width, t.height, format, &bytes, t.stride,
    ))
}

fn card_widget(card: &Card, item: &TaskbarItem, shared: &Shared) -> (gtk::Widget, Slot) {
    let col = gtk::Box::new(gtk::Orientation::Vertical, 6);
    col.add_css_class("preview-card");
    if card.focused {
        col.add_css_class("focus");
    }
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    head.append(&bar::app_icon(item, 16));
    let title = gtk::Label::new(Some(&card.title));
    title.add_css_class("pv-title");
    title.set_xalign(0.0);
    title.set_hexpand(true);
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    head.append(&title);
    let close = gtk::Button::new();
    close.set_child(Some(&bar::glyph("x", CLOSE_GLYPH)));
    close.add_css_class("pv-close");
    close.set_tooltip_text(Some("Close"));
    let (id, s) = (card.window, shared.clone());
    close.connect_clicked(move |_| {
        let kwin = s.borrow().kwin.clone();
        if let Some(k) = kwin {
            k.borrow().close(id);
        }
    });
    head.append(&close);
    col.append(&head);

    let card_w = alder_tokens::Tokens::load().map_or(216.0, |t| t.shell("preview-card"));
    let (w, h) = (card_w as i32, (card_w * 0.625) as i32);
    let stack = gtk::Stack::new();
    stack.add_css_class("pv-thumb");
    stack.set_size_request(w, h);
    let picture = gtk::Picture::new();
    picture.set_can_shrink(true);
    picture.set_content_fit(gtk::ContentFit::Contain);
    // A window picture is as big as the window and a Picture asks for that much room. A scrolled
    // window that does not propagate its child's size holds it to the card, and the picture is
    // drawn scaled to fit, never cropped.
    let hold = gtk::ScrolledWindow::new();
    hold.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Never);
    hold.set_propagate_natural_width(false);
    hold.set_propagate_natural_height(false);
    hold.set_min_content_width(w);
    hold.set_min_content_height(h);
    hold.set_child(Some(&picture));
    stack.add_named(&hold, Some("pic"));
    let fallback = bar::app_icon(item, 48);
    fallback.set_halign(gtk::Align::Center);
    fallback.set_valign(gtk::Align::Center);
    stack.add_named(&fallback, Some("icon"));
    stack.set_visible_child_name("icon");
    col.append(&stack);

    let foot = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let note = gtk::Label::new(Some(if card.minimized { "Minimised" } else { "" }));
    note.add_css_class("pv-foot");
    note.set_xalign(0.0);
    note.set_hexpand(true);
    foot.append(&note);
    if let Some(d) = &card.desktop {
        let place = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        place.add_css_class("pv-foot");
        place.append(&bar::glyph("app-window", DESKTOP_GLYPH));
        place.append(&gtk::Label::new(Some(d)));
        foot.append(&place);
    }
    col.append(&foot);

    // A click on the card goes to that window.
    let click = gtk::GestureClick::new();
    let (id, s) = (card.window, shared.clone());
    click.connect_released(move |_, _, _, _| {
        let kwin = s.borrow().kwin.clone();
        if let Some(k) = kwin {
            k.borrow().activate(id);
        }
        send(&s, Event::Click);
    });
    col.add_controller(click);
    (
        col.upcast(),
        Slot {
            stack,
            picture,
            source: Source::Still,
            stream: None,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use alder_shell_model::notify::Millis;

    #[test]
    fn hidden_popover_never_arms_any_periodic_timer() {
        let starting = Source::Starting { since: Millis(100) };
        assert_eq!(
            timer_plan(false, [(starting, true), (Source::Still, false)]),
            TimerPlan {
                refresh: false,
                live_poll: false,
            }
        );
        assert_eq!(
            timer_plan(false, [(Source::Live, true)]),
            TimerPlan {
                refresh: false,
                live_poll: false,
            }
        );
    }

    #[test]
    fn empty_shown_popover_arms_no_timers() {
        assert_eq!(
            timer_plan(true, []),
            TimerPlan {
                refresh: false,
                live_poll: false,
            }
        );
    }

    #[test]
    fn stills_only_cards_skip_the_100ms_live_poll() {
        assert_eq!(
            timer_plan(true, [(Source::Still, false)]),
            TimerPlan {
                refresh: true,
                live_poll: false,
            }
        );
    }

    #[test]
    fn starting_stream_runs_both_timers_until_live_then_stops_still_refresh() {
        let starting = Source::Starting { since: Millis(0) };
        assert_eq!(
            timer_plan(true, [(starting, true)]),
            TimerPlan {
                refresh: true,
                live_poll: true,
            }
        );
        // Once every card is live, 1 s still captures stop.
        assert_eq!(
            timer_plan(true, [(Source::Live, true), (Source::Live, true)]),
            TimerPlan {
                refresh: false,
                live_poll: true,
            }
        );
        // If one card falls back to Still (and drops its stream), refresh resumes.
        assert_eq!(
            timer_plan(true, [(Source::Live, true), (Source::Still, false)]),
            TimerPlan {
                refresh: true,
                live_poll: true,
            }
        );
        // If all cards fall back to Still, live_poll stops immediately.
        assert_eq!(
            timer_plan(true, [(Source::Still, false), (Source::Still, false)]),
            TimerPlan {
                refresh: true,
                live_poll: false,
            }
        );
    }
}
