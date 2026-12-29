//! VTE-native browser links (OSC 8 hyperlinks and plain `http`/`https` URLs) (#1010).
//!
//! Independent of file recognition (`paths.rs`) and OSC 7 directories. Every link shows
//! its actual destination URI before activation, requires deliberate activation (Ctrl+click
//! or the accessible keyboard chooser), revalidates both the grid target and the `alder-apps`
//! browser catalogue before launch, and never logs link text or destinations.

use crate::{
    backend::vte::{Grid, LocatedLink},
    groves::Task,
};
use alder_apps::open::{Launch, Launcher, Offer, Snapshot};
use alder_apps_gio::{Dirs, GioApps, GioLauncher};
use alder_terminal_model::links::{self, LinkKind, WebLink};
use alder_tokens::Tokens;
use libadwaita::gtk::{self, Align, Orientation, gdk, glib, pango, prelude::*};
use std::{cell::RefCell, future::Future, rc::Rc};

#[cfg(test)]
mod tests;

/// Read the host browser catalogue asynchronously off the UI thread.
pub(crate) type Catalog = Rc<dyn Fn() -> Option<Snapshot>>;
/// Probe a single grid coordinate for its current validated link.
pub(crate) type Hit = Rc<dyn Fn(f64, f64) -> Option<WebLink>>;
/// Discover currently visible validated links in reading order.
pub(crate) type Scan = Rc<dyn Fn() -> Vec<LocatedLink>>;
/// Deliver a confirmed `Launch::OpenUrl` handoff.
pub(crate) type Sender = Rc<dyn Fn(Handoff)>;

/// A confirmed browser handoff ready for delivery through `alder-apps`.
pub(crate) struct Handoff {
    launch: Launch,
}

impl Handoff {
    pub(crate) fn deliver(self, launcher: &dyn Launcher) -> bool {
        matches!(self.launch, Launch::OpenUrl(_)) && launcher.launch(&self.launch).is_ok()
    }
}

/// Per-pane link handle kept by the window so the keyboard chooser can scan and
/// revalidate links in the focused pane without touching `paths.rs`.
#[derive(Clone)]
pub struct PaneLinks {
    hit: Hit,
    scan: Scan,
    fixture: bool,
    handoff: Option<Sender>,
    pointer: Rc<RefCell<Pointer>>,
}

impl PaneLinks {
    /// Scan currently visible links in this pane.
    #[cfg(test)]
    pub(crate) fn visible(&self) -> Vec<LocatedLink> {
        (self.scan)()
    }

    /// Re-probe a cell coordinate for activation-time revalidation.
    #[cfg(test)]
    pub(crate) fn probe(&self, x: f64, y: f64) -> Option<WebLink> {
        (self.hit)(x, y)
    }

    /// Cancel any in-flight pointer preview or confirmation on this pane.
    pub(crate) fn invalidate(&self) {
        self.pointer.borrow_mut().invalidate();
    }
}

async fn inspect(fixture: bool) -> Option<Snapshot> {
    if fixture {
        return Some(alder_terminal_model::fixtures::browser_apps());
    }
    alder_ui::tasks::spawn_blocking(move || {
        let apps = GioApps::new(Dirs::from_environment());
        Snapshot::read(&apps, &[]).ok()
    })
    .await
    .ok()?
}

fn launch(handoff: Handoff) {
    let result =
        alder_ui::tasks::start_blocking(move || handoff.deliver(&GioLauncher::without_token()));
    alder_ui::tasks::spawn_local(async move {
        if !matches!(result.await, Ok(true)) {
            // Never log link text or destinations.
            tracing::warn!("cannot open terminal web link");
        }
    });
}

fn tooltip(link: &WebLink, offer: &Offer, grid: &gtk::Widget, x: f64, y: f64) -> Option<gtk::Box> {
    let layer = grid.parent()?.downcast::<gtk::Overlay>().ok()?;
    let point = grid.compute_point(&layer, &gtk::graphene::Point::new(x as f32, y as f32))?;
    let tip = gtk::Box::new(Orientation::Horizontal, 0);
    tip.add_css_class("link-tip");
    tip.set_can_target(false);
    tip.set_accessible_role(gtk::AccessibleRole::Tooltip);
    tip.update_property(&[gtk::accessible::Property::Label(&link.accessible_label())]);
    tip.append(&crate::menu::image(offer.label.icon()));
    tip.append(&gtk::Label::new(Some(links::title(offer))));
    let dest = gtk::Label::builder()
        .label(link.display_destination())
        .single_line_mode(true)
        .ellipsize(pango::EllipsizeMode::Middle)
        .build();
    dest.add_css_class("link-target");
    tip.append(&dest);
    tip.append(&alder_ui::widgets::keycap(
        &alder_view::Keycap::new("Ctrl").ok()?,
    ));
    let click = gtk::Label::new(Some("click"));
    click.add_css_class("dim-label");
    tip.append(&click);
    tip.set_halign(Align::Start);
    tip.set_valign(Align::Start);
    layer.add_overlay(&tip);
    let width = tip.measure(Orientation::Horizontal, -1).1;
    let height = tip.measure(Orientation::Vertical, -1).1;
    let left = (point.x() as i32).saturating_add(height.saturating_mul(3));
    let top = if left.saturating_add(width) > layer.width() {
        (point.y() as i32).saturating_add(height)
    } else {
        (point.y() as i32).saturating_sub(height / 2)
    };
    tip.set_margin_start(left.min(layer.width().saturating_sub(width)).max(0));
    tip.set_margin_top(top.min(layer.height().saturating_sub(height)).max(0));
    Some(tip)
}

#[derive(Clone)]
struct Shown {
    offer: Offer,
    link: WebLink,
}

#[derive(Default)]
struct Pointer {
    link: Option<WebLink>,
    shown: Option<(Shown, gtk::Box)>,
    pressed: bool,
    preview: Option<Task>,
    confirmation: Option<Task>,
}

impl Pointer {
    fn leave(&mut self) {
        let shown = self.shown.take();
        if let Some((_, tip)) = shown
            && let Some(layer) = tip.parent().and_downcast::<gtk::Overlay>()
        {
            layer.remove_overlay(&tip);
        }
        self.link = None;
        self.pressed = false;
        self.preview = None;
    }

    fn invalidate(&mut self) {
        self.leave();
        self.confirmation = None;
    }

    fn confirm(
        &mut self,
        shown: Shown,
        inspection: impl Future<Output = Option<Snapshot>> + 'static,
        recheck: impl FnOnce() -> Option<WebLink> + 'static,
        handoff: Sender,
    ) {
        self.confirmation = Some(Task::new(async move {
            let Some(apps) = inspection.await else {
                return;
            };
            if recheck().as_ref() != Some(&shown.link) {
                return;
            }
            if let Some(launch) = shown.link.confirm(&shown.offer, &apps) {
                handoff(Handoff { launch });
            }
        }));
    }
}

fn ctrl(gesture: &gtk::GestureClick) -> bool {
    gesture.current_event_state() & gtk::accelerator_get_default_mod_mask()
        == gdk::ModifierType::CONTROL_MASK
}

/// Install hover preview and Ctrl+click browser handoff on one terminal grid,
/// completely independent of file recognition (`paths.rs`).
pub fn install(
    grid: &Grid,
    widget: &gtk::Widget,
    fixture: bool,
    tokens: &Tokens,
) -> Result<PaneLinks, String> {
    let handoff = (!fixture).then(|| Rc::new(launch) as Sender);
    connect(grid, widget, fixture, tokens, handoff)
}

pub(crate) fn connect(
    grid: &Grid,
    widget: &gtk::Widget,
    fixture: bool,
    tokens: &Tokens,
    handoff: Option<Sender>,
) -> Result<PaneLinks, String> {
    let delay = tokens.duration("fast").ok_or("missing hover delay")?;
    let state = Rc::new(RefCell::new(Pointer::default()));
    let reset = state.clone();
    let probe = grid.link_probe(move || reset.borrow_mut().invalidate())?;
    let at_probe = probe.clone();
    let hit: Hit = Rc::new(move |x, y| at_probe.at(x, y));
    let scan_probe = probe;
    let scan: Scan = Rc::new(move || scan_probe.visible());

    let reset = state.clone();
    widget.connect_unmap(move |_| reset.borrow_mut().invalidate());
    if let Some(adjustment) = widget
        .dynamic_cast_ref::<gtk::Scrollable>()
        .and_then(gtk::Scrollable::vadjustment)
    {
        let reset = state.clone();
        adjustment.connect_value_changed(move |_| reset.borrow_mut().invalidate());
    }

    let motion = gtk::EventControllerMotion::new();
    let reset = state.clone();
    motion.connect_leave(move |_| reset.borrow_mut().leave());
    let moving = state.clone();
    let at = hit.clone();
    let moved = move |motion: &gtk::EventControllerMotion, x, y| {
        let link = at(x, y);
        let mut hover = moving.borrow_mut();
        if hover.link == link {
            return;
        }
        hover.leave();
        let Some(link) = link else { return };
        hover.link = Some(link.clone());
        let pending = Rc::downgrade(&moving);
        let weak = motion.downgrade();
        let at = at.clone();
        hover.preview = Some(Task::new(async move {
            glib::timeout_future(delay).await;
            if let Some(apps) = inspect(fixture).await
                && let Some(offer) = link.offer(&apps)
                && at(x, y) == Some(link.clone())
                && let Some(state) = pending.upgrade()
                && let Some(widget) = weak.upgrade().and_then(|m| m.widget())
                && let Some(tip) = tooltip(&link, &offer, &widget, x, y)
            {
                state.borrow_mut().shown = Some((Shown { offer, link }, tip));
            }
        }));
    };
    motion.connect_enter(moved.clone());
    motion.connect_motion(moved);
    widget.add_controller(motion);

    if let Some(sender) = handoff.clone() {
        activation(widget, state.clone(), hit.clone(), fixture, sender);
    }

    Ok(PaneLinks {
        hit,
        scan,
        fixture,
        handoff,
        pointer: state,
    })
}

fn activation(
    widget: &gtk::Widget,
    state: Rc<RefCell<Pointer>>,
    hit: Hit,
    fixture: bool,
    handoff: Sender,
) {
    let click = gtk::GestureClick::new();
    click.set_button(gdk::BUTTON_PRIMARY);
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    let press = state.clone();
    let at = hit.clone();
    click.connect_pressed(move |gesture, count, x, y| {
        let mut hover = press.borrow_mut();
        hover.pressed =
            count == 1 && ctrl(gesture) && hover.shown.is_some() && at(x, y) == hover.link;
        if hover.pressed {
            gesture.set_state(gtk::EventSequenceState::Claimed);
        }
    });
    let stop = state.clone();
    click.connect_stopped(move |_| stop.borrow_mut().pressed = false);
    let cancel = state.clone();
    click.connect_cancel(move |_, _| cancel.borrow_mut().pressed = false);
    click.connect_released(move |gesture, _, x, y| {
        let mut hover = state.borrow_mut();
        if !std::mem::take(&mut hover.pressed) || !ctrl(gesture) {
            return;
        }
        let Some((shown, _)) = hover.shown.as_ref() else {
            return;
        };
        if hit(x, y).as_ref() != Some(&shown.link) {
            return;
        }
        let shown = shown.clone();
        let hit = hit.clone();
        hover.confirm(shown, inspect(fixture), move || hit(x, y), handoff.clone());
    });
    widget.add_controller(click);
}

/// Outcome of opening or activating a link via the keyboard chooser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChooserOutcome {
    Empty,
    NoBrowser,
    Stale,
    Delivered,
}

/// Pure, testable session behind the accessible keyboard link chooser (`Ctrl+Shift+O`).
pub(crate) struct ChooserSession {
    items: Vec<(LocatedLink, Offer)>,
    hit: Hit,
    catalog: Catalog,
    handoff: Sender,
}

impl ChooserSession {
    pub(crate) fn open(
        scan: &Scan,
        hit: Hit,
        catalog: Catalog,
        handoff: Sender,
    ) -> Result<Self, ChooserOutcome> {
        let visible = scan();
        if visible.is_empty() {
            return Err(ChooserOutcome::Empty);
        }
        let Some(apps) = catalog() else {
            return Err(ChooserOutcome::NoBrowser);
        };
        let items: Vec<(LocatedLink, Offer)> = visible
            .into_iter()
            .filter_map(|located| {
                let offer = located.link.offer(&apps)?;
                Some((located, offer))
            })
            .collect();
        if items.is_empty() {
            return Err(ChooserOutcome::NoBrowser);
        }
        Ok(Self {
            items,
            hit,
            catalog,
            handoff,
        })
    }

    pub(crate) fn items(&self) -> &[(LocatedLink, Offer)] {
        &self.items
    }

    /// Deliberately activate item `index`, revalidating both the live grid cell
    /// and the browser catalogue immediately before delivery.
    pub(crate) fn activate(&self, index: usize) -> ChooserOutcome {
        let Some((located, shown_offer)) = self.items.get(index) else {
            return ChooserOutcome::Stale;
        };
        if (self.hit)(located.x, located.y).as_ref() != Some(&located.link) {
            return ChooserOutcome::Stale;
        }
        let Some(apps) = (self.catalog)() else {
            return ChooserOutcome::NoBrowser;
        };
        let Some(launch) = located.link.confirm(shown_offer, &apps) else {
            return ChooserOutcome::Stale;
        };
        (self.handoff)(Handoff { launch });
        ChooserOutcome::Delivered
    }
}

/// Accessible keyboard link chooser overlay (`Ctrl+Shift+O`, replacement rows 13 & 19).
pub struct Chooser {
    overlay: gtk::Overlay,
    panel: gtk::Box,
    _task: RefCell<Option<Task>>,
}

impl Drop for Chooser {
    fn drop(&mut self) {
        self._task.borrow_mut().take();
        self.overlay.remove_overlay(&self.panel);
    }
}

fn live_catalog(fixture: bool) -> Catalog {
    Rc::new(move || {
        if fixture {
            return Some(alder_terminal_model::fixtures::browser_apps());
        }
        let catalogue = GioApps::new(Dirs::from_environment());
        Snapshot::read(&catalogue, &[]).ok()
    })
}

impl Chooser {
    /// Open the keyboard link chooser over `overlay` for `pane`, showing every
    /// validated web link's actual destination URI before following it.
    pub fn open(
        pane: &PaneLinks,
        overlay: &gtk::Overlay,
        on_notice: impl Fn(&str) + 'static,
        on_close: impl Fn() + 'static,
    ) -> Option<Rc<Self>> {
        pane.invalidate();
        let handoff: Sender = pane.handoff.clone().unwrap_or_else(|| Rc::new(|_| {}));
        let session = match ChooserSession::open(
            &pane.scan,
            pane.hit.clone(),
            live_catalog(pane.fixture),
            handoff,
        ) {
            Ok(session) => Rc::new(session),
            Err(ChooserOutcome::Empty) => {
                on_notice("No web links in view");
                return None;
            }
            Err(_) => {
                on_notice("No web browser available");
                return None;
            }
        };

        let panel = gtk::Box::new(Orientation::Vertical, 0);
        panel.add_css_class("link-chooser");
        panel.set_halign(Align::End);
        panel.set_valign(Align::End);
        panel.set_accessible_role(gtk::AccessibleRole::Group);
        panel.update_property(&[gtk::accessible::Property::Label("Web links in this pane")]);

        let header = gtk::Box::new(Orientation::Horizontal, 0);
        header.add_css_class("link-chooser-head");
        header.append(&crate::menu::image("globe"));
        let heading = gtk::Label::builder()
            .label("Open link in Browser")
            .xalign(0.0)
            .hexpand(true)
            .build();
        heading.add_css_class("link-chooser-title");
        header.append(&heading);
        let dismiss = gtk::Button::builder()
            .has_frame(false)
            .tooltip_text("Close links (Esc)")
            .child(&crate::menu::image("x"))
            .build();
        dismiss.add_css_class("alder-tool");
        dismiss.update_property(&[gtk::accessible::Property::Label("Close links (Esc)")]);
        let close_cb: Rc<dyn Fn()> = Rc::new(on_close);
        let notice_cb: Rc<dyn Fn(&str)> = Rc::new(on_notice);
        let close_btn = close_cb.clone();
        dismiss.connect_clicked(move |_| close_btn());
        header.append(&dismiss);
        panel.append(&header);

        let list = gtk::Box::new(Orientation::Vertical, 0);
        list.add_css_class("link-chooser-list");
        let mut first_button: Option<gtk::Button> = None;

        for (index, (located, offer)) in session.items().iter().enumerate() {
            let row = gtk::Box::new(Orientation::Horizontal, 0);
            row.add_css_class("link-chooser-row");
            row.append(&crate::menu::image(offer.label.icon()));
            let dest = gtk::Label::builder()
                .label(located.link.display_destination())
                .single_line_mode(true)
                .ellipsize(pango::EllipsizeMode::Middle)
                .xalign(0.0)
                .hexpand(true)
                .build();
            dest.add_css_class("link-target");
            row.append(&dest);
            if located.link.kind() == LinkKind::Osc8 {
                let badge = gtk::Label::new(Some("Link"));
                badge.add_css_class("dim-label");
                row.append(&badge);
            }
            let button = gtk::Button::builder()
                .has_frame(false)
                .child(&row)
                .tooltip_text(located.link.as_str())
                .build();
            button.add_css_class("link-chooser-item");
            button.update_property(&[gtk::accessible::Property::Label(
                &located.link.accessible_label(),
            )]);

            let session = session.clone();
            let close_on_pick = close_cb.clone();
            let notice_on_fail = notice_cb.clone();
            button.connect_clicked(move |_| {
                close_on_pick();
                match session.activate(index) {
                    ChooserOutcome::Delivered => {}
                    ChooserOutcome::NoBrowser => notice_on_fail("No web browser available"),
                    ChooserOutcome::Stale | ChooserOutcome::Empty => {
                        notice_on_fail("That link is no longer available");
                    }
                }
            });

            if first_button.is_none() {
                first_button = Some(button.clone());
            }
            list.append(&button);
        }

        panel.append(&list);
        overlay.add_overlay(&panel);
        if let Some(button) = first_button {
            button.grab_focus();
        }
        Some(Rc::new(Self {
            overlay: overlay.clone(),
            panel,
            _task: RefCell::default(),
        }))
    }
}

pub fn style(tokens: &Tokens) -> Result<String, String> {
    let metric = |name| {
        tokens
            .app(name)
            .ok_or_else(|| format!("no app.{name} token"))
    };
    let family = tokens.font("mono").ok_or("no mono family")?;
    Ok(format!(
        "
.link-tip {{ min-height:{height}px; padding:0 {gap}px; border-spacing:{gap}px; background:@alder-paper-raised; color:@alder-ink; font-weight:500; font-size:{small}px; border-radius:{radius}px; box-shadow:0 0 0 {hair}px @alder-hairline-strong, 0 {hair}px {gap}px @alder-hairline-strong; }}
.link-tip image {{ -gtk-icon-size:{icon}px; }}
.link-tip .link-target, .link-chooser .link-target {{ font-family:'{family}', monospace; color:@alder-ink-2; }}
.link-chooser {{ margin:{pad}px; padding:{gap}px; border-spacing:{gap}px; min-width:{min_w}px; background:@alder-paper-raised; color:@alder-ink; border-radius:{radius}px; box-shadow:0 0 0 {hair}px @alder-hairline-strong, 0 {hair}px {pad}px @alder-hairline-strong; }}
.link-chooser-head {{ border-spacing:{gap}px; padding:0 {gap}px; }}
.link-chooser-head image, .link-chooser-row image {{ -gtk-icon-size:{icon}px; }}
.link-chooser-title {{ font-size:{small}px; font-weight:600; }}
.link-chooser-item {{ padding:{hair}px {gap}px; border-radius:{radius}px; }}
.link-chooser-row {{ border-spacing:{gap}px; }}",
        height = metric("tool")?,
        gap = metric("header-gap")?,
        pad = tokens.space("3").ok_or("no space.3 token")?,
        min_w = metric("sidebar-width")?,
        radius = tokens.radius("control"),
        small = tokens.type_size("small"),
        hair = metric("row-gap")?,
        icon = metric("icon-sm")?,
    ))
}
