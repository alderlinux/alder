//! Each grid owns its hover and gesture. No token or destination leaves it
//! until a primary Ctrl+click confirms the same offer on the same cells.
use crate::{
    backend::vte::Grid,
    groves::{Task, roots},
};
use alder_apps::{
    MimeType,
    open::{EntryKind, Launch, Launcher, Offer, Snapshot},
};
use alder_apps_gio::{Dirs, GioApps, GioLauncher};
use alder_terminal_model::paths::{self, Reference};
use alder_tokens::Tokens;
use groves_core::location::Place;
use libadwaita::gtk::{self, Align, gdk, gio, glib, prelude::*};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
};

/// The grove's hostname is its name (container_spec); the path must still
/// pass from_inside. Never map another host's OSC 7 onto this computer.
pub fn directory(uri: &str, place: &Place) -> Option<PathBuf> {
    if uri.contains(['?', '#', '\0']) {
        return None;
    }
    let (dir, host) = glib::filename_from_uri(uri).ok()?;
    if let Some(host) = host
        && host != "localhost"
        && host != glib::host_name()
        && !matches!(place, Place::Grove(g) if host == g.as_str())
    {
        return None;
    }
    Some(dir)
}

/// Check each component without following a symlink out of a grove. This
/// verifies an observation, not a file descriptor lease across the handoff.
fn kind(path: &Path) -> Option<EntryKind> {
    let mut prefix = PathBuf::new();
    for part in path.components() {
        prefix.push(part);
        let ty = prefix.symlink_metadata().ok()?.file_type();
        if prefix == path {
            return if ty.is_dir() {
                Some(EntryKind::Folder)
            } else if ty.is_file() {
                Some(EntryKind::File)
            } else {
                None
            };
        }
        if !ty.is_dir() {
            return None;
        }
    }
    None
}

async fn inspect(reference: &Reference, fixture: bool) -> Option<(EntryKind, Snapshot)> {
    if fixture {
        return Some((EntryKind::File, alder_terminal_model::fixtures::path_apps()));
    }
    let path = reference.path().to_owned();
    gio::spawn_blocking(move || {
        let kind = kind(&path)?;
        let apps = GioApps::new(Dirs::from_environment());
        let text = MimeType::parse("text/plain").ok()?;
        Some((kind, Snapshot::read(&apps, &[text]).ok()?))
    })
    .await
    .ok()?
}

fn tooltip(offer: &Offer, grid: &gtk::Widget, x: f64, y: f64) -> Option<gtk::Box> {
    let layer = grid.parent()?.downcast::<gtk::Overlay>().ok()?;
    let point = grid.compute_point(&layer, &gtk::graphene::Point::new(x as f32, y as f32))?;
    let tip = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    tip.add_css_class("path-tip");
    tip.set_can_target(false);
    tip.set_accessible_role(gtk::AccessibleRole::Tooltip);
    let fallback = if offer.label == alder_apps::open::OpenLabel::ShowInFiles {
        "folder-open"
    } else {
        "document-edit"
    };
    tip.append(&crate::menu::image(offer.label.icon(), fallback));
    tip.append(&gtk::Label::new(Some(&paths::title(offer))));
    tip.append(&alder_ui::widgets::keycap(
        &alder_view::Keycap::new("Ctrl").ok()?,
    ));
    let click = gtk::Label::new(Some("click"));
    click.add_css_class("dim-label");
    tip.append(&click);
    tip.set_halign(Align::Start);
    tip.set_valign(Align::Start);
    layer.add_overlay(&tip);
    let width = tip.measure(gtk::Orientation::Horizontal, -1).1;
    let height = tip.measure(gtk::Orientation::Vertical, -1).1;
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

#[derive(Default)]
struct Hover {
    reference: Option<Reference>,
    shown: Option<(Offer, gtk::Box)>,
    pressed: bool,
    task: Option<Task>,
}

impl Hover {
    fn clear(&mut self) {
        if let Some((_, tip)) = self.shown.take()
            && let Some(layer) = tip.parent().and_downcast::<gtk::Overlay>()
        {
            layer.remove_overlay(&tip);
        }
        *self = Self::default();
    }
}

fn ctrl(gesture: &gtk::GestureClick) -> bool {
    gesture.current_event_state() & gtk::accelerator_get_default_mod_mask()
        == gdk::ModifierType::CONTROL_MASK
}

fn launch(launch: Launch) {
    glib::spawn_future_local(async move {
        let result =
            gio::spawn_blocking(move || GioLauncher::without_token().launch(&launch)).await;
        if !matches!(result, Ok(Ok(()))) {
            tracing::warn!("cannot open terminal path");
        }
    });
}

type Handoff = Rc<dyn Fn(Launch)>;
type Hit = Rc<dyn Fn(f64, f64) -> Option<Reference>>;

pub fn install(
    grid: &Grid,
    widget: &gtk::Widget,
    place: Place,
    fixture: bool,
    tokens: &Tokens,
) -> Result<(), String> {
    let handoff = (!fixture).then(|| Rc::new(launch) as Handoff);
    connect(grid, widget, place, fixture, tokens, handoff).map(drop)
}

pub(crate) fn connect(
    grid: &Grid,
    widget: &gtk::Widget,
    place: Place,
    fixture: bool,
    tokens: &Tokens,
    handoff: Option<Handoff>,
) -> Result<Hit, String> {
    let delay = tokens.duration("fast").ok_or("missing hover delay")?;
    let state = Rc::new(RefCell::new(Hover::default()));
    let reset = state.clone();
    let probe = grid.path_probe(move || reset.borrow_mut().clear())?;
    let roots = roots(if fixture {
        "/home/rowan".into()
    } else {
        glib::home_dir()
    });
    let hit: Hit = Rc::new(move |x, y| {
        let (text, uri) = probe(x, y)?;
        paths::recognise(&text, &directory(&uri, &place)?, &place, &roots)
    });
    let reset = state.clone();
    widget.connect_unmap(move |_| reset.borrow_mut().clear());
    if let Some(adjustment) = widget
        .dynamic_cast_ref::<gtk::Scrollable>()
        .and_then(gtk::Scrollable::vadjustment)
    {
        let reset = state.clone();
        adjustment.connect_value_changed(move |_| reset.borrow_mut().clear());
    }
    let reset = state.clone();
    widget.connect_notify_local(Some("current-directory-uri"), move |_, _| {
        reset.borrow_mut().clear()
    });
    let motion = gtk::EventControllerMotion::new();
    let reset = state.clone();
    motion.connect_leave(move |_| reset.borrow_mut().clear());
    let moving = state.clone();
    let at = hit.clone();
    let moved = move |motion: &gtk::EventControllerMotion, x, y| {
        let reference = at(x, y);
        let mut hover = moving.borrow_mut();
        if hover.reference == reference {
            return;
        }
        hover.clear();
        let Some(reference) = reference else { return };
        hover.reference = Some(reference.clone());
        let pending = Rc::downgrade(&moving);
        let weak = motion.downgrade();
        let at = at.clone();
        hover.task = Some(Task::new(async move {
            glib::timeout_future(delay).await;
            if let Some((kind, apps)) = inspect(&reference, fixture).await
                && let Some(offer) = reference.offer(kind, &apps)
                && at(x, y) == Some(reference)
                && let Some(state) = pending.upgrade()
                && let Some(widget) = weak.upgrade().and_then(|m| m.widget())
                && let Some(tip) = tooltip(&offer, &widget, x, y)
            {
                state.borrow_mut().shown = Some((offer, tip));
            }
        }));
    };
    motion.connect_enter(moved.clone());
    motion.connect_motion(moved);
    widget.add_controller(motion);
    if let Some(handoff) = handoff {
        activation(widget, state, hit.clone(), fixture, handoff);
    }
    Ok(hit)
}

fn activation(
    widget: &gtk::Widget,
    state: Rc<RefCell<Hover>>,
    hit: Hit,
    fixture: bool,
    handoff: Handoff,
) {
    let click = gtk::GestureClick::new();
    click.set_button(gdk::BUTTON_PRIMARY);
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    let press = state.clone();
    let at = hit.clone();
    click.connect_pressed(move |gesture, count, x, y| {
        let mut hover = press.borrow_mut();
        hover.pressed =
            count == 1 && ctrl(gesture) && hover.shown.is_some() && at(x, y) == hover.reference;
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
        let Some(reference) = hit(x, y).filter(|r| Some(r) == hover.reference.as_ref()) else {
            return;
        };
        let shown = shown.clone();
        let hit = hit.clone();
        let handoff = handoff.clone();
        hover.task = Some(Task::new(async move {
            if let Some((kind, apps)) = inspect(&reference, fixture).await
                && hit(x, y).as_ref() == Some(&reference)
                && let Some(launch) = reference.confirm(&shown, kind, &apps)
            {
                handoff(launch);
            }
        }));
    });
    widget.add_controller(click);
}

pub fn style(tokens: &Tokens) -> Result<String, String> {
    let metric = |name| {
        tokens
            .app(name)
            .ok_or_else(|| format!("no app.{name} token"))
    };
    Ok(format!("
.path-tip {{ min-height:{height}px; padding:0 {gap}px; border-spacing:{gap}px; background:@alder-paper-raised; color:@alder-ink; font-weight:500; font-size:{small}px; border-radius:{radius}px; box-shadow:0 0 0 {hair}px @alder-hairline-strong, 0 {hair}px {gap}px @alder-hairline-strong; }}
.path-tip image {{ -gtk-icon-size:{icon}px; }}",
    height=metric("tool")?, gap=metric("header-gap")?, radius=tokens.radius("control"), small=tokens.type_size("small"), hair=metric("row-gap")?, icon=metric("icon-sm")?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use groves_core::kernel::GroveName;

    #[test]
    fn directory_is_local_to_the_reporting_session() {
        let work = Place::Grove(GroveName::parse("work").unwrap());
        let uri = "file://work/home/u/Groves/work/a%20b";
        assert_eq!(
            directory(uri, &work),
            Some("/home/u/Groves/work/a b".into())
        );
        for bad in [
            "file://other.invalid/home/u",
            "https://work/",
            "file:///tmp?x",
            "file:///tmp#y",
            "file:///a%00b",
            "file:///bad%",
        ] {
            assert!(directory(bad, &work).is_none());
        }
    }

    #[test]
    fn only_plain_entries_without_link_ancestors_are_eligible() {
        use std::{fs, os::unix::fs::symlink};
        let root =
            std::env::temp_dir().join(format!("alder-terminal-paths-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let sub = root.join("sub");
        fs::create_dir(&sub).unwrap();
        fs::write(sub.join("x"), b"test").unwrap();
        symlink(&sub, root.join("link")).unwrap();
        assert_eq!(kind(&sub), Some(EntryKind::Folder));
        assert_eq!(kind(&sub.join("x")), Some(EntryKind::File));
        assert_eq!(kind(&sub.join("missing")), None);
        assert_eq!(kind(&root.join("link")), None);
        assert_eq!(kind(&root.join("link/x")), None);
        fs::remove_dir_all(root).unwrap();
    }
}
