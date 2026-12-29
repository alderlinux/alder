use std::cell::{Cell, RefCell};
use std::rc::Rc;

use alder_tokens::Tokens;
use alder_view::{ActionId, Confirm, Conflict, Progress, ProgressState, Side};
use gtk4 as gtk;
use gtk4::glib;
use gtk4::graphene;
use gtk4::gsk;
use gtk4::prelude::*;
use gtk4::subclass::prelude::*;

use super::button::button;
use super::{metric, metric_f, name};

fn shell(title: &str) -> (gtk::Box, gtk::Box) {
    let dialog = gtk::Box::new(gtk::Orientation::Vertical, 0);
    dialog.add_css_class("alder-dlg");
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    head.add_css_class("alder-dh");
    let t = gtk::Label::new(Some(title));
    t.set_hexpand(true);
    t.set_xalign(0.5);
    head.append(&t);
    dialog.append(&head);
    let body = gtk::Box::new(gtk::Orientation::Vertical, metric("dlg-side-gap"));
    body.add_css_class("alder-db");
    dialog.append(&body);
    (dialog, body)
}

fn actions(dialog: &gtk::Box) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, metric("dlg-act-gap"));
    row.add_css_class("alder-da");
    row.set_halign(gtk::Align::End);
    dialog.append(&row);
    row
}

/// A question with two answers. Emits the chosen action's id and nothing else; the app turns the
/// answer into whatever it permits. Destructive styling comes from the view's `Emphasis::Danger`.
type Answer = Rc<dyn Fn(&ActionId, bool)>;

pub fn confirm(view: &Confirm, on_answer: impl Fn(&ActionId) + 'static) -> gtk::Widget {
    let on_answer: Rc<dyn Fn(&ActionId)> = Rc::new(on_answer);
    let (dialog, body) = shell(view.title().as_str());
    let text = gtk::Label::new(Some(view.body().as_str()));
    text.set_wrap(true);
    text.set_xalign(0.0);
    text.set_max_width_chars(48);
    body.append(&text);
    let row = actions(&dialog);
    row.append(&button(view.cancel(), false, &on_answer));
    row.append(&button(view.confirm(), false, &on_answer));
    dialog.upcast()
}

fn side(s: &Side, incoming: bool) -> gtk::Widget {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.add_css_class("alder-side-box");
    if incoming {
        b.add_css_class("incoming");
    }
    b.set_hexpand(true);
    let h = gtk::Label::new(Some(s.heading.as_str()));
    h.add_css_class("alder-side-head");
    h.set_xalign(0.0);
    let d = gtk::Label::new(Some(s.detail.as_str()));
    d.add_css_class("alder-side-detail");
    d.set_xalign(0.0);
    b.append(&h);
    b.append(&d);
    b.upcast()
}

/// Two things want one name: both shown side by side, exactly the view's choices as buttons (the
/// first is the suggested one, drawn by its emphasis), and the "do the same for the rest" box when
/// the view offers one. Emits the chosen id and whether the box was ticked.
pub fn conflict(view: &Conflict, on_answer: impl Fn(&ActionId, bool) + 'static) -> gtk::Widget {
    let (dialog, body) = shell(view.title().as_str());
    let sides = gtk::Box::new(gtk::Orientation::Horizontal, metric("dlg-side-gap"));
    sides.set_homogeneous(true);
    sides.append(&side(view.existing(), false));
    sides.append(&side(view.incoming(), true));
    body.append(&sides);
    let rest = view.apply_to_rest().map(|label| {
        let check = gtk::CheckButton::with_label(label.as_str());
        name(&check, label);
        body.append(&check);
        check
    });
    let ticked = Rc::new(Cell::new(false));
    if let Some(check) = &rest {
        let t = Rc::clone(&ticked);
        check.connect_toggled(move |c| t.set(c.is_active()));
    }
    let answer: Answer = Rc::new(on_answer);
    let row = actions(&dialog);
    for choice in view.choices() {
        let a = Rc::clone(&answer);
        let t = Rc::clone(&ticked);
        let relay: Rc<dyn Fn(&ActionId)> = Rc::new(move |id| a(id, t.get()));
        row.append(&button(choice, false, &relay));
    }
    dialog.upcast()
}

// ---- the progress ring ----

mod imp {
    use std::cell::RefCell;

    use super::*;

    #[derive(Default)]
    pub struct Ring {
        pub state: RefCell<Option<ProgressState>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Ring {
        const NAME: &'static str = "AlderRing";
        type Type = super::Ring;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Ring {}

    impl WidgetImpl for Ring {
        fn snapshot(&self, snap: &gtk::Snapshot) {
            let widget = self.obj();
            let Some(state) = *self.state.borrow() else {
                return;
            };
            let side = widget.width().min(widget.height()) as f32;
            if side <= 0.0 {
                return;
            }
            let ink = widget.color();
            let tokens = Tokens::load().ok();
            let dark = ink.red() + ink.green() + ink.blue() > 1.5;
            let wash = tokens.as_ref().map(|t| {
                let p = if dark { &t.dark } else { &t.light };
                let c = p.get("fill-3");
                gtk::gdk::RGBA::new(
                    f32::from(c.r) / 255.0,
                    f32::from(c.g) / 255.0,
                    f32::from(c.b) / 255.0,
                    f32::from(c.a) / 255.0,
                )
            });
            let width = metric_f("ring-stroke");
            let r = (side - width) / 2.0;
            let (cx, cy) = (widget.width() as f32 / 2.0, widget.height() as f32 / 2.0);
            let track = gsk::PathBuilder::new();
            track.add_circle(&graphene::Point::new(cx, cy), r);
            let stroke = gsk::Stroke::new(width);
            stroke.set_line_cap(gsk::LineCap::Round);
            if let Some(w) = wash {
                snap.append_stroke(&track.to_path(), &stroke, &w);
            }
            let fraction = match state {
                ProgressState::Indeterminate => 0.25,
                ProgressState::Running(p) | ProgressState::Attention(p) => {
                    f32::from(p.get()) / 1000.0
                }
            };
            if fraction > 0.0 {
                // An arc from twelve o'clock, clockwise, as a run of short chords.
                let arc = gsk::PathBuilder::new();
                let steps = 64_u32;
                let used = ((fraction * steps as f32).ceil() as u32).clamp(1, steps);
                for i in 0..=used {
                    let t = (i as f32 / steps as f32).min(fraction) * std::f32::consts::TAU;
                    let (x, y) = (cx + r * t.sin(), cy - r * t.cos());
                    if i == 0 {
                        arc.move_to(x, y);
                    } else {
                        arc.line_to(x, y);
                    }
                }
                snap.append_stroke(&arc.to_path(), &stroke, &ink);
            }
        }
    }
}

glib::wrapper! {
    /// A circular progress drawing.
    pub struct Ring(ObjectSubclass<imp::Ring>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

/// A job's progress as a ring: an arc for how far, a warning dot when it needs the user. An
/// indeterminate job shows a quarter arc (it does not spin; the popover's text says what is
/// happening, and a static ring keeps screenshots and reduced motion honest).
pub fn progress_ring(view: &Progress) -> gtk::Widget {
    let ring: Ring = glib::Object::new();
    ring.add_css_class("alder-ring");
    ring.set_size_request(metric("ring-size"), metric("ring-size"));
    ring.set_halign(gtk::Align::Center);
    ring.set_valign(gtk::Align::Center);
    set_progress_ring(ring.upcast_ref(), view);
    ring.upcast()
}

/// Shows `view` on a ring made by [`progress_ring`], keeping the widget (a press on it is not
/// lost to an update). Anything that is not such a ring is left alone.
pub fn set_progress_ring(ring: &gtk::Widget, view: &Progress) {
    let Some(ring) = ring.downcast_ref::<Ring>() else {
        return;
    };
    *ring.imp().state.borrow_mut() = Some(view.state);
    if matches!(view.state, ProgressState::Attention(_)) {
        ring.add_css_class("attention");
    } else {
        ring.remove_css_class("attention");
    }
    name(ring, &view.label);
    ring.queue_draw();
}

/// One job's title, bar and detail line, updated in place.
pub struct JobLine {
    root: gtk::Box,
    title: gtk::Label,
    bar: gtk::ProgressBar,
    detail: gtk::Label,
}

impl JobLine {
    pub fn new(job: &Progress) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, metric("key-gap"));
        // A width that does not depend on the text: the numbers change length as they move, and a popover that grows and
        // shrinks carries its buttons out from under the pointer.
        root.set_size_request(metric("pop-width"), -1);
        let title = gtk::Label::new(None);
        title.add_css_class("alder-pjob");
        title.set_xalign(0.0);
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        title.set_max_width_chars(1);
        root.append(&title);
        let bar = gtk::ProgressBar::new();
        bar.add_css_class("alder-jobbar");
        root.append(&bar);
        let detail = gtk::Label::new(None);
        detail.add_css_class("alder-pdetail");
        detail.set_xalign(0.0);
        detail.set_ellipsize(gtk::pango::EllipsizeMode::End);
        detail.set_max_width_chars(1);
        root.append(&detail);
        let line = Self {
            root,
            title,
            bar,
            detail,
        };
        line.update(job);
        line
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.root
    }

    /// Shows `job`, touching a widget only where its value changed.
    pub fn update(&self, job: &Progress) {
        if self.title.label().as_str() != job.label.as_str() {
            self.title.set_label(job.label.as_str());
        }
        let (fraction, attention) = match job.state {
            ProgressState::Indeterminate => (0.0, false),
            ProgressState::Running(p) => (f64::from(p.get()) / 1000.0, false),
            ProgressState::Attention(p) => (f64::from(p.get()) / 1000.0, true),
        };
        if attention {
            self.bar.add_css_class("attention");
        } else {
            self.bar.remove_css_class("attention");
        }
        self.bar.set_fraction(fraction);
        name(&self.bar, &job.label);
        let text = job.detail.as_ref().map_or("", |d| d.as_str());
        if self.detail.label().as_str() != text {
            self.detail.set_label(text);
        }
        self.detail.set_visible(job.detail.is_some());
    }
}

/// Header button + progress ring + popover shell for background jobs (#1532).
///
/// Apps update the ring in place with [`JobsPopover::update_ring`] and swap the popover body
/// whenever the list of jobs or conflict prompts changes structurally via
/// [`JobsPopover::set_body`].
pub struct JobsPopover {
    button: gtk::MenuButton,
    ring: RefCell<Option<gtk::Widget>>,
    popover: gtk::Popover,
}

impl Default for JobsPopover {
    fn default() -> Self {
        Self::new()
    }
}

impl JobsPopover {
    /// Builds a hidden job ring button and its attached popover.
    pub fn new() -> Self {
        let popover = gtk::Popover::new();
        popover.set_has_arrow(true);
        // Keys go to the popover when it opens: Tab walks Pause, Cancel and conflict actions
        // instead of the window behind it.
        popover.connect_map(|p| {
            p.child_focus(gtk::DirectionType::TabForward);
        });
        let button = gtk::MenuButton::new();
        button.set_has_frame(false);
        button.add_css_class("alder-tool");
        button.set_valign(gtk::Align::Center);
        button.set_popover(Some(&popover));
        button.set_visible(false);
        Self {
            button,
            ring: RefCell::new(None),
            popover,
        }
    }

    /// The header button holding the progress ring.
    pub fn button(&self) -> &gtk::MenuButton {
        &self.button
    }

    /// The attached popover.
    pub fn popover(&self) -> &gtk::Popover {
        &self.popover
    }

    /// The current header progress ring widget, once initialized.
    pub fn ring(&self) -> Option<gtk::Widget> {
        self.ring.borrow().clone()
    }

    /// Whether the popover is currently open.
    pub fn is_open(&self) -> bool {
        self.popover.is_visible()
    }

    /// Opens the popover.
    pub fn popup(&self) {
        self.popover.popup();
    }

    /// Updates the header ring's state and accessible label (or hides the button when `None`).
    pub fn update_ring(&self, progress: Option<&Progress>) {
        match progress {
            Some(p) => {
                let existing = self.ring.borrow().clone();
                if let Some(ring) = existing {
                    set_progress_ring(&ring, p);
                } else {
                    let ring = progress_ring(p);
                    self.button.set_child(Some(&ring));
                    self.ring.replace(Some(ring));
                }
                name(&self.button, &p.label);
                self.button.set_tooltip_text(Some(p.label.as_str()));
                self.button.set_visible(true);
            }
            None => {
                self.popover.popdown();
                self.button.set_visible(false);
            }
        }
    }

    /// Replaces the popover's child widget, preserving keyboard focus when it was inside.
    pub fn set_body(&self, child: &gtk::Widget) {
        let had_focus = self.popover.is_visible()
            && self
                .popover
                .root()
                .and_then(|r| gtk::prelude::RootExt::focus(&r))
                .is_some_and(|w| w.is_ancestor(&self.popover));
        self.popover.set_child(Some(child));
        if had_focus {
            self.popover.child_focus(gtk::DirectionType::TabForward);
        }
    }
}
