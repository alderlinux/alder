//! Widgets. Everything shown comes from a `CardView` or a small struct made
//! here from the model; nothing is decided in this file.

use crate::ui::app::{App, Grove, Msg, Page, Widgets};
use crate::ui::channel::Sender;
use crate::ui::detail::{Bar, Spark};
use alder_ui::widgets::MonogramSize;
use alder_view::{
    Action, ActionId, Chip, Dye, EmptyState, IconName, Keycap, Label as ViewLabel, Lead, Monogram,
    Permille, Row, RowId, Section, Segment, SegmentedMeter, Sidebar, Text, Tint, Toast, Trailing,
};
use groves_core::curated::Tile;
use groves_kernel::{GroveId, State};
use groves_model::format;
use groves_model::stats::MemoryLimit;
use groves_model::view::{Block, CardView, Middle, Pill, Stat, Tone, cpu_limit, memory_limit};
use libadwaita as adw;
use libadwaita::gtk;
use libadwaita::gtk::prelude::*;
use libadwaita::prelude::*;

/// The fixed frame of the window.
pub struct Ui {
    /// The window's content, under the slot a toast appears in.
    pub toasts: gtk::Box,
    pub sidebar_bin: adw::Bin,
    pub storage_total: gtk::Label,
    pub storage_ribbon_bin: adw::Bin,
    pub storage_count: gtk::Label,
    pub storage_free: gtk::Label,
    pub title: gtk::Label,
    pub header_sub: gtk::Label,
    pub header_actions: gtk::Box,
    pub back: gtk::Button,
    parent_crumb: gtk::Box,
    pub bin: adw::Bin,
    pub footer_left: gtk::Label,
    pub footer_hints: gtk::Box,
    pub split: adw::NavigationSplitView,
}

/// What was last drawn, to redraw only what changed.
#[derive(Default)]
pub struct Rendered {
    screen: Option<Screen>,
    sidebar: Option<SidebarState>,
    footer: Option<String>,
    header_sub: Option<String>,
    toast_seq: u64,
    storage: Option<StorageState>,
    cards: Vec<(GroveId, CardWidget)>,
    detail: Option<(GroveId, CardWidget)>,
    extras: Option<Extras>,
    header_for: Option<Page>,
}

#[derive(Clone, PartialEq, Eq)]
enum Screen {
    Connecting,
    Failed(groves_model::diagnosis::Diagnosis),
    FirstRun,
    All(Vec<GroveId>, String),
    Detail(GroveId, u64),
    Apps(String),
    Images(String),
}

#[derive(Clone, PartialEq, Eq)]
struct SidebarRow {
    id: GroveId,
    name: String,
    monogram: char,
    tile: Tile,
    dot_tone: alder_view::Tone,
}

#[derive(Clone, PartialEq, Eq)]
struct SidebarState {
    rows: Vec<SidebarRow>,
    library: (usize, usize),
    selected: Page,
}

#[derive(Clone, PartialEq, Eq)]
struct StorageState {
    total: String,
    count: String,
    free: String,
    segments: Vec<(Tile, u16)>,
}

fn label(text: &str, classes: &[&str]) -> gtk::Label {
    let l = gtk::Label::builder().label(text).xalign(0.0).build();
    for c in classes {
        l.add_css_class(c);
    }
    l
}

fn tile_dye(tile: Tile) -> Dye {
    match tile {
        Tile::Ochre => Dye::Ochre,
        Tile::Fen => Dye::Fen,
        Tile::Slate => Dye::Slate,
        Tile::Clay => Dye::Clay,
        Tile::Moss => Dye::Moss,
        Tile::Heather => Dye::Heather,
    }
}

/// The kit's monogram in a grove's dye.
pub(crate) fn tile_widget(ch: char, tile: Tile, size: &str) -> gtk::Widget {
    let dye = tile_dye(tile);
    let letter = Monogram::new(ch).or_else(|_| Monogram::new('?')).ok();
    let size = match size {
        "row" => MonogramSize::Row,
        "large" => MonogramSize::Page,
        _ => MonogramSize::Card,
    };
    match letter {
        Some(m) => alder_ui::widgets::monogram(m, dye, size),
        None => gtk::Label::new(None).upcast(),
    }
}

/// The modifier class of a block's tone (the stats strip's replacement keeps Groves' own look).
fn tone_class(t: Tone) -> &'static str {
    match t {
        Tone::Neutral => "",
        Tone::Ok => "ok",
        Tone::Accent => "accent",
        Tone::Warn => "warn",
        Tone::Danger => "danger",
    }
}

fn view_tone(t: Tone) -> alder_view::Tone {
    match t {
        Tone::Neutral => alder_view::Tone::Neutral,
        Tone::Ok => alder_view::Tone::Ok,
        Tone::Accent => alder_view::Tone::Accent,
        Tone::Warn => alder_view::Tone::Warn,
        Tone::Danger => alder_view::Tone::Danger,
    }
}

/// The kit's status pill.
fn pill_widget(p: &Pill) -> gtk::Widget {
    alder_ui::widgets::status_pill(view_tone(p.tone), &Text::new(p.word))
}

fn dot_tone(state: &State) -> alder_view::Tone {
    match state {
        State::Running => alder_view::Tone::Ok,
        State::Creating | State::Updating(_) => alder_view::Tone::Accent,
        State::Error(..) => alder_view::Tone::Danger,
        State::ImageMissing => alder_view::Tone::Warn,
        State::Stopped | State::Deleting => alder_view::Tone::Neutral,
    }
}

// ---- stat cells and blocks -------------------------------------------------

struct StatCell {
    root: gtk::Box,
    value: gtk::Label,
    sub: gtk::Label,
    spark: Option<Spark>,
    bar: Option<Bar>,
}

fn card_stat_cell(s: &Stat, dye_class: &str, with_spark: bool, with_bar: bool) -> StatCell {
    let root = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .hexpand(true)
        .spacing(4)
        .build();
    root.add_css_class("groves-stat");
    root.append(&label(s.label, &["groves-stat-label"]));
    let value = label(&s.value, &["groves-stat-value"]);
    root.append(&value);
    let spark = if with_spark {
        let sp = Spark::card();
        sp.area.add_css_class(dye_class);
        sp.area.set_margin_top(2);
        root.append(&sp.area);
        Some(sp)
    } else {
        None
    };
    let bar = if with_bar {
        let b = Bar::compact();
        b.area.add_css_class(dye_class);
        b.area.set_margin_top(4);
        b.area.set_margin_bottom(2);
        root.append(&b.area);
        Some(b)
    } else {
        None
    };
    let sub = label(&s.sub, &["groves-stat-sub"]);
    sub.set_vexpand(true);
    sub.set_valign(gtk::Align::End);
    root.append(&sub);
    let cell = StatCell {
        root,
        value,
        sub,
        spark,
        bar,
    };
    cell.set(s);
    cell
}

impl StatCell {
    fn set(&self, s: &Stat) {
        self.value.set_label(&s.value);
        self.sub.set_label(&s.sub);
        if s.tone == Tone::Warn {
            self.value.add_css_class("warn");
        } else {
            self.value.remove_css_class("warn");
        }
        if s.tone == Tone::Ok {
            self.value.add_css_class("ok");
        } else {
            self.value.remove_css_class("ok");
        }
        if s.value == "—" {
            self.value.add_css_class("muted");
        } else {
            self.value.remove_css_class("muted");
        }
    }
}

struct BlockParts {
    root: gtk::Box,
    title: gtk::Label,
    detail: gtk::Label,
}

fn block_widget(b: &Block) -> BlockParts {
    let root = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(3)
        .hexpand(true)
        .valign(gtk::Align::Center)
        .build();
    root.add_css_class("groves-block");
    let class = tone_class(b.tone);
    if !class.is_empty() {
        root.add_css_class(class);
    }
    let title = label(&b.title, &["groves-block-title"]);
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let detail = label(&b.detail, &["groves-block-detail"]);
    detail.set_ellipsize(gtk::pango::EllipsizeMode::End);
    // A line of puller output can hold a line break; keep the block one line high.
    detail.set_single_line_mode(true);
    root.append(&title);
    root.append(&detail);
    if b.busy {
        let bar = gtk::ProgressBar::new();
        root.append(&bar);
        let weak = bar.downgrade();
        glib::timeout_add_local(std::time::Duration::from_millis(120), move || {
            match weak.upgrade() {
                Some(bar) if bar.is_mapped() || bar.root().is_some() => {
                    bar.pulse();
                    glib::ControlFlow::Continue
                }
                _ => glib::ControlFlow::Break,
            }
        });
    }
    BlockParts {
        root,
        title,
        detail,
    }
}

// ---- the card --------------------------------------------------------------

enum MiddleParts {
    Stats(Vec<StatCell>),
    Block(BlockParts),
}

/// Live telemetry snapshots fed into a card's inline sparkline and memory bar.
struct CardTelemetry {
    cpu_points: Vec<f64>,
    mem_share: Option<f64>,
}

fn card_telemetry(g: &Grove, host_mem: Option<u64>) -> CardTelemetry {
    let running = matches!(g.state, State::Running);
    let cpu_points = if running {
        groves_model::stats::scaled(&g.cpu_series.values(), 100)
    } else {
        Vec::new()
    };
    let mem_share = if running {
        g.memory.and_then(|m| {
            let denom = match m.limit {
                MemoryLimit::Bytes(n) if n > 0 => Some(n),
                MemoryLimit::Unlimited | MemoryLimit::Unknown => {
                    // When unlimited, show usage against host RAM (or 16 GiB fallback in fixtures).
                    host_mem.filter(|n| *n > 0).or(Some(16 * (1u64 << 30)))
                }
                MemoryLimit::Bytes(_) => None,
            }?;
            Some((m.used as f64 / denom as f64).clamp(0.02, 1.0))
        })
    } else {
        None
    };
    CardTelemetry {
        cpu_points,
        mem_share,
    }
}

/// A card, rebuilt only when its structure changes; otherwise its texts,
/// focus rail and telemetry visuals are updated in place, so focus and hover
/// survive live stats and focus transitions.
pub struct CardWidget {
    pub root: gtk::Box,
    shape: Option<Shape>,
    middle: Option<MiddleParts>,
    dye_class: Option<String>,
    focused_tag: Option<gtk::Widget>,
    open_terminal: Option<gtk::Button>,
}

#[derive(Clone, PartialEq, Eq)]
struct Shape {
    name: String,
    title: String,
    image: String,
    tile: Tile,
    pill: &'static str,
    is_default: bool,
    kind: u8,
    actions: groves_kernel::Actions,
    update_count: Option<u32>,
    block_busy: bool,
    block_tone: &'static str,
}

fn shape_of(v: &CardView) -> Shape {
    let (kind, busy, tone) = match &v.middle {
        Middle::Stats(_) => (0, false, ""),
        Middle::Block(b) => (1, b.busy, tone_class(b.tone)),
    };
    Shape {
        name: v.name.clone(),
        title: v.title.clone(),
        image: v.image_short.clone(),
        tile: v.tile,
        pill: v.pill.word,
        is_default: v.is_default,
        kind,
        actions: v.actions,
        update_count: v.update_count,
        block_busy: busy,
        block_tone: tone,
    }
}

fn icon_button(icon: &str, text: &str, classes: &[&str]) -> gtk::Button {
    let content = gtk::Box::builder()
        .spacing(6)
        .halign(gtk::Align::Center)
        .build();
    let glyph = gtk::Image::from_icon_name(icon);
    glyph.set_pixel_size(14);
    content.append(&glyph);
    content.append(&gtk::Label::new(Some(text)));
    let b = gtk::Button::builder()
        .child(&content)
        .valign(gtk::Align::Center)
        .build();
    b.update_property(&[gtk::accessible::Property::Label(text)]);
    b.add_css_class("flat");
    b.add_css_class("alder-btn");
    for c in classes {
        b.add_css_class(c);
    }
    b
}

/// The More menu: a popover of flat buttons that each send one message.
fn more_menu(v: &CardView, id: &GroveId, tx: &Sender<Msg>) -> gtk::MenuButton {
    type Make = Box<dyn Fn() -> Msg>;
    let pop = gtk::Popover::new();
    let col = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(2)
        .build();
    let a = v.actions;
    let mut items: Vec<(String, bool, Make)> = Vec::new();
    let mut push =
        |text: &str, enabled: bool, make: Make| items.push((text.to_owned(), enabled, make));
    let i = id.clone();
    push(
        "Update packages",
        a.update,
        Box::new(move || Msg::Update(i.clone())),
    );
    let i = id.clone();
    if a.stop {
        push("Stop", true, Box::new(move || Msg::Stop(i.clone())));
    } else {
        push("Start", a.start, Box::new(move || Msg::Start(i.clone())));
    }
    let i = id.clone();
    push(
        if v.is_default {
            "Stop using for new tabs"
        } else {
            "Make default for new tabs"
        },
        true,
        Box::new(move || Msg::MakeDefault(i.clone())),
    );
    let i = id.clone();
    push(
        "Export an app…",
        a.open_terminal,
        Box::new(move || Msg::AskExport(i.clone())),
    );
    let i = id.clone();
    push(
        "Open home in Files",
        true,
        Box::new(move || Msg::OpenHome(i.clone())),
    );
    let i = id.clone();
    push(
        "Reset…",
        a.reset,
        Box::new(move || Msg::AskReset(i.clone())),
    );
    let i = id.clone();
    push(
        "Delete…",
        a.delete,
        Box::new(move || Msg::AskDelete(i.clone())),
    );
    let total = items.len();
    for (n, (text, enabled, make)) in items.into_iter().enumerate() {
        if n.checked_add(2) == Some(total) {
            col.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        }
        let b = gtk::Button::builder()
            .label(&text)
            .halign(gtk::Align::Fill)
            .sensitive(enabled)
            .build();
        b.add_css_class("flat");
        if let Some(l) = b.child().and_then(|c| c.downcast::<gtk::Label>().ok()) {
            l.set_xalign(0.0);
        }
        let tx = tx.clone();
        let p = pop.clone();
        b.connect_clicked(move |_| {
            p.popdown();
            tx.emit(make());
        });
        col.append(&b);
    }
    pop.set_child(Some(&col));
    let mb = gtk::MenuButton::builder()
        .icon_name("ellipsis-symbolic")
        .popover(&pop)
        .valign(gtk::Align::Center)
        .build();
    mb.add_css_class("flat");
    mb.add_css_class("groves-more");
    mb.update_property(&[gtk::accessible::Property::Label("More")]);
    mb.set_tooltip_text(Some("More"));
    mb
}

fn emit_on(button: &gtk::Button, tx: &Sender<Msg>, make: impl Fn() -> Msg + 'static) {
    let tx = tx.clone();
    button.connect_clicked(move |_| tx.emit(make()));
}

fn action_row(
    v: &CardView,
    id: &GroveId,
    tx: &Sender<Msg>,
    detail: bool,
) -> (adw::WrapBox, Option<gtk::Button>) {
    let row = adw::WrapBox::builder()
        .child_spacing(8)
        .line_spacing(8)
        .valign(gtk::Align::Center)
        .build();
    if !detail {
        // A preferred line length, not a minimum: FlowBox can shrink back to
        // one column and WrapBox can break between actions on smaller screens.
        row.set_natural_line_length(488 - 2 * CARD_INSET);
    }
    let a = v.actions;
    let mut open_terminal_btn = None;
    if a.recreate {
        let b = icon_button("refresh-cw-symbolic", "Recreate", &["primary"]);
        let i = id.clone();
        emit_on(&b, tx, move || Msg::Recreate(i.clone()));
        row.append(&b);
        let h = icon_button("folder-open-symbolic", "Open home", &[]);
        let i = id.clone();
        emit_on(&h, tx, move || Msg::OpenHome(i.clone()));
        row.append(&h);
    } else {
        let t = icon_button(
            "square-terminal-symbolic",
            "Open terminal",
            &["open-terminal"],
        );
        t.set_sensitive(a.open_terminal);
        let i = id.clone();
        emit_on(&t, tx, move || Msg::OpenTerminal(i.clone()));
        if detail {
            t.add_css_class("primary");
        }
        row.append(&t);
        open_terminal_btn = Some(t);
        let c = icon_button("code-symbolic", "Open VS Code", &[]);
        c.set_sensitive(a.open_code);
        let i = id.clone();
        emit_on(&c, tx, move || Msg::OpenCode(i.clone()));
        row.append(&c);
    }
    // Wrap the trailing actions together rather than orphaning More on a line.
    let extra = adw::WrapBox::builder()
        .child_spacing(8)
        .line_spacing(8)
        .build();
    if let Some(n) = v.update_count {
        let ub = icon_button(
            "refresh-cw-symbolic",
            &format!("Update {n}"),
            &["groves-update-btn"],
        );
        let i = id.clone();
        emit_on(&ub, tx, move || Msg::Update(i.clone()));
        extra.append(&ub);
    }
    if a.cancel {
        let b = icon_button("x-symbolic", "Cancel", &[]);
        let i = id.clone();
        emit_on(&b, tx, move || Msg::Cancel(i.clone()));
        extra.append(&b);
    }
    if a.show_log {
        let b = icon_button("scroll-text-symbolic", "Show log", &[]);
        let i = id.clone();
        emit_on(&b, tx, move || Msg::ShowLog(i.clone()));
        extra.append(&b);
    }
    if a.try_again {
        let b = icon_button("refresh-cw-symbolic", "Try again", &[]);
        let i = id.clone();
        emit_on(&b, tx, move || Msg::TryAgain(i.clone()));
        extra.append(&b);
        let d = icon_button("x-symbolic", "Dismiss", &[]);
        let i = id.clone();
        emit_on(&d, tx, move || Msg::Dismiss(i.clone()));
        extra.append(&d);
    }
    if detail {
        if a.stop {
            let b = icon_button("circle-stop-symbolic", "Stop", &[]);
            let i = id.clone();
            emit_on(&b, tx, move || Msg::Stop(i.clone()));
            extra.append(&b);
        } else if a.start {
            let b = icon_button("play-symbolic", "Start", &[]);
            let i = id.clone();
            emit_on(&b, tx, move || Msg::Start(i.clone()));
            extra.append(&b);
        }
    } else {
        if !(a.cancel && !a.delete) {
            extra.append(&more_menu(v, id, tx));
        }
        extra.set_hexpand(true);
        extra.set_halign(gtk::Align::End);
    }
    if extra.first_child().is_some() {
        row.append(&extra);
    }
    (row, open_terminal_btn)
}

pub(crate) const CARD_INSET: i32 = 18;
const MIDDLE_HEIGHT: i32 = 82;

/// The complete reading remains available without making the card's width
/// or the position of the dividers depend on live text.
fn fit_reading(text: &gtk::Label) {
    text.set_ellipsize(gtk::pango::EllipsizeMode::End);
    text.set_max_width_chars(1);
    text.bind_property("label", text, "tooltip-text")
        .sync_create()
        .build();
}

fn stats_strip(stats: &[Stat; 4], tile: Tile) -> (gtk::Grid, Vec<StatCell>) {
    // Borderless hairline-separated tabular telemetry: Disk, CPU (with sparkline),
    // Memory (with inline bar), Updates. Thirteen equal tracks keep dividers stable.
    let strip = gtk::Grid::builder()
        .column_homogeneous(true)
        .vexpand(false)
        .height_request(MIDDLE_HEIGHT)
        .build();
    strip.add_css_class("groves-stats");
    let dye_class = format!("groves-dye-{}", tile.token());
    let mut cells = Vec::new();
    for (idx, (s, (start, span))) in stats
        .iter()
        .zip([(0, 3), (3, 3), (6, 3), (9, 4)])
        .enumerate()
    {
        let cell = card_stat_cell(s, &dye_class, idx == 1, idx == 2);
        cell.root.set_vexpand(true);
        fit_reading(&cell.value);
        fit_reading(&cell.sub);
        strip.attach(&cell.root, start, 0, span, 1);
        cells.push(cell);
    }
    (strip, cells)
}

fn short_label(text: &str, classes: &[&str]) -> gtk::Label {
    let l = label(text, classes);
    l.set_ellipsize(gtk::pango::EllipsizeMode::End);
    l.set_tooltip_text(Some(text));
    l
}

impl CardWidget {
    fn new() -> Self {
        let root = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(16)
            .build();
        root.add_css_class("alder-card");
        root.add_css_class("groves-card");
        // Clip the 2px top dye accent rule and 3px left copper selection rail to card radius.
        root.set_overflow(gtk::Overflow::Hidden);
        Self {
            root,
            shape: None,
            middle: None,
            dye_class: None,
            focused_tag: None,
            open_terminal: None,
        }
    }

    fn set_focused(&self, focused: bool, is_default: bool) {
        if focused {
            self.root.add_css_class("focused");
        } else {
            self.root.remove_css_class("focused");
        }
        if let Some(tag) = &self.focused_tag {
            tag.set_visible(focused && !is_default);
        }
        if let Some(btn) = &self.open_terminal {
            if focused && btn.is_sensitive() {
                btn.add_css_class("primary");
            } else {
                btn.remove_css_class("primary");
            }
        }
    }

    fn apply_telemetry(&self, telemetry: &CardTelemetry) {
        if let Some(MiddleParts::Stats(cells)) = &self.middle {
            if let Some(cpu_cell) = cells.get(1)
                && let Some(spark) = &cpu_cell.spark
            {
                spark.set(telemetry.cpu_points.clone());
            }
            if let Some(mem_cell) = cells.get(2)
                && let Some(bar) = &mem_cell.bar
            {
                bar.set(telemetry.mem_share);
            }
        }
    }

    fn apply(
        &mut self,
        v: &CardView,
        id: &GroveId,
        focused: bool,
        telemetry: &CardTelemetry,
        tx: &Sender<Msg>,
    ) {
        let shape = shape_of(v);
        if self.shape.as_ref() != Some(&shape) {
            self.rebuild(v, id, tx);
            self.shape = Some(shape);
        } else {
            match (&self.middle, &v.middle) {
                (Some(MiddleParts::Stats(cells)), Middle::Stats(stats)) => {
                    for (c, s) in cells.iter().zip(stats.iter()) {
                        c.set(s);
                    }
                }
                (Some(MiddleParts::Block(b)), Middle::Block(nb)) => {
                    b.title.set_label(&nb.title);
                    b.detail.set_label(&nb.detail);
                }
                _ => {}
            }
        }
        self.apply_telemetry(telemetry);
        self.set_focused(focused, v.is_default);
    }

    fn rebuild(&mut self, v: &CardView, id: &GroveId, tx: &Sender<Msg>) {
        while let Some(child) = self.root.first_child() {
            self.root.remove(&child);
        }
        let next_dye = format!("dye-{}", v.tile.token());
        if self.dye_class.as_deref() != Some(next_dye.as_str()) {
            if let Some(old) = self.dye_class.take() {
                self.root.remove_css_class(&old);
            }
            self.root.add_css_class(&next_dye);
            self.dye_class = Some(next_dye);
        }
        if matches!(v.pill.tone, Tone::Neutral) && v.pill.word == "Deleting" {
            self.root.add_css_class("dimmed");
        } else {
            self.root.remove_css_class("dimmed");
        }
        let head = gtk::Box::builder().spacing(12).build();
        head.append(&tile_widget(v.monogram, v.tile, ""));
        let names = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .hexpand(true)
            .valign(gtk::Align::Center)
            .build();
        let name_row = gtk::Box::builder().spacing(8).build();
        let name = short_label(&v.name, &["groves-card-name"]);
        name.set_max_width_chars(16);
        name_row.append(&name);
        if v.is_default {
            let chip = IconName::new("star")
                .map(|icon| Chip::Tag {
                    icon: Some(icon),
                    text: Text::new("Default"),
                })
                .unwrap_or(Chip::Tag {
                    icon: None,
                    text: Text::new("Default"),
                });
            let chip = alder_ui::widgets::chip(&chip);
            name_row.append(&chip);
        }
        let focused_chip = alder_ui::widgets::chip(&Chip::Tag {
            icon: None,
            text: Text::new("Focused"),
        });
        focused_chip.set_visible(false);
        name_row.append(&focused_chip);
        self.focused_tag = Some(focused_chip);
        names.append(&name_row);
        let sub = gtk::Box::builder().spacing(6).build();
        let distribution = short_label(&v.title, &["groves-card-sub"]);
        distribution.set_max_width_chars(18);
        sub.append(&distribution);
        sub.append(&label("·", &["groves-faint"]));
        let img = short_label(&v.image_short, &["groves-card-sub", "mono", "groves-mono"]);
        img.set_hexpand(true);
        img.set_max_width_chars(16);
        sub.append(&img);
        names.append(&sub);
        head.append(&names);
        head.append(&pill_widget(&v.pill));
        self.root.append(&head);
        match &v.middle {
            Middle::Stats(stats) => {
                let (strip, cells) = stats_strip(stats, v.tile);
                self.root.append(&strip);
                self.middle = Some(MiddleParts::Stats(cells));
            }
            Middle::Block(b) => {
                let parts = block_widget(b);
                parts.root.set_height_request(MIDDLE_HEIGHT);
                fit_reading(&parts.title);
                fit_reading(&parts.detail);
                self.root.append(&parts.root);
                self.middle = Some(MiddleParts::Block(parts));
            }
        }
        let (actions, open_terminal) = action_row(v, id, tx, false);
        self.open_terminal = open_terminal;
        self.root.append(&actions);
    }
}

// ---- the frame -------------------------------------------------------------

fn hint_pair(key: &str, text: &str) -> gtk::Box {
    let pair = gtk::Box::builder()
        .spacing(6)
        .valign(gtk::Align::Center)
        .build();
    if let Ok(cap) = Keycap::new(key) {
        pair.append(&alder_ui::widgets::keycap(&cap));
    }
    pair.append(&label(text, &["groves-hint-label"]));
    pair
}

pub fn build(window: &adw::ApplicationWindow, tx: &Sender<Msg>) -> Ui {
    // Sidebar.
    let sidebar_bin = adw::Bin::builder().vexpand(true).build();
    let storage_title = label("Grove storage", &["groves-storage-title"]);
    storage_title.set_hexpand(true);
    let storage_total = label("", &["groves-storage-total"]);
    let storage_top = gtk::Box::builder().spacing(8).build();
    storage_top.append(&storage_title);
    storage_top.append(&storage_total);
    let storage_ribbon_bin = adw::Bin::builder().hexpand(true).build();
    let storage_count = label("", &["groves-storage-legend"]);
    storage_count.set_hexpand(true);
    let storage_free = label("", &["groves-storage-legend"]);
    let storage_legend = gtk::Box::builder().spacing(8).build();
    storage_legend.append(&storage_count);
    storage_legend.append(&storage_free);
    let storage = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .build();
    storage.add_css_class("groves-storage");
    storage.append(&storage_top);
    storage.append(&storage_ribbon_bin);
    storage.append(&storage_legend);

    let sidebar_scroll = gtk::ScrolledWindow::builder()
        .child(&sidebar_bin)
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build();
    let sidebar_body = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .build();
    sidebar_body.append(&sidebar_scroll);
    sidebar_body.append(&storage);
    let side_header = adw::HeaderBar::builder().show_title(false).build();
    side_header.add_css_class("groves-header");
    let brand = gtk::Box::builder().spacing(8).margin_start(10).build();
    let mark = gtk::Image::from_icon_name(APP_ICON);
    mark.add_css_class("groves-mark");
    brand.append(&mark);
    brand.append(&label("Groves", &["heading"]));
    side_header.pack_start(&brand);
    let side_view = adw::ToolbarView::new();
    side_view.add_top_bar(&side_header);
    side_view.set_content(Some(&sidebar_body));
    let side_page = adw::NavigationPage::builder()
        .title("Groves")
        .child(&side_view)
        .build();
    side_page.add_css_class("groves-sidebar");

    // Content.
    let title = label("All groves", &["groves-title"]);
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let header_sub = label("", &["groves-header-sub"]);
    header_sub.set_ellipsize(gtk::pango::EllipsizeMode::End);
    header_sub.set_valign(gtk::Align::Center);
    // The parent and its arrow share one Back action. The kit's path field
    // would also make the current grove a button.
    let back_content = gtk::Box::default();
    let arrow = gtk::Image::from_icon_name("chevron-left-symbolic");
    arrow.add_css_class("groves-back-arrow");
    back_content.append(&arrow);
    let parent_crumb = gtk::Box::builder().spacing(6).build();
    let parent = label("All groves", &["groves-parent"]);
    let separator = gtk::Image::from_icon_name("chevron-right-symbolic");
    separator.add_css_class("groves-separator");
    parent_crumb.append(&parent);
    parent_crumb.append(&separator);
    back_content.append(&parent_crumb);
    let back = gtk::Button::builder()
        .child(&back_content)
        .tooltip_text("All groves")
        .valign(gtk::Align::Center)
        .visible(false)
        .build();
    back.add_css_class("flat");
    back.add_css_class("alder-tool");
    back.update_property(&[gtk::accessible::Property::Label("All groves")]);
    {
        let tx = tx.clone();
        back.connect_clicked(move |_| tx.emit(Msg::Show(Page::All)));
    }
    let header = adw::HeaderBar::builder().show_title(false).build();
    header.add_css_class("flat");
    header.add_css_class("groves-header");
    let title_box = gtk::Box::builder().spacing(6).margin_start(6).build();
    title_box.append(&back);
    title_box.append(&title);
    title_box.append(&header_sub);
    header.pack_start(&title_box);
    let header_actions = gtk::Box::builder().spacing(8).build();
    let search_toggle = gtk::ToggleButton::builder()
        .icon_name("search-symbolic")
        .tooltip_text("Search (Ctrl+F)")
        .build();
    search_toggle.add_css_class("alder-tool");
    search_toggle.set_valign(gtk::Align::Center);
    let update_all = icon_button("refresh-cw-symbolic", "Update all", &[]);
    {
        let tx = tx.clone();
        update_all.connect_clicked(move |_| tx.emit(Msg::UpdateAll));
    }
    let new_btn = icon_button("plus-symbolic", "New grove", &[]);
    {
        let tx = tx.clone();
        new_btn.connect_clicked(move |_| {
            tx.emit(Msg::NewGrove(crate::ui::dialogs::NewGrovePrefill::default()))
        });
    }
    header_actions.append(&search_toggle);
    header_actions.append(&update_all);
    header_actions.append(&new_btn);
    header.pack_end(&header_actions);

    let search_entry = gtk::SearchEntry::builder()
        .placeholder_text("Search groves")
        .hexpand(true)
        .build();
    let search_bar = gtk::SearchBar::builder().child(&search_entry).build();
    search_bar.connect_entry(&search_entry);
    search_toggle
        .bind_property("active", &search_bar, "search-mode-enabled")
        .bidirectional()
        .sync_create()
        .build();
    {
        let tx = tx.clone();
        search_entry.connect_search_changed(move |e| tx.emit(Msg::Search(e.text().to_string())));
    }

    let bin = adw::Bin::builder().vexpand(true).hexpand(true).build();
    let footer_left = label("", &[]);
    footer_left.set_wrap(true);
    footer_left.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    footer_left.set_hexpand(true);
    footer_left.set_valign(gtk::Align::Center);
    let footer_hints = gtk::Box::builder()
        .spacing(14)
        .valign(gtk::Align::Center)
        .build();
    footer_hints.append(&hint_pair("Enter", "Open terminal"));
    footer_hints.append(&hint_pair("Ctrl+N", "New grove"));
    footer_hints.append(&hint_pair("Ctrl+U", "Update all"));
    let footer = gtk::Box::builder().spacing(12).build();
    footer.add_css_class("groves-footer");
    footer.append(&footer_left);
    footer.append(&footer_hints);

    let content_body = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .build();
    content_body.append(&search_bar);
    content_body.append(&bin);
    content_body.append(&footer);
    let content_view = adw::ToolbarView::new();
    content_view.add_top_bar(&header);
    content_view.set_content(Some(&content_body));
    let content_page = adw::NavigationPage::builder()
        .title("Groves")
        .child(&content_view)
        .build();

    let sidebar_width = alder_tokens::Tokens::load()
        .ok()
        .and_then(|t| t.app("sidebar-width"))
        .map_or(224.0, f64::from);
    let split = adw::NavigationSplitView::builder()
        .sidebar(&side_page)
        .content(&content_page)
        .sidebar_width_unit(adw::LengthUnit::Px)
        .min_sidebar_width(sidebar_width)
        .max_sidebar_width(sidebar_width)
        .build();
    // Drop the parent text before the sidebar folds. With the split view's
    // own Back arrow visible, distinguish All groves by its sidebar icon.
    let compact = |width, collapse_sidebar| {
        let point = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            width,
            adw::LengthUnit::Sp,
        ));
        point.add_setter(&parent, "visible", Some(&false.to_value()));
        point.add_setter(&separator, "visible", Some(&false.to_value()));
        point.add_setter(&header_sub, "visible", Some(&false.to_value()));
        if collapse_sidebar {
            point.add_setter(&split, "collapsed", Some(&true.to_value()));
            let grid = "layout-grid-symbolic";
            point.add_setter(&arrow, "icon-name", Some(&grid.to_value()));
            point.add_setter(&footer_hints, "visible", Some(&false.to_value()));
        }
        point
    };
    window.set_size_request(420, 360);
    window.add_breakpoint(compact(880.0, false));
    window.add_breakpoint(compact(800.0, true));
    let narrow = compact(600.0, true);
    narrow.add_setter(&title_box, "margin-start", Some(&0.to_value()));
    for container in [&title_box, &content_body] {
        narrow.add_setter(
            container,
            "css-classes",
            Some(&["groves-narrow"].as_slice().to_value()),
        );
    }
    for button in [update_all, new_btn] {
        if let Some(text) = button
            .child()
            .and_then(|b| b.last_child())
            .and_downcast::<gtk::Label>()
        {
            button.set_tooltip_text(Some(&text.text()));
            narrow.add_setter(&text, "visible", Some(&false.to_value()));
            narrow.add_setter(
                &button,
                "css-classes",
                Some(&["flat", "alder-tool"].as_slice().to_value()),
            );
        }
    }
    window.add_breakpoint(narrow);
    // A toast is the kit's, in a slot over the bottom of the window.
    let toast_slot = gtk::Box::builder()
        .halign(gtk::Align::Center)
        .valign(gtk::Align::End)
        .margin_bottom(24)
        .build();
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&split));
    overlay.add_overlay(&toast_slot);
    window.set_content(Some(&overlay));
    let toasts = toast_slot;

    // Keyboard: Ctrl+N new grove, Ctrl+U update all, Ctrl+E export, Ctrl+F search.
    let keys = gtk::ShortcutController::new();
    keys.set_scope(gtk::ShortcutScope::Global);
    let add = |keys: &gtk::ShortcutController, trigger: &str, msg: fn() -> Msg, tx: Sender<Msg>| {
        if let Some(t) = gtk::ShortcutTrigger::parse_string(trigger) {
            let action = gtk::CallbackAction::new(move |_, _| {
                tx.emit(msg());
                glib::Propagation::Stop
            });
            keys.add_shortcut(gtk::Shortcut::new(Some(t), Some(action)));
        }
    };
    add(
        &keys,
        "<Control>n",
        || Msg::NewGrove(crate::ui::dialogs::NewGrovePrefill::default()),
        tx.clone(),
    );
    add(&keys, "<Control>u", || Msg::UpdateAll, tx.clone());
    add(&keys, "<Control>e", || Msg::AskExportHere, tx.clone());
    {
        let toggle = search_toggle.clone();
        if let Some(t) = gtk::ShortcutTrigger::parse_string("<Control>f") {
            let action = gtk::CallbackAction::new(move |_, _| {
                toggle.set_active(!toggle.is_active());
                glib::Propagation::Stop
            });
            keys.add_shortcut(gtk::Shortcut::new(Some(t), Some(action)));
        }
    }
    window.add_controller(keys);
    Ui {
        toasts,
        sidebar_bin,
        storage_total,
        storage_ribbon_bin,
        storage_count,
        storage_free,
        title,
        header_sub,
        header_actions,
        back,
        parent_crumb,
        bin,
        footer_left,
        footer_hints,
        split,
    }
}

// ---- rendering -------------------------------------------------------------

/// A status page button: label, message, primary.
type Button = (&'static str, fn() -> Msg, bool);

fn status_page(
    icon: &str,
    title: &str,
    text: &str,
    buttons: &[Button],
    tx: &Sender<Msg>,
) -> gtk::Widget {
    let actions = buttons
        .iter()
        .enumerate()
        .filter_map(|(n, (words, _, primary))| {
            let mut a = Action::new(
                ActionId::new(format!("button-{n}")).ok()?,
                Text::new(*words),
                ViewLabel::new(*words).ok()?,
            );
            if *primary {
                a.emphasis = alder_view::Emphasis::Primary;
            }
            Some(a)
        })
        .collect();
    let makers: Vec<fn() -> Msg> = buttons.iter().map(|(_, make, _)| *make).collect();
    let tx = tx.clone();
    empty(icon, title, text, actions, move |id| {
        let n = id
            .as_str()
            .strip_prefix("button-")
            .and_then(|n| n.parse::<usize>().ok());
        if let Some(make) = n.and_then(|n| makers.get(n)) {
            tx.emit(make());
        }
    })
}

/// The kit's empty state: a ring with an icon, a headline, an explanation and the next actions.
fn empty(
    icon: &str,
    title: &str,
    text: &str,
    actions: Vec<Action>,
    on_action: impl Fn(&ActionId) + 'static,
) -> gtk::Widget {
    // The kit adds `-symbolic` itself.
    let Ok(icon) = IconName::new(icon.trim_end_matches("-symbolic")) else {
        return gtk::Label::new(Some(title)).upcast();
    };
    let view = EmptyState {
        icon,
        title: Text::new(title),
        body: (!text.is_empty()).then(|| Text::new(text)),
        actions,
    };
    alder_ui::widgets::empty_state(&view, on_action)
}

fn first_run(tx: &Sender<Msg>) -> gtk::Widget {
    let col = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .margin_start(16)
        .margin_end(16)
        .margin_top(16)
        .margin_bottom(42)
        .build();
    let mark = gtk::Image::from_icon_name(APP_ICON);
    mark.set_pixel_size(84);
    mark.add_css_class("groves-hero-mark");
    col.append(&mark);
    let centered = |text, class| {
        let l = label(text, &[class]);
        l.set_wrap(true);
        l.set_justify(gtk::Justification::Center);
        l.set_halign(gtk::Align::Center);
        l
    };
    col.append(&centered("Create your first grove", "groves-hero"));
    let sentence = centered(
        "A grove is its own Linux, such as Ubuntu, Fedora or Arch, with its own packages and tools.",
        "groves-intro",
    );
    col.append(
        &adw::Clamp::builder()
            .child(&sentence)
            .maximum_size(350)
            .tightening_threshold(350)
            .build(),
    );
    let new = icon_button("plus-symbolic", "New grove", &["primary", "groves-create"]);
    new.set_halign(gtk::Align::Center);
    {
        let tx = tx.clone();
        new.connect_clicked(move |_| {
            tx.emit(Msg::NewGrove(crate::ui::dialogs::NewGrovePrefill::default()))
        });
    }
    col.append(&new);
    col.append(&centered("OR START WITH", "groves-start"));
    let row = adw::WrapBox::builder()
        .child_spacing(10)
        .line_spacing(10)
        .line_homogeneous(true)
        .align(0.5)
        .build();
    let widths = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
    for (n, d) in groves_core::curated::CURATED.iter().take(3).enumerate() {
        let (letter, caption) = crate::ui::dialogs::distribution_caption(d);
        let b = gtk::Button::builder()
            .width_request(216)
            .height_request(60)
            .build();
        b.add_css_class("groves-starter");
        b.update_property(&[
            gtk::accessible::Property::Label(d.title),
            gtk::accessible::Property::Description(caption),
        ]);
        widths.add_widget(&b);
        let inner = gtk::Box::builder().spacing(11).build();
        inner.append(&tile_widget(letter, d.tile, ""));
        let t = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(2)
            .valign(gtk::Align::Center)
            .build();
        for (text, class) in [
            (d.title, "groves-distribution-title"),
            (caption, "groves-stat-sub"),
        ] {
            let line = label(text, &[class]);
            line.set_wrap(true);
            t.append(&line);
        }
        inner.append(&t);
        b.set_child(Some(&inner));
        let tx = tx.clone();
        b.connect_clicked(move |_| {
            tx.emit(Msg::NewGrove(
                crate::ui::dialogs::NewGrovePrefill::from_preset(Some(n)),
            ))
        });
        row.append(&b);
    }
    col.append(&row);
    let hint = gtk::Box::builder()
        .spacing(8)
        .halign(gtk::Align::Center)
        .margin_top(26)
        .build();
    hint.add_css_class("groves-hint");
    hint.append(&gtk::Image::from_icon_name("terminal-symbolic"));
    hint.append(&centered(
        "Groves runs on Podman. Boxes you already made with Distrobox show up here too.",
        "groves-muted",
    ));
    col.append(&hint);
    gtk::ScrolledWindow::builder()
        .child(&col)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build()
        .upcast()
}

fn cards_page(
    app: &App,
    rendered: &mut Rendered,
    tx: &Sender<Msg>,
    shown: &[(GroveId, CardView)],
    focused_id: Option<&GroveId>,
) -> gtk::Widget {
    // 2-column editorial grid matching v4 mockups, collapsing to 1 column on narrow widths.
    let flow = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .homogeneous(true)
        .min_children_per_line(1)
        .max_children_per_line(2)
        .column_spacing(22)
        .row_spacing(22)
        .activate_on_single_click(false)
        .valign(gtk::Align::Start)
        .margin_top(24)
        .margin_bottom(24)
        .build();
    flow.add_css_class("groves-grid");
    rendered.cards.clear();
    let host_mem = app.engine().map(|e| e.info.mem_total);
    for (id, view) in shown {
        let mut c = CardWidget::new();
        let telemetry = app.groves.iter().find(|g| &g.def.id == id).map_or(
            CardTelemetry {
                cpu_points: Vec::new(),
                mem_share: None,
            },
            |g| card_telemetry(g, host_mem),
        );
        let is_focused = focused_id == Some(id);
        c.apply(view, id, is_focused, &telemetry, tx);
        let child = gtk::FlowBoxChild::builder()
            .child(&c.root)
            .hexpand(true)
            .halign(gtk::Align::Fill)
            .build();
        child.add_css_class("groves-slot");
        // Keyboard focus moves the Strop copper left rail and single primary CTA.
        let focus_ctrl = gtk::EventControllerFocus::new();
        {
            let tx = tx.clone();
            let i = id.clone();
            focus_ctrl.connect_enter(move |_| tx.emit(Msg::Focus(i.clone())));
        }
        child.add_controller(focus_ctrl);
        // Enter on the focused card runs its primary action, Open terminal.
        let key_tx = tx.clone();
        let open = view.actions.open_terminal;
        let i = id.clone();
        let key = gtk::EventControllerKey::new();
        key.connect_key_pressed(move |_, k, _, _| {
            if open && (k == gtk::gdk::Key::Return || k == gtk::gdk::Key::KP_Enter) {
                key_tx.emit(Msg::OpenTerminal(i.clone()));
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        child.add_controller(key);
        // Single click focuses the card; double click opens the detail view.
        let click_tx = tx.clone();
        let i = id.clone();
        let click = gtk::GestureClick::new();
        click.connect_released(move |g, n, _, _| {
            if n == 2 {
                click_tx.emit(Msg::Show(Page::Detail(i.clone())));
                g.set_state(gtk::EventSequenceState::Claimed);
            } else if n == 1 {
                click_tx.emit(Msg::Focus(i.clone()));
            }
        });
        child.add_controller(click);
        flow.append(&child);
        rendered.cards.push((id.clone(), c));
    }
    let scroll = gtk::ScrolledWindow::builder()
        .child(&flow)
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build();
    scroll.upcast()
}

fn running_since(secs: i64) -> Option<String> {
    let t = glib::DateTime::from_unix_local(secs).ok()?;
    t.format("%H:%M").ok().map(|s| s.to_string())
}

fn detail_label(text: &str, classes: &[&str]) -> gtk::Label {
    let text = label(text, classes);
    text.set_wrap(true);
    text.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    text
}

fn detail_metric(stat: &Stat, spark: Option<&Spark>) -> StatCell {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 2);
    root.add_css_class("groves-stat-card");
    root.append(&label(stat.label, &["groves-stat-label"]));
    let value = detail_label("", &["groves-stat-value"]);
    value.set_hexpand(true);
    let reading = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    reading.append(&value);
    if let Some(line) = spark {
        // Reserve space beside the reading only when a line can be drawn.
        reading.append(&line.area);
    }
    root.append(&reading);
    let sub = detail_label("", &["groves-stat-sub"]);
    sub.set_vexpand(true);
    sub.set_valign(gtk::Align::End);
    root.append(&sub);
    let cell = StatCell {
        root,
        value,
        sub,
        spark: None,
        bar: None,
    };
    cell.set(stat);
    cell
}

fn detail_page(
    app: &App,
    rendered: &mut Rendered,
    tx: &Sender<Msg>,
    id: &GroveId,
    view: &CardView,
) -> gtk::Widget {
    let Some(g) = app.groves.iter().find(|g| &g.def.id == id) else {
        return gtk::Box::new(gtk::Orientation::Vertical, 0).upcast();
    };
    let page = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(18)
        .margin_start(28)
        .margin_end(28)
        .margin_top(18)
        .margin_bottom(24)
        .build();
    page.add_css_class("groves-detail");
    // Keep the mark and identity together when the actions need their own line.
    let head = adw::WrapBox::builder()
        .child_spacing(16)
        .line_spacing(12)
        .wrap_policy(adw::WrapPolicy::Natural)
        .build();
    let identity = gtk::Box::builder().spacing(16).hexpand(true).build();
    identity.append(&tile_widget(view.monogram, view.tile, "large"));
    let names = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .valign(gtk::Align::Center)
        .hexpand(true)
        .spacing(2)
        .build();
    let line = adw::WrapBox::builder()
        .child_spacing(10)
        .line_spacing(4)
        .wrap_policy(adw::WrapPolicy::Natural)
        .build();
    line.append(&detail_label(&view.name, &["groves-detail-name"]));
    line.append(&pill_widget(&view.pill));
    names.append(&line);
    let since = match (&g.state, g.started_at) {
        (State::Running, Some(s)) if s > 0 => running_since(s)
            .map(|t| format!(" · running since {t}"))
            .unwrap_or_default(),
        _ => String::new(),
    };
    names.append(&detail_label(
        &format!("{}{since}", view.title),
        &["groves-muted"],
    ));
    identity.append(&names);
    head.append(&identity);
    let (actions, _) = action_row(view, id, tx, true);
    actions.set_child_spacing(16);
    head.append(&actions);
    page.append(&head);
    // Stat cards: the four of the card, with a bar, lines and limits added.
    let metrics = gtk::Box::builder()
        .spacing(12)
        .homogeneous(true)
        .vexpand(false)
        .build();
    let mut cells = Vec::new();
    let mut extras = None;
    match &view.middle {
        Middle::Stats(stats) => {
            let (cpu_spark, mem_spark) = (Spark::new(), Spark::new());
            let running = matches!(g.state, State::Running);
            let [disk, cpu, memory, updates] = stats.as_ref();
            let disk = detail_metric(disk, None);
            let cpu = detail_metric(cpu, running.then_some(&cpu_spark));
            let memory = detail_metric(memory, running.then_some(&mem_spark));
            let updates = detail_metric(updates, None);
            let ex = Extras {
                cpu: cpu_spark,
                mem: mem_spark,
                bar: Bar::new(),
                cpu_note: cpu.sub.clone(),
                memory_note: memory.sub.clone(),
                disk_note: detail_label("", &["groves-stat-sub"]),
                when_note: detail_label("", &["groves-stat-sub"]),
            };
            disk.sub.set_visible(false);
            disk.root.append(&ex.bar.area);
            disk.root.append(&ex.disk_note);
            updates.root.append(&ex.when_note);
            let host = app.engine();
            let can_change = !g.def.adopted
                && host
                    .as_ref()
                    .is_some_and(|e| groves_model::limits::can_update(e.client.podman_semver()));
            let limit_row = |cell: &StatCell, text: String| {
                let r = gtk::Box::builder()
                    .spacing(8)
                    .valign(gtk::Align::End)
                    .vexpand(true)
                    .build();
                let t = detail_label(&text, &["groves-stat-sub"]);
                t.set_hexpand(true);
                r.append(&t);
                if can_change {
                    let b = gtk::Button::with_label("Change");
                    b.add_css_class("flat");
                    b.add_css_class("groves-link");
                    let tx = tx.clone();
                    let i = id.clone();
                    b.connect_clicked(move |_| tx.emit(Msg::AskLimits(i.clone())));
                    r.append(&b);
                }
                cell.root.append(&r);
            };
            limit_row(
                &cpu,
                cpu_limit(g.def.options.cpu_limit, host.as_ref().map(|e| e.info.cpus)),
            );
            limit_row(
                &memory,
                memory_limit(
                    g.def.options.memory_limit,
                    host.as_ref().map(|e| e.info.mem_total),
                ),
            );
            // Reflow four equal cards into two equal pairs in a narrower pane.
            for (left, right) in [(&disk, &cpu), (&memory, &updates)] {
                let pair = gtk::Box::builder().spacing(12).homogeneous(true).build();
                pair.append(&left.root);
                pair.append(&right.root);
                metrics.append(&pair);
            }
            cells = vec![disk, cpu, memory, updates];
            page.append(&metrics);
            refresh_extras(app, g, &ex);
            extras = Some(ex);
        }
        Middle::Block(_) => {}
    }
    // The block (progress, error) is the same as on the card.
    let mut block_parts = None;
    if let Middle::Block(b) = &view.middle {
        let parts = block_widget(b);
        page.append(&parts.root);
        block_parts = Some(parts);
    }
    // Two columns: upkeep on the left, facts and history on the right.
    let columns = gtk::Box::builder()
        .spacing(16)
        .margin_top(2)
        .homogeneous(true)
        .valign(gtk::Align::Start)
        .build();
    let left = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(20)
        .valign(gtk::Align::Start)
        .build();
    let right = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(20)
        .valign(gtk::Align::Start)
        .build();
    // Details.
    let details = adw::PreferencesGroup::builder().title("DETAILS").build();
    details.add_css_class("groves-properties");
    let keys = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
    let key = |text: &str| {
        let k = label(text, &["groves-muted"]);
        k.set_width_request(84);
        keys.add_widget(&k);
        k
    };
    let property = |k: &str, value: &gtk::Label| {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 14);
        row.add_css_class("groves-property");
        let key = key(k);
        row.append(&key);
        value.set_selectable(true);
        value.set_hexpand(true);
        value.update_relation(&[gtk::accessible::Relation::LabelledBy(&[key.upcast_ref()])]);
        row.append(value);
        adw::PreferencesRow::builder()
            .title(k)
            .child(&row)
            .focusable(false)
            .activatable(false)
            .build()
    };
    let kv = |k: &str, v: &str| property(k, &detail_label(v, &[]));
    details.add(&property(
        "Base image",
        &detail_label(g.def.image.as_str(), &["mono", "groves-mono"]),
    ));
    // Shown with `~`, as people write it.
    let home = app.engine().map_or_else(String::new, |e| {
        let full = groves_core::spec::grove_home(&g.def, &e.host);
        match full.strip_prefix(e.host.home.as_str()) {
            Some(rest) if rest.starts_with('/') => format!("~{rest}"),
            _ => full,
        }
    });
    let home_text = match (home.is_empty(), g.def.options.own_home) {
        (true, true) => "Its own".to_owned(),
        (true, false) => "Shared with this computer".to_owned(),
        (false, true) => format!("{home} · its own"),
        (false, false) => format!("{home} · shared with this computer"),
    };
    details.add(&kv("Home", &home_text));
    details.add(&kv(
        "Projects",
        if g.def.options.own_home && g.def.options.share_projects {
            "~/Projects · shared"
        } else if g.def.options.own_home {
            "not shared"
        } else {
            "~/Projects · in the shared home"
        },
    ));
    if g.def.adopted {
        details.add(&kv(
            "Origin",
            "An existing Distrobox box, adopted as it is and never changed",
        ));
    }
    if let Some(c) = &g.container
        && let Some(date) = c.created.get(..10)
    {
        details.add(&kv("Created", date));
    }
    let tabs = adw::SwitchRow::builder()
        .title("Open new terminal tabs here")
        .active(view.is_default)
        .build();
    {
        let tx = tx.clone();
        let i = id.clone();
        let want = view.is_default;
        tabs.connect_active_notify(move |s| {
            if s.is_active() != want {
                tx.emit(Msg::MakeDefault(i.clone()));
            }
        });
    }
    tabs.add_prefix(&key("New tabs"));
    details.add(&tabs);
    right.append(&details);
    // History.
    if !g.history.is_empty() {
        let history = adw::PreferencesGroup::builder().title("HISTORY").build();
        history.add_css_class("groves-history");
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let offset = glib::DateTime::now_local()
            .map(|t| t.utc_offset().as_seconds() / 1_000_000)
            .unwrap_or(0);
        for (n, e) in g.history.iter().take(6).enumerate() {
            let r = adw::ActionRow::builder().title(e.describe()).build();
            let dot = gtk::Box::builder().valign(gtk::Align::Center).build();
            dot.add_css_class("groves-history-dot");
            if n == 0 {
                dot.add_css_class("latest");
            }
            r.add_prefix(&dot);
            r.add_suffix(&label(
                &groves_model::history::when(now, e.at, offset),
                &["groves-muted"],
            ));
            history.add(&r);
        }
        right.append(&history);
    }
    // Maintenance.
    let maint = adw::PreferencesGroup::builder()
        .title("MAINTENANCE")
        .build();
    let reset = adw::ActionRow::builder()
        .title("Reset to the base image")
        .subtitle(format!(
            "Reinstalls {}. Home and Projects are kept.",
            view.title
        ))
        .build();
    let rb = gtk::Button::builder()
        .label("Reset…")
        .valign(gtk::Align::Center)
        .sensitive(view.actions.reset)
        .build();
    {
        let tx = tx.clone();
        let i = id.clone();
        rb.connect_clicked(move |_| tx.emit(Msg::AskReset(i.clone())));
    }
    rb.add_css_class("alder-btn");
    reset.add_suffix(&rb);
    if !g.def.adopted {
        maint.add(&reset);
    }
    let del = adw::ActionRow::builder()
        .title("Delete this grove")
        .subtitle("Removes its packages and settings. Projects are kept.")
        .build();
    let db = gtk::Button::builder()
        .label("Delete…")
        .valign(gtk::Align::Center)
        .sensitive(view.actions.delete)
        .build();
    db.add_css_class("alder-btn");
    db.add_css_class("destructive-action");
    {
        let tx = tx.clone();
        let i = id.clone();
        db.connect_clicked(move |_| tx.emit(Msg::AskDelete(i.clone())));
    }
    del.add_suffix(&db);
    maint.add(&del);
    left.append(&exported_group(app, g, id, tx));
    left.append(&maint);
    columns.append(&left);
    columns.append(&right);
    page.append(&columns);
    let mut shape_holder = CardWidget::new();
    shape_holder.shape = Some(shape_of(view));
    shape_holder.middle = match (cells.is_empty(), block_parts) {
        (false, _) => Some(MiddleParts::Stats(cells)),
        (true, Some(b)) => Some(MiddleParts::Block(b)),
        _ => None,
    };
    rendered.detail = Some((id.clone(), shape_holder));
    rendered.extras = extras;
    let scroll = gtk::ScrolledWindow::builder()
        .child(&page)
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build();
    // The breakpoint follows the pane, not the window (the sidebar may collapse).
    let pane = adw::BreakpointBin::builder()
        .width_request(360)
        .height_request(200)
        .child(&scroll)
        .build();
    let narrow = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
        adw::BreakpointConditionLengthType::MaxWidth,
        920.0,
        adw::LengthUnit::Sp,
    ));
    narrow.add_setter(
        &columns,
        "orientation",
        Some(&gtk::Orientation::Vertical.to_value()),
    );
    narrow.add_setter(&columns, "homogeneous", Some(&false.to_value()));
    narrow.add_setter(
        &metrics,
        "orientation",
        Some(&gtk::Orientation::Vertical.to_value()),
    );
    pane.add_breakpoint(narrow);
    pane.upcast()
}

/// What the detail view draws that is not a text: refreshed in place.
struct Extras {
    cpu: Spark,
    mem: Spark,
    bar: Bar,
    cpu_note: gtk::Label,
    memory_note: gtk::Label,
    disk_note: gtk::Label,
    when_note: gtk::Label,
}

fn refresh_extras(app: &App, g: &Grove, ex: &Extras) {
    // CPU samples are tenths of a percent; the line is scaled to at least 10 % so idle stays low.
    ex.cpu
        .set(groves_model::stats::scaled(&g.cpu_series.values(), 100));
    ex.mem.set(groves_model::stats::scaled(
        &g.mem_series.values(),
        g.def.options.memory_limit.unwrap_or(0),
    ));
    // Avoid repeating a configured limit, but keep measuring/stopped states,
    // host core counts and any differing limit reported by the live sample.
    ex.cpu_note.set_visible(
        !matches!(g.state, State::Running)
            || g.cpu_tenths.is_none()
            || g.def.options.cpu_limit.is_none(),
    );
    ex.memory_note
        .set_visible(crate::ui::detail::show_memory_note(
            g.memory.map(|m| m.limit),
            g.def.options.memory_limit,
        ));
    let disk = g.disk(&app.image_sizes);
    ex.bar.set(disk.share());
    ex.disk_note.set_label(&disk.detail());
    let updated = g
        .history
        .iter()
        .find(|e| matches!(e.kind, groves_model::history::Kind::Updated { .. }))
        .map(|e| {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let offset = glib::DateTime::now_local()
                .map(|t| t.utc_offset().as_seconds() / 1_000_000)
                .unwrap_or(0);
            format!(
                "Last updated {}",
                groves_model::history::when(now, e.at, offset)
            )
        });
    ex.when_note.set_label(&updated.unwrap_or_default());
    ex.when_note.set_visible(!ex.when_note.label().is_empty());
}

/// The "Exported" group of a grove's detail page.
fn exported_group(app: &App, g: &Grove, id: &GroveId, tx: &Sender<Msg>) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .title("EXPORTED TO THIS DESKTOP")
        .build();
    for item in app
        .exports
        .iter()
        .filter(|x| x.grove() == g.def.name.as_str())
    {
        group.add(&export_row(item, false, tx));
    }
    let add = adw::ActionRow::builder()
        .title("Export an app or command…")
        .activatable(true)
        .build();
    let plus = gtk::Image::from_icon_name("plus-symbolic");
    plus.set_valign(gtk::Align::Center);
    plus.add_css_class("groves-export-icon");
    add.add_prefix(&plus);
    add.add_css_class("groves-add-export");
    if let (Ok(ctrl), Ok(e)) = (Keycap::new("Ctrl"), Keycap::new("E")) {
        add.add_suffix(&alder_ui::widgets::keycaps(&[ctrl, e]));
    }
    let tx = tx.clone();
    let i = id.clone();
    add.connect_activated(move |_| tx.emit(Msg::AskExport(i.clone())));
    group.add(&add);
    group
}

fn export_row(
    item: &groves_backend::engine::Export,
    show_grove: bool,
    tx: &Sender<Msg>,
) -> adw::ActionRow {
    let (title, sub, kind, icon) = match item {
        groves_backend::engine::Export::App(a) => (
            a.name.clone(),
            if show_grove {
                format!("in {}", a.grove)
            } else {
                "In the launcher".to_owned()
            },
            "App",
            "app-window-symbolic",
        ),
        groves_backend::engine::Export::Command { grove, command } => (
            command.clone(),
            format!("Runs in {grove} from any terminal"),
            "Command",
            "square-terminal-symbolic",
        ),
    };
    let row = adw::ActionRow::builder().title(title).subtitle(sub).build();
    row.add_prefix(&gtk::Image::from_icon_name(icon));
    row.add_suffix(&label(kind, &["groves-faint"]));
    let remove = gtk::Button::from_icon_name("x-symbolic");
    remove.add_css_class("flat");
    remove.set_valign(gtk::Align::Center);
    remove.set_tooltip_text(Some("Stop exporting"));
    let tx = tx.clone();
    let item = item.clone();
    remove.connect_clicked(move |_| tx.emit(Msg::Unexport(item.clone())));
    row.add_suffix(&remove);
    row
}

fn library_page(icon: &str, title: &str, text: &str, content: Option<gtk::Widget>) -> gtk::Widget {
    let page = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(18)
        .margin_start(24)
        .margin_end(24)
        .margin_top(8)
        .margin_bottom(24)
        .build();
    let intro = label(text, &["groves-muted"]);
    intro.set_wrap(true);
    page.append(&intro);
    match content {
        Some(c) => page.append(&c),
        None => page.append(&empty(icon, title, "", Vec::new(), |_| {})),
    }
    let scroll = gtk::ScrolledWindow::builder()
        .child(&page)
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build();
    adw::Clamp::builder()
        .maximum_size(1100)
        .child(&scroll)
        .build()
        .upcast()
}

fn apps_page(app: &App, tx: &Sender<Msg>) -> gtk::Widget {
    if app.exports.is_empty() {
        return library_page(
            "app-window-symbolic",
            "Nothing exported yet",
            "Every app and command exported from any grove, with its grove.",
            None,
        );
    }
    let group = adw::PreferencesGroup::new();
    for item in &app.exports {
        group.add(&export_row(item, true, tx));
    }
    library_page(
        "app-window-symbolic",
        "Exported apps",
        "Every app and command exported from any grove, with its grove.",
        Some(group.upcast()),
    )
}

fn image_rows_of(app: &App) -> Vec<groves_model::library::ImageRow> {
    let users: Vec<(String, String)> = app
        .groves
        .iter()
        .filter_map(|g| {
            g.container
                .as_ref()
                .map(|c| (c.image_id.clone(), g.def.name.to_string()))
        })
        .collect();
    groves_model::library::image_rows(&app.images, &users)
}

fn images_page(app: &App) -> gtk::Widget {
    let rows = image_rows_of(app);
    let intro = "Base images on this computer, their size, and which groves use them.";
    if rows.is_empty() {
        return library_page("layers-symbolic", "No images", intro, None);
    }
    let group = adw::PreferencesGroup::new();
    for r in rows {
        let sub = if r.used_by.is_empty() {
            "Not used by any grove".to_owned()
        } else {
            format!("Used by {}", r.used_by.join(", "))
        };
        let row = adw::ActionRow::builder()
            .title(&r.title)
            .subtitle(if r.reference.is_empty() {
                sub.clone()
            } else {
                format!("{} · {sub}", r.reference)
            })
            .build();
        row.add_prefix(&gtk::Image::from_icon_name("layers-symbolic"));
        row.add_suffix(&label(&r.size, &["groves-faint"]));
        group.add(&row);
    }
    library_page("layers-symbolic", "Images", intro, Some(group.upcast()))
}

/// Compute proportional storage ribbon shares (in permille, summing to `<= 1000`) per grove.
fn storage_shares(groves: &[(Tile, u64)]) -> Vec<(Tile, u16)> {
    let total: u64 = groves.iter().map(|(_, b)| *b).sum();
    if total == 0 {
        return Vec::new();
    }
    let mut shares: Vec<(Tile, u16)> = groves
        .iter()
        .filter(|(_, b)| *b > 0)
        .map(|(tile, b)| {
            let raw = (u128::from(*b) * 1000) / u128::from(total);
            let clamped = u16::try_from(raw.clamp(10, 1000)).unwrap_or(10);
            (*tile, clamped)
        })
        .collect();
    let sum: u32 = shares.iter().map(|(_, s)| u32::from(*s)).sum();
    if sum > 1000
        && let Some((_, max_share)) = shares.iter_mut().max_by_key(|(_, s)| *s)
    {
        let excess = u16::try_from(sum - 1000).unwrap_or(0);
        *max_share = max_share.saturating_sub(excess);
    }
    shares
}

fn storage_ribbon_widget(shares: &[(Tile, u16)]) -> gtk::Widget {
    let Ok(label) = ViewLabel::new("Grove storage") else {
        return gtk::Box::new(gtk::Orientation::Horizontal, 0).upcast();
    };
    let segments: Vec<Segment> = shares
        .iter()
        .filter_map(|(tile, share)| {
            Some(Segment {
                share: Permille::new(*share).ok()?,
                tint: Tint::Dye(tile_dye(*tile)),
            })
        })
        .collect();
    alder_ui::widgets::segmented_meter(&SegmentedMeter { label, segments })
}

fn build_sidebar_widget(
    state: &SidebarState,
    split: &adw::NavigationSplitView,
    tx: &Sender<Msg>,
) -> gtk::Widget {
    let Ok(nav_label) = ViewLabel::new("Groves navigation") else {
        return gtk::Box::new(gtk::Orientation::Vertical, 0).upcast();
    };
    let make_row = |id: &str, lead: Lead, title: &str, trailing: Trailing| -> Option<Row> {
        Some(Row {
            id: RowId::new(id).ok()?,
            lead,
            title: Text::new(title),
            subtitle: None,
            trailing,
            label: ViewLabel::new(title).ok()?,
            enabled: true,
        })
    };
    let mut sections = Vec::new();
    let mut top_rows = Vec::new();
    if let Ok(grid_icon) = IconName::new("layout-grid")
        && let Some(row) = make_row(
            "all",
            Lead::Icon(grid_icon),
            "All groves",
            if state.rows.is_empty() {
                Trailing::None
            } else {
                Trailing::Text(Text::new(state.rows.len().to_string()))
            },
        )
    {
        top_rows.push(row);
    }
    sections.push(Section {
        heading: None,
        rows: top_rows,
    });
    if !state.rows.is_empty() {
        let grove_rows: Vec<Row> = state
            .rows
            .iter()
            .filter_map(|r| {
                let mono = Monogram::new(r.monogram)
                    .or_else(|_| Monogram::new('?'))
                    .ok()?;
                make_row(
                    r.id.as_str(),
                    Lead::Grove(mono, tile_dye(r.tile)),
                    &r.name,
                    Trailing::Dot(r.dot_tone),
                )
            })
            .collect();
        sections.push(Section {
            heading: Some(Text::new("Groves")),
            rows: grove_rows,
        });
    }
    let mut lib_rows = Vec::new();
    if let Ok(apps_icon) = IconName::new("app-window")
        && let Some(row) = make_row(
            "apps",
            Lead::Icon(apps_icon),
            "Exported apps",
            Trailing::Text(Text::new(state.library.0.to_string())),
        )
    {
        lib_rows.push(row);
    }
    if let Ok(layers_icon) = IconName::new("layers")
        && let Some(row) = make_row(
            "images",
            Lead::Icon(layers_icon),
            "Images",
            Trailing::Text(Text::new(state.library.1.to_string())),
        )
    {
        lib_rows.push(row);
    }
    sections.push(Section {
        heading: Some(Text::new("Library")),
        rows: lib_rows,
    });
    let selected_id = match &state.selected {
        Page::All => RowId::new("all").ok(),
        Page::Apps => RowId::new("apps").ok(),
        Page::Images => RowId::new("images").ok(),
        Page::Detail(id) => RowId::new(id.as_str()).ok(),
    };
    let Ok(view) = Sidebar::new(nav_label, None, sections, selected_id) else {
        return gtk::Box::new(gtk::Orientation::Vertical, 0).upcast();
    };
    let tx = tx.clone();
    let split = split.downgrade();
    alder_ui::widgets::sidebar(
        &view,
        move |row_id| {
            if let Some(split) = split.upgrade() {
                split.set_show_content(true);
            }
            match row_id.as_str() {
                "all" => tx.emit(Msg::Show(Page::All)),
                "apps" => tx.emit(Msg::Show(Page::Apps)),
                "images" => tx.emit(Msg::Show(Page::Images)),
                other => {
                    if let Ok(id) = GroveId::parse(other) {
                        tx.emit(Msg::Show(Page::Detail(id)));
                    }
                }
            }
        },
        |_| {},
    )
}

pub fn render(app: &App, w: &mut Widgets, tx: &Sender<Msg>) {
    let ui = &w.ui;
    let r = &mut w.rendered;
    // A grove that vanished while its detail was open returns to the overview.
    let (page, title) = match &app.page {
        Page::Detail(id) => app
            .groves
            .iter()
            .find(|g| &g.def.id == id)
            .map_or((Page::All, "All groves"), |g| {
                (app.page.clone(), g.def.name.as_str())
            }),
        Page::All => (Page::All, "All groves"),
        Page::Apps => (Page::Apps, "Exported apps"),
        Page::Images => (Page::Images, "Images"),
    };
    let query = app.search.to_lowercase();
    let all_cards = app.cards();
    let shown: Vec<(GroveId, CardView)> = all_cards
        .iter()
        .filter(|(_, v)| query.is_empty() || v.name.to_lowercase().contains(&query))
        .cloned()
        .collect();
    let focused_id = app
        .focused
        .as_ref()
        .filter(|id| shown.iter().any(|(sid, _)| sid == *id))
        .or_else(|| shown.first().map(|(id, _)| id));
    let screen = match &app.connection {
        crate::ui::app::Connection::Connecting => Screen::Connecting,
        crate::ui::app::Connection::Failed(e) => Screen::Failed(e.clone()),
        crate::ui::app::Connection::Ready(_) | crate::ui::app::Connection::Fixture
            if app.groves.is_empty() =>
        {
            Screen::FirstRun
        }
        crate::ui::app::Connection::Ready(_) | crate::ui::app::Connection::Fixture => match &page {
            Page::All => Screen::All(
                shown.iter().map(|(i, _)| i.clone()).collect(),
                query.clone(),
            ),
            Page::Apps => Screen::Apps(format!("{:?}", app.exports)),
            Page::Images => Screen::Images(format!("{:?}", image_rows_of(app))),
            Page::Detail(id) => Screen::Detail(
                id.clone(),
                app.groves.iter().find(|g| &g.def.id == id).map_or(0, |g| {
                    // Anything that changes what the page is built from.
                    (g.history.len() as u64)
                        ^ u64::from(g.def.options.cpu_limit.unwrap_or(0)) << 8
                        ^ g.def.options.memory_limit.unwrap_or(0) << 16
                        ^ (app
                            .exports
                            .iter()
                            .filter(|x| x.grove() == g.def.name.as_str())
                            .count() as u64)
                            << 40
                }),
            ),
        },
    };
    let structure_same = r.screen.as_ref() == Some(&screen);
    // Redraw the main pane when the screen changed or a card's shape did.
    let shapes_changed = match &screen {
        Screen::All(..) => {
            r.cards.len() != shown.len()
                || r.cards
                    .iter()
                    .zip(shown.iter())
                    .any(|((_, c), (_, v))| c.shape.as_ref() != Some(&shape_of(v)))
        }
        Screen::Detail(id, _) => match (&r.detail, all_cards.iter().find(|(i, _)| i == id)) {
            (Some((did, d)), Some((_, v))) => did != id || d.shape.as_ref() != Some(&shape_of(v)),
            _ => true,
        },
        _ => false,
    };
    if !structure_same || shapes_changed || r.screen.is_none() {
        let child: gtk::Widget = match &screen {
            Screen::Connecting => empty(
                "server-symbolic",
                "Connecting to Podman",
                "",
                Vec::new(),
                |_| {},
            ),
            Screen::Failed(e) => diagnosis(e, tx),
            Screen::FirstRun => first_run(tx),
            Screen::All(..) => {
                if shown.is_empty() {
                    empty(
                        "search-symbolic",
                        "No grove matches",
                        "",
                        Vec::new(),
                        |_| {},
                    )
                } else {
                    cards_page(app, r, tx, &shown, focused_id)
                }
            }
            Screen::Apps(_) => apps_page(app, tx),
            Screen::Images(_) => images_page(app),
            Screen::Detail(id, _) => match all_cards.iter().find(|(i, _)| i == id) {
                Some((_, v)) => detail_page(app, r, tx, id, v),
                None => gtk::Box::new(gtk::Orientation::Vertical, 0).upcast(),
            },
        };
        // The split can now collapse below the minimum width of wide
        // property tables. Keep those scrollable without widening the header.
        if matches!(screen, Screen::Apps(_) | Screen::Images(_)) {
            let viewport = gtk::ScrolledWindow::builder()
                .child(&child)
                .vscrollbar_policy(gtk::PolicyType::Never)
                .build();
            ui.bin.set_child(Some(&viewport));
        } else {
            ui.bin.set_child(Some(&child));
        }
    } else {
        // Same structure: update texts, focus rail and telemetry in place.
        let host_mem = app.engine().map(|e| e.info.mem_total);
        match &screen {
            Screen::All(..) => {
                for ((id, c), (_, v)) in r.cards.iter_mut().zip(shown.iter()) {
                    let telemetry = app.groves.iter().find(|g| &g.def.id == id).map_or(
                        CardTelemetry {
                            cpu_points: Vec::new(),
                            mem_share: None,
                        },
                        |g| card_telemetry(g, host_mem),
                    );
                    c.apply(v, id, focused_id == Some(id), &telemetry, tx);
                }
            }
            Screen::Detail(id, _) => {
                if let Some(ex) = &r.extras
                    && let Some(g) = app.groves.iter().find(|g| &g.def.id == id)
                {
                    refresh_extras(app, g, ex);
                }
                if let (Some((_, d)), Some((_, v))) =
                    (r.detail.as_mut(), all_cards.iter().find(|(i, _)| i == id))
                {
                    match (&d.middle, &v.middle) {
                        (Some(MiddleParts::Stats(cells)), Middle::Stats(stats)) => {
                            for (c, s) in cells.iter().zip(stats.iter()) {
                                c.set(s);
                            }
                        }
                        (Some(MiddleParts::Block(b)), Middle::Block(nb)) => {
                            b.title.set_label(&nb.title);
                            b.detail.set_label(&nb.detail);
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    r.screen = Some(screen.clone());

    // Header.
    let detail = matches!(page, Page::Detail(_));
    let running = app
        .groves
        .iter()
        .filter(|g| matches!(g.state, State::Running | State::Updating(_)))
        .count();
    let total_updates: u32 = app
        .groves
        .iter()
        .filter_map(|g| g.updates.map(|(n, _)| n))
        .sum();
    let sub_text = if page == Page::All && !app.groves.is_empty() {
        let mut s = format!("{} groves · {running} running", app.groves.len());
        if total_updates > 0 {
            s.push_str(&format!(
                " · {total_updates} {}",
                if total_updates == 1 {
                    "update"
                } else {
                    "updates"
                }
            ));
        }
        s
    } else {
        String::new()
    };
    if r.header_sub.as_ref() != Some(&sub_text) {
        ui.header_sub.set_label(&sub_text);
        ui.header_sub.set_visible(!sub_text.is_empty());
        r.header_sub = Some(sub_text);
    }
    ui.title.set_label(title);
    ui.title.set_tooltip_text(detail.then_some(title));
    ui.header_actions.set_visible(
        matches!(
            app.connection,
            crate::ui::app::Connection::Ready(_) | crate::ui::app::Connection::Fixture
        ) && !app.groves.is_empty(),
    );
    if r.header_for.as_ref() != Some(&page) {
        r.header_for = Some(page.clone());
        ui.title.set_css_classes(if detail {
            &["groves-current"]
        } else {
            &["groves-title"]
        });
        ui.parent_crumb.set_visible(detail);
        ui.back.set_visible(page != Page::All);
        ui.split.set_show_content(true);
    }

    // Sidebar using kit's `sidebar` widget (with standardized Strop copper rail).
    let rows: Vec<SidebarRow> = app
        .groves
        .iter()
        .map(|g| {
            let tile = all_cards
                .iter()
                .find(|(i, _)| *i == g.def.id)
                .map_or(Tile::Slate, |(_, v)| v.tile);
            SidebarRow {
                id: g.def.id.clone(),
                name: g.def.name.to_string(),
                monogram: g.def.name.monogram(),
                tile,
                dot_tone: dot_tone(&g.state),
            }
        })
        .collect();
    let library = (app.exports.len(), image_rows_of(app).len());
    let sidebar_state = SidebarState {
        rows,
        library,
        selected: page.clone(),
    };
    if r.sidebar.as_ref() != Some(&sidebar_state) {
        let nav = build_sidebar_widget(&sidebar_state, &ui.split, tx);
        ui.sidebar_bin.set_child(Some(&nav));
        r.sidebar = Some(sidebar_state);
    }

    // Footer.
    let mut left = if matches!(screen, Screen::FirstRun) {
        "No groves yet".to_owned()
    } else {
        format!("{} groves · {running} running", app.groves.len())
    };
    if let Some(e) = app.engine() {
        left.push_str(&format!(
            " · Podman {} · {}",
            e.info.podman_version,
            if e.info.rootless {
                "rootless"
            } else {
                "rootful"
            }
        ));
    } else if matches!(app.connection, crate::ui::app::Connection::Fixture)
        && !app.groves.is_empty()
    {
        left.push_str(" · cgroups v2 active · live telemetry via Monitor");
    }
    if r.footer.as_ref() != Some(&left) {
        ui.footer_left.set_label(&left);
        r.footer = Some(left);
    }
    ui.footer_hints
        .set_visible(page == Page::All && !app.groves.is_empty());

    // Proportional storage ribbon in sidebar footer.
    let total: u64 = app.groves.iter().filter_map(|g| g.disk_rw).sum();
    let free = free_space();
    let total_text = if matches!(screen, Screen::FirstRun) {
        "0 B".to_owned()
    } else {
        format::bytes(total)
    };
    let count_text = match app.groves.len() {
        0 => "No containers".to_owned(),
        1 => "1 container".to_owned(),
        n => format!("{n} containers"),
    };
    let free_text = free
        .map(|f| format!("{} free", format::bytes(f)))
        .unwrap_or_default();
    let grove_disks: Vec<(Tile, u64)> = app
        .groves
        .iter()
        .filter_map(|g| {
            let bytes = g.disk_rw?;
            let tile = all_cards
                .iter()
                .find(|(i, _)| *i == g.def.id)
                .map_or(Tile::Slate, |(_, v)| v.tile);
            Some((tile, bytes))
        })
        .collect();
    let shares = storage_shares(&grove_disks);
    let storage_state = StorageState {
        total: total_text,
        count: count_text,
        free: free_text,
        segments: shares,
    };
    if r.storage.as_ref() != Some(&storage_state) {
        ui.storage_total.set_label(&storage_state.total);
        ui.storage_ribbon_bin
            .set_child(Some(&storage_ribbon_widget(&storage_state.segments)));
        ui.storage_count.set_label(&storage_state.count);
        ui.storage_free.set_label(&storage_state.free);
        r.storage = Some(storage_state);
    }

    // Toast.
    if let Some(t) = &app.toast
        && app.toast_seq != r.toast_seq
    {
        r.toast_seq = app.toast_seq;
        while let Some(old) = ui.toasts.first_child() {
            ui.toasts.remove(&old);
        }
        let view = Toast {
            text: Text::new(t.as_str()),
            tone: alder_view::Tone::Neutral,
            undo: None,
        };
        ui.toasts
            .append(&alder_ui::widgets::toast(&view, |_| {}, || {}));
    }
}

fn free_space() -> Option<u64> {
    use gio::prelude::FileExt;
    let home = std::env::var_os("HOME")?;
    let info = gio::File::for_path(home)
        .query_filesystem_info("filesystem::free", gio::Cancellable::NONE)
        .ok()?;
    Some(info.attribute_uint64("filesystem::free"))
}

const APP_ICON: &str = "dev.alderlinux.Groves";

fn diagnosis(d: &groves_model::diagnosis::Diagnosis, tx: &Sender<Msg>) -> gtk::Widget {
    use groves_model::diagnosis::Condition;
    let text = match &d.command {
        Some(c) => format!("{}\n\n{c}", d.text),
        None => d.text.clone(),
    };
    let buttons: Vec<Button> = if d.condition == Condition::SocketOff {
        vec![
            ("Turn it on", || Msg::EnableSocket, true),
            ("Check again", || Msg::Retry, false),
        ]
    } else {
        vec![("Check again", || Msg::Retry, true)]
    };
    status_page("triangle-alert-symbolic", &d.title, &text, &buttons, tx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_shares_are_proportional_and_never_exceed_permille_budget() {
        assert!(storage_shares(&[]).is_empty());
        assert!(storage_shares(&[(Tile::Fen, 0)]).is_empty());
        let shares = storage_shares(&[
            (Tile::Fen, 4_800),
            (Tile::Ochre, 4_300),
            (Tile::Moss, 2_600),
            (Tile::Slate, 1_400),
        ]);
        assert_eq!(shares.len(), 4);
        let sum: u32 = shares.iter().map(|(_, s)| u32::from(*s)).sum();
        assert!((990..=1000).contains(&sum), "sum={sum}");
        assert!(
            shares[0].1 > shares[1].1 && shares[1].1 > shares[2].1 && shares[2].1 > shares[3].1
        );
    }

    /// #1061: Library outline glyphs (`app-window`, `layers`) and the Detail Stop circled-stop
    /// glyph (`circle-stop-symbolic`) match approved windows 08j and 08l and exist in Alder's
    /// icon theme.
    #[test]
    fn library_outlines_and_detail_stop_glyph_match_approved_mockups() {
        let src = include_str!("widgets.rs");
        let prod = src.split("#[cfg(test)]").next().unwrap_or(src);
        assert!(prod.contains("IconName::new(\"app-window\")"));
        assert!(prod.contains("IconName::new(\"layers\")"));
        assert!(prod.contains("icon_button(\"circle-stop-symbolic\", \"Stop\""));
        assert!(!prod.contains("media-playback-stop-symbolic"));

        let theme = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../image/rootfs/usr/share/icons/Alder/symbolic");
        for rel in [
            "categories/app-window-symbolic.svg",
            "categories/layers-symbolic.svg",
            "actions/circle-stop-symbolic.svg",
        ] {
            let path = theme.join(rel);
            assert!(path.is_file(), "missing Alder icon {}", path.display());
        }
    }
}
