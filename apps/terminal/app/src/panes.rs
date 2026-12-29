//! One stack page per tab. Changing the tree moves existing grids; it never
//! starts sessions. A focus, title, output or drag event leaves the tree mounted.
use crate::backend::{Backend, vte::Grid};
use crate::header::SendEvent;
use alder_terminal_model::{Axis, Divider, Event, PaneId, PaneView, Share, TabView, Tree};
use alder_tokens::Tokens;
use alder_view::Dye;
use libadwaita::gtk::{
    self, Align,
    Orientation::{Horizontal, Vertical},
    gio, glib, pango,
    prelude::*,
};
use std::collections::BTreeMap;

pub struct Page {
    pub root: gtk::Box,
    leaves: Vec<Leaf>,
}

impl Page {
    pub fn new(stack: &gtk::Stack) -> Self {
        let root = gtk::Box::new(Vertical, 0);
        stack.add_child(&root);
        Self {
            root,
            leaves: Vec::new(),
        }
    }

    pub fn show(
        &mut self,
        tab: &TabView,
        tree: &Tree,
        sessions: &BTreeMap<PaneId, Grid>,
        send: &SendEvent,
        tokens: &Tokens,
    ) -> Result<bool, String> {
        // Insertion and removal are the only topology edits. Their fresh IDs
        // distinguish even a one-for-one replacement after failed startup.
        let changed = self
            .leaves
            .iter()
            .map(|leaf| leaf.id)
            .ne(tab.panes.iter().map(|p| p.id));
        if changed {
            for leaf in self.leaves.drain(..) {
                leaf.layer.set_child(gtk::Widget::NONE);
            }
            if let Some(child) = self.root.first_child() {
                self.root.remove(&child);
            }
            let layout = mount(tree, sessions, &mut self.leaves, send, tokens)?;
            self.root.append(&layout);
        }
        for (leaf, view) in self.leaves.iter().zip(&tab.panes) {
            leaf.show(view, tab.panes.len() > 1, tab.pane == view.id);
        }
        Ok(changed)
    }
}

struct Leaf {
    id: PaneId,
    frame: gtk::Box,
    grid: gtk::Widget,
    layer: gtk::Overlay,
    detail: gtk::Label,
    label: gtk::Overlay,
    marker: gtk::Box,
}

impl Leaf {
    fn new(id: PaneId, session: &Grid, send: SendEvent, tokens: &Tokens) -> Result<Self, String> {
        let grid = session.widget().ok_or("missing pane grid")?;
        let frame = gtk::Box::new(Vertical, 0);
        frame.set_hexpand(true);
        frame.set_vexpand(true);
        let label = gtk::Overlay::new();
        label.add_css_class("pane-label");
        let marker = gtk::Box::new(Horizontal, 0);
        marker.add_css_class("marker");
        marker.set_halign(Align::Start);
        marker.set_valign(Align::End);
        let detail = gtk::Label::builder()
            .single_line_mode(true)
            .ellipsize(pango::EllipsizeMode::Start)
            .xalign(0.0)
            .hexpand(true)
            .build();
        detail.add_css_class("directory");
        frame.append(&label);
        grid.set_vexpand(true);
        let layer = crate::gutter::layer(&grid, session, tokens)?;
        frame.append(&layer);
        let click = gtk::GestureClick::new();
        click.set_propagation_phase(gtk::PropagationPhase::Capture);
        click.connect_pressed(move |_, _, _, _| send(Event::FocusPane(id)));
        frame.add_controller(click);
        Ok(Self {
            id,
            layer,
            frame,
            grid,
            detail,
            label,
            marker,
        })
    }

    fn show(&self, view: &PaneView, split: bool, selected: bool) {
        self.layer.set_focusable(!self.grid.is_sensitive());
        self.label.set_visible(split);
        if !split {
            return;
        }
        if self.label.child().is_none() {
            let row = gtk::Box::new(Horizontal, 0);
            row.append(&alder_ui::widgets::chip(&view.target));
            row.append(&self.detail);
            self.label.set_child(Some(&row));
            self.label.add_overlay(&self.marker);
        }
        for dye in Dye::ALL {
            self.marker.remove_css_class(dye.token());
        }
        if let Some(dye) = view.accent {
            self.marker.add_css_class(dye.token());
        }
        if self.detail.text().as_str() != view.detail.as_str() {
            self.detail.set_text(view.detail.as_str());
        }
        if selected {
            self.frame.remove_css_class("unfocused-pane");
        } else {
            self.frame.add_css_class("unfocused-pane");
        }
    }
}

fn mount(
    tree: &Tree,
    sessions: &BTreeMap<PaneId, Grid>,
    leaves: &mut Vec<Leaf>,
    send: &SendEvent,
    tokens: &Tokens,
) -> Result<gtk::Widget, String> {
    match tree {
        Tree::Pane(session) => {
            let grid = sessions.get(&session.id).ok_or("missing pane grid")?;
            let leaf = Leaf::new(session.id, grid, send.clone(), tokens)?;
            let frame = leaf.frame.clone();
            leaves.push(leaf);
            Ok(frame.upcast())
        }
        Tree::Split(divider, a, b) => {
            let paned = gtk::Paned::builder()
                .orientation(match divider.axis {
                    Axis::Horizontal => Horizontal,
                    Axis::Vertical => Vertical,
                })
                .resize_start_child(true)
                .resize_end_child(true)
                .shrink_start_child(false)
                .shrink_end_child(false)
                .start_child(&mount(a, sessions, leaves, send, tokens)?)
                .end_child(&mount(b, sessions, leaves, send, tokens)?)
                .build();
            wire_divider(&paned, *divider, send.clone());
            Ok(paned.upcast())
        }
    }
}

fn extent(paned: &gtk::Paned) -> Option<i32> {
    let size = |child: gtk::Widget| match paned.orientation() {
        Horizontal => child.width(),
        _ => child.height(),
    };
    size(paned.start_child()?).checked_add(size(paned.end_child()?))
}

fn wire_divider(paned: &gtk::Paned, divider: Divider, send: SendEvent) {
    let actions = gio::SimpleActionGroup::new();
    let resize = gio::SimpleAction::new("resize", None);
    let weak = paned.downgrade();
    resize.connect_activate(move |_, _| {
        if let Some(paned) = weak.upgrade()
            && paned.is_mapped()
            && let Some(share) =
                extent(&paned).and_then(|total| Share::new(paned.position(), total))
        {
            send(Event::Resize(divider.id, share));
        }
    });
    actions.add_action(&resize);
    paned.insert_action_group("pane", Some(&actions));
    // Apply the saved share only once the children have real allocations. GTK
    // then enforces both minimum requests and handles dragging and window resize.
    paned.add_tick_callback(move |paned, _| {
        let Some(position) = extent(paned).and_then(|total| divider.share.position(total)) else {
            return glib::ControlFlow::Continue;
        };
        paned.set_position(position);
        paned.connect_position_notify(|paned| {
            let weak = paned.downgrade();
            glib::idle_add_local_once(move || {
                if let Some(paned) = weak.upgrade()
                    && paned.is_mapped()
                    && let Err(error) = paned.activate_action(crate::commands::RESIZE, None)
                {
                    tracing::warn!(%error, "cannot record pane resize");
                }
            });
        });
        glib::ControlFlow::Break
    });
}

pub fn style(tokens: &Tokens) -> Result<String, String> {
    let metric = |name| {
        tokens
            .app(name)
            .ok_or_else(|| format!("no app.{name} token"))
    };
    let mut css = format!("
.terminal-tab .pane-count {{ border-spacing:{gap}px; font-size:{small}px; color:@alder-ink-3; }}
.terminal-tab .pane-count image, .terminal-tab image.finished {{ -gtk-icon-size:{icon}px; }}
.terminal-tab image.finished {{ min-height:{size}px; min-width:{size}px; background:@alder-ok-soft; color:@alder-ok-text; border-radius:{pill}px; }}
.terminal-body paned > separator {{ background:@alder-hairline-strong; min-width:{hair}px; min-height:{hair}px; }}
.terminal-body paned > separator:hover {{ background:@alder-accent; }}
.terminal-body .pane-label {{ min-height:{height}px; background:@alder-paper-side; padding:0 {pad}px; box-shadow:inset 0 -{hair}px @alder-hairline; }}
.pane-label .alder-chip {{ background:none; color:@alder-ink; font-weight:600; padding:0; font-size:{small}px; }}
.pane-label .alder-mono {{ margin-right:{gap}px; }}
.pane-label .directory {{ margin-left:{gap}px; --terminal-mono:'{family}', monospace; font-family:var(--terminal-mono); font-size:{small}px; color:@alder-ink-3; }}
.pane-label .marker {{ min-height:{stroke}px; min-width:{width}px; background:@alder-ink-3; }}
.unfocused-pane .pane-label .marker {{ opacity:0; }}
.unfocused-pane .pane-label .alder-chip {{ color:@alder-ink-2; }}
.unfocused-pane .terminal-grid {{ opacity:{dim}; }}",
        size=metric("mono")?,gap=metric("tag-pad")?,small=tokens.type_size("small"),icon=metric("icon-sm")?,pill=tokens.radius("pill"),
        hair=metric("row-gap")?,height=metric("banner-icon")?,pad=metric("header-pad-start")?,
        family=tokens.font("mono").ok_or("no mono family")?,stroke=metric("stack-stroke")?,
        width=metric("table-name-inset")?,dim=metric("chart-dashed-opacity")?,
    );
    for dye in Dye::ALL {
        let name = dye.token();
        css.push_str(&format!(
            "\n.pane-label .marker.{name} {{ background:@alder-grove-{name}; }}"
        ));
    }
    Ok(css)
}
