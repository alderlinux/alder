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
use rustix::fs::{CWD, FileType, Mode, OFlags, ResolveFlags, Stat, fstat, openat2};
use std::{
    cell::RefCell,
    os::fd::OwnedFd,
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

/// Keep the observed inode alive for the lifetime of its offer. Do not
/// read the file, open devices for IO or follow any part of a symlink chain.
struct Pinned {
    _fd: OwnedFd,
    stat: Stat,
}

struct Entry {
    kind: EntryKind,
    pin: Option<Pinned>, // Only the childless recording has no inode.
}

impl Entry {
    fn open(path: &Path) -> Option<Self> {
        let fd = openat2(
            CWD,
            path,
            OFlags::PATH | OFlags::CLOEXEC,
            Mode::empty(),
            ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_MAGICLINKS,
        )
        .ok()?;
        let stat = fstat(&fd).ok()?;
        let file_type = FileType::from_raw_mode(stat.st_mode);
        let kind = if file_type == FileType::RegularFile {
            EntryKind::File
        } else if file_type == FileType::Directory {
            EntryKind::Folder
        } else {
            return None;
        };
        Some(Self {
            kind,
            pin: Some(Pinned { _fd: fd, stat }),
        })
    }

    fn same(&self, other: &Self) -> bool {
        self.kind == other.kind
            && match (&self.pin, &other.pin) {
                (Some(a), Some(b)) => {
                    a.stat.st_dev == b.stat.st_dev && a.stat.st_ino == b.stat.st_ino
                }
                (None, None) => true,
                _ => false,
            }
    }
}

fn resolve(reference: &Reference) -> Option<Entry> {
    let entry = Entry::open(reference.lookup_path())?;
    if reference.lookup_path() != reference.path() && !entry.same(&Entry::open(reference.path())?) {
        return None;
    }
    Some(entry)
}

fn live_inspection(
    reference: &Reference,
    catalogue: impl FnOnce() -> Option<Snapshot>,
) -> Option<(Entry, Snapshot)> {
    // The catalogue can block. Resolve the complete path afterwards,
    // including the original cwd for a leading `../`.
    let apps = catalogue()?;
    Some((resolve(reference)?, apps))
}

async fn inspect(reference: Reference, fixture: bool) -> Option<(Entry, Snapshot)> {
    if fixture {
        return Some((
            Entry {
                kind: EntryKind::File,
                pin: None,
            },
            alder_terminal_model::fixtures::path_apps(),
        ));
    }
    gio::spawn_blocking(move || {
        live_inspection(&reference, || {
            let apps = GioApps::new(Dirs::from_environment());
            let text = MimeType::parse("text/plain").ok()?;
            Snapshot::read(&apps, &[text]).ok()
        })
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
    } else if offer.label == alder_apps::open::OpenLabel::Editor {
        "document-edit"
    } else {
        "document-open"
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

struct Shown {
    offer: Offer,
    entry: Entry,
}

#[derive(Default)]
struct Pointer {
    reference: Option<Reference>,
    shown: Option<(Rc<Shown>, gtk::Box)>,
    pressed: bool,
    preview: Option<Task>,
    confirmation: Option<Task>,
}

impl Pointer {
    // A completed release belongs to the pane, not to the pointer's next hit.
    fn leave(&mut self) {
        if let Some((_, tip)) = self.shown.take()
            && let Some(layer) = tip.parent().and_downcast::<gtk::Overlay>()
        {
            layer.remove_overlay(&tip);
        }
        self.reference = None;
        self.pressed = false;
        self.preview = None;
    }

    fn invalidate(&mut self) {
        self.leave();
        self.confirmation = None;
    }

    fn confirm(
        &mut self,
        shown: Rc<Shown>,
        reference: Reference,
        inspection: impl Future<Output = Option<(Entry, Snapshot)>> + 'static,
        recheck: impl FnOnce() -> Option<Reference> + 'static,
        handoff: Sender,
    ) {
        self.confirmation = Some(Task::new(async move {
            if let Some((entry, apps)) = inspection.await
                && recheck().as_ref() == Some(&reference)
                && shown.entry.same(&entry)
                && let Some(launch) = reference.confirm(&shown.offer, entry.kind, &apps)
            {
                handoff(Handoff {
                    launch,
                    entry,
                    reference,
                });
            }
        }));
    }
}

fn ctrl(gesture: &gtk::GestureClick) -> bool {
    gesture.current_event_state() & gtk::accelerator_get_default_mod_mask()
        == gdk::ModifierType::CONTROL_MASK
}

pub(crate) struct Handoff {
    launch: Launch,
    entry: Entry,
    reference: Reference,
}

impl Handoff {
    pub(crate) fn deliver(self, launcher: &dyn Launcher) -> bool {
        // The worker may have waited in a queue. Check again immediately
        // before the launcher takes a path (not a descriptor).
        if self.entry.pin.is_some()
            && !resolve(&self.reference).is_some_and(|now| self.entry.same(&now))
        {
            return false;
        }
        launcher.launch(&self.launch).is_ok()
    }
}

fn launch(handoff: Handoff) {
    let result = gio::spawn_blocking(move || handoff.deliver(&GioLauncher::without_token()));
    glib::spawn_future_local(async move {
        if !matches!(result.await, Ok(true)) {
            tracing::warn!("cannot open terminal path");
        }
    });
}

type Sender = Rc<dyn Fn(Handoff)>;
type Hit = Rc<dyn Fn(f64, f64) -> Option<Reference>>;

pub fn install(
    grid: &Grid,
    widget: &gtk::Widget,
    place: Place,
    fixture: bool,
    tokens: &Tokens,
) -> Result<(), String> {
    let handoff = (!fixture).then(|| Rc::new(launch) as Sender);
    connect(grid, widget, place, fixture, tokens, handoff).map(drop)
}

pub(crate) fn connect(
    grid: &Grid,
    widget: &gtk::Widget,
    place: Place,
    fixture: bool,
    tokens: &Tokens,
    handoff: Option<Sender>,
) -> Result<Hit, String> {
    let delay = tokens.duration("fast").ok_or("missing hover delay")?;
    let state = Rc::new(RefCell::new(Pointer::default()));
    let reset = state.clone();
    let probe = grid.path_probe(move || reset.borrow_mut().invalidate())?;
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
    widget.connect_unmap(move |_| reset.borrow_mut().invalidate());
    if let Some(adjustment) = widget
        .dynamic_cast_ref::<gtk::Scrollable>()
        .and_then(gtk::Scrollable::vadjustment)
    {
        let reset = state.clone();
        adjustment.connect_value_changed(move |_| reset.borrow_mut().invalidate());
    }
    let reset = state.clone();
    widget.connect_notify_local(Some("current-directory-uri"), move |_, _| {
        reset.borrow_mut().invalidate()
    });
    let motion = gtk::EventControllerMotion::new();
    let reset = state.clone();
    motion.connect_leave(move |_| reset.borrow_mut().leave());
    let moving = state.clone();
    let at = hit.clone();
    let moved = move |motion: &gtk::EventControllerMotion, x, y| {
        let reference = at(x, y);
        let mut hover = moving.borrow_mut();
        if hover.reference == reference {
            return;
        }
        hover.leave();
        let Some(reference) = reference else { return };
        hover.reference = Some(reference.clone());
        let pending = Rc::downgrade(&moving);
        let weak = motion.downgrade();
        let at = at.clone();
        hover.preview = Some(Task::new(async move {
            glib::timeout_future(delay).await;
            if let Some((entry, apps)) = inspect(reference.clone(), fixture).await
                && let Some(offer) = reference.offer(entry.kind, &apps)
                && at(x, y) == Some(reference)
                && let Some(state) = pending.upgrade()
                && let Some(widget) = weak.upgrade().and_then(|m| m.widget())
                && let Some(tip) = tooltip(&offer, &widget, x, y)
            {
                state.borrow_mut().shown = Some((Rc::new(Shown { offer, entry }), tip));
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
        let inspection = inspect(reference.clone(), fixture);
        hover.confirm(
            shown,
            reference,
            inspection,
            move || hit(x, y),
            handoff.clone(),
        );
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
mod tests;
