//! Widgets. Everything shown comes from a `CardView` or a small struct made
//! here from the model; nothing is decided in this file.

use crate::app::{App, Msg, Page, Widgets};
use crate::detail::{Bar, Spark};
use alder_ui::widgets::MonogramSize;
use alder_view::{
    Action, ActionId, Chip, Dye, EmptyState, IconName, Label as ViewLabel, Monogram, Text, Toast,
};
use groves_core::curated::Tile;
use groves_core::format;
use groves_core::view::{cpu_limit, memory_limit, Block, CardView, Middle, Pill, Stat, Tone};
use groves_kernel::{GroveId, State};
use relm4::adw::prelude::*;
use relm4::prelude::*;
use relm4::{adw, gtk};

/// The fixed frame of the window.
pub struct Ui {
    /// The window's content, under the slot a toast appears in.
    pub toasts: gtk::Box,
    pub sidebar_list: gtk::ListBox,
    pub storage_label: gtk::Label,
    pub storage_sub: gtk::Label,
    pub storage_bar: gtk::LevelBar,
    pub title: gtk::Label,
    pub header_actions: gtk::Box,
    pub back: gtk::Button,
    parent_crumb: gtk::Box,
    pub bin: adw::Bin,
    pub footer_left: gtk::Label,
    pub footer_right: gtk::Label,
    pub split: adw::NavigationSplitView,
}

/// What was last drawn, to redraw only what changed.
#[derive(Default)]
pub struct Rendered {
    screen: Option<Screen>,
    sidebar: Option<Vec<SidebarRow>>,
    library: Option<(usize, usize)>,
    footer: Option<(String, String)>,
    toast_seq: u64,
    storage: Option<(String, u32)>,
    cards: Vec<(GroveId, CardWidget)>,
    detail: Option<(GroveId, CardWidget)>,
    extras: Option<Extras>,
    header_for: Option<Page>,
}

#[derive(Clone, PartialEq, Eq)]
enum Screen {
    Connecting,
    Failed(groves_core::diagnosis::Diagnosis),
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
    dot: &'static str,
}

fn label(text: &str, classes: &[&str]) -> gtk::Label {
    let l = gtk::Label::builder().label(text).xalign(0.0).build();
    for c in classes {
        l.add_css_class(c);
    }
    l
}

/// The kit's monogram in a grove's dye.
pub(crate) fn tile_widget(ch: char, tile: Tile, size: &str) -> gtk::Widget {
    let dye = match tile {
        Tile::Ochre => Dye::Ochre,
        Tile::Fen => Dye::Fen,
        Tile::Slate => Dye::Slate,
        Tile::Clay => Dye::Clay,
        Tile::Moss => Dye::Moss,
        Tile::Heather => Dye::Heather,
    };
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

fn dot_class(state: &State) -> &'static str {
    match state {
        State::Running => "running",
        State::Creating | State::Updating(_) => "busy",
        State::Error(..) => "attention",
        State::ImageMissing => "warn",
        State::Stopped | State::Deleting => "",
    }
}

// ---- stat cells and blocks -------------------------------------------------

struct StatCell {
    root: gtk::Box,
    value: gtk::Label,
    sub: gtk::Label,
}

fn stat_cell(s: &Stat) -> StatCell {
    let root = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .hexpand(true)
        .spacing(1)
        .build();
    root.add_css_class("groves-stat");
    root.append(&label(s.label, &["groves-stat-label"]));
    let value = label(&s.value, &["groves-stat-value"]);
    let sub = label(&s.sub, &["groves-stat-sub"]);
    root.append(&value);
    root.append(&sub);
    let cell = StatCell { root, value, sub };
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
        gtk::glib::timeout_add_local(std::time::Duration::from_millis(120), move || {
            match weak.upgrade() {
                Some(bar) if bar.is_mapped() || bar.root().is_some() => {
                    bar.pulse();
                    gtk::glib::ControlFlow::Continue
                }
                _ => gtk::glib::ControlFlow::Break,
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

/// A card, rebuilt only when its structure changes; otherwise its texts are
/// updated in place, so focus and hover survive live stats.
pub struct CardWidget {
    pub root: gtk::Box,
    shape: Option<Shape>,
    middle: Option<MiddleParts>,
}

#[derive(Clone, PartialEq, Eq)]
struct Shape {
    name: String,
    title: String,
    image: String,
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
        pill: v.pill.word,
        is_default: v.is_default,
        kind,
        actions: v.actions,
        update_count: v.update_count,
        block_busy: busy,
        block_tone: tone,
    }
}

/// Prefer the kit's line icons where the active theme provides them.
fn tool_icon<'a>(icon: &'a str, fallback: &'a str) -> &'a str {
    if gtk::gdk::Display::default().is_some_and(|d| gtk::IconTheme::for_display(&d).has_icon(icon))
    {
        icon
    } else {
        fallback
    }
}

fn icon_button(icon: &str, text: &str, classes: &[&str]) -> gtk::Button {
    let content = gtk::Box::builder()
        .spacing(4)
        .halign(gtk::Align::Center)
        .build();
    let glyph = gtk::Image::from_icon_name(match icon {
        "view-refresh-symbolic" => tool_icon("refresh-cw-symbolic", icon),
        "list-add-symbolic" => tool_icon("plus-symbolic", icon),
        _ => icon,
    });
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
fn more_menu(v: &CardView, id: &GroveId, sender: &ComponentSender<App>) -> gtk::MenuButton {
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
        let tx = sender.input_sender().clone();
        let p = pop.clone();
        b.connect_clicked(move |_| {
            p.popdown();
            tx.emit(make());
        });
        col.append(&b);
    }
    pop.set_child(Some(&col));
    let mb = gtk::MenuButton::builder()
        .icon_name("view-more-horizontal-symbolic")
        .popover(&pop)
        .valign(gtk::Align::Center)
        .build();
    mb.add_css_class("flat");
    mb.add_css_class("groves-more");
    mb.update_property(&[gtk::accessible::Property::Label("More")]);
    mb.set_tooltip_text(Some("More"));
    mb
}

fn emit_on(button: &gtk::Button, sender: &ComponentSender<App>, make: impl Fn() -> Msg + 'static) {
    let tx = sender.input_sender().clone();
    button.connect_clicked(move |_| tx.emit(make()));
}

fn action_row(
    v: &CardView,
    id: &GroveId,
    sender: &ComponentSender<App>,
    detail: bool,
) -> adw::WrapBox {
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
    if a.recreate {
        let b = icon_button("view-refresh-symbolic", "Recreate", &["primary"]);
        let i = id.clone();
        emit_on(&b, sender, move || Msg::Recreate(i.clone()));
        row.append(&b);
        let h = icon_button("folder-open-symbolic", "Open home", &[]);
        let i = id.clone();
        emit_on(&h, sender, move || Msg::OpenHome(i.clone()));
        row.append(&h);
    } else {
        let t = icon_button(
            "utilities-terminal-symbolic",
            "Open terminal",
            &["open-terminal"],
        );
        t.set_sensitive(a.open_terminal);
        let i = id.clone();
        emit_on(&t, sender, move || Msg::OpenTerminal(i.clone()));
        if detail {
            t.add_css_class("primary");
        }
        row.append(&t);
        let c = icon_button("code-symbolic", "Open VS Code", &[]);
        c.set_sensitive(a.open_code);
        let i = id.clone();
        emit_on(&c, sender, move || Msg::OpenCode(i.clone()));
        row.append(&c);
    }
    // Wrap the trailing actions together rather than orphaning More on a line.
    let extra = adw::WrapBox::builder()
        .child_spacing(8)
        .line_spacing(8)
        .build();
    if let Some(n) = v.update_count {
        let ub = icon_button("view-refresh-symbolic", "Update", &[]);
        if let Some(content) = ub.child().and_then(|c| c.downcast::<gtk::Box>().ok()) {
            let count = label(&n.to_string(), &["groves-count"]);
            count.set_valign(gtk::Align::Center);
            content.append(&count);
            ub.update_property(&[gtk::accessible::Property::Description(&n.to_string())]);
        }
        let i = id.clone();
        emit_on(&ub, sender, move || Msg::Update(i.clone()));
        extra.append(&ub);
    }
    if a.cancel {
        let b = icon_button("process-stop-symbolic", "Cancel", &[]);
        let i = id.clone();
        emit_on(&b, sender, move || Msg::Cancel(i.clone()));
        extra.append(&b);
    }
    if a.show_log {
        let b = icon_button("text-x-generic-symbolic", "Show log", &[]);
        let i = id.clone();
        emit_on(&b, sender, move || Msg::ShowLog(i.clone()));
        extra.append(&b);
    }
    if a.try_again {
        let b = icon_button("view-refresh-symbolic", "Try again", &[]);
        let i = id.clone();
        emit_on(&b, sender, move || Msg::TryAgain(i.clone()));
        extra.append(&b);
        let d = icon_button("window-close-symbolic", "Dismiss", &[]);
        let i = id.clone();
        emit_on(&d, sender, move || Msg::Dismiss(i.clone()));
        extra.append(&d);
    }
    if detail {
        if a.stop {
            let b = icon_button("media-playback-stop-symbolic", "Stop", &[]);
            let i = id.clone();
            emit_on(&b, sender, move || Msg::Stop(i.clone()));
            extra.append(&b);
        } else if a.start {
            let b = icon_button("media-playback-start-symbolic", "Start", &[]);
            let i = id.clone();
            emit_on(&b, sender, move || Msg::Start(i.clone()));
            extra.append(&b);
        }
    } else {
        if !(a.cancel && !a.delete) {
            extra.append(&more_menu(v, id, sender));
        }
        extra.set_hexpand(true);
        extra.set_halign(gtk::Align::End);
    }
    if extra.first_child().is_some() {
        row.append(&extra);
    }
    row
}

pub(crate) const CARD_INSET: i32 = 16;
const MIDDLE_HEIGHT: i32 = 64;

/// The complete reading remains available without making the card's width
/// or the position of the dividers depend on live text.
fn fit_reading(text: &gtk::Label) {
    text.set_ellipsize(gtk::pango::EllipsizeMode::End);
    text.set_max_width_chars(1);
    text.bind_property("label", text, "tooltip-text")
        .sync_create()
        .build();
}

fn stats_strip(stats: &[Stat; 4]) -> (gtk::Grid, Vec<StatCell>) {
    // Thirteen equal tracks: three each for Disk, CPU and Memory, four for Updates.
    // Content, including a missing reading, never sets the divider positions.
    let strip = gtk::Grid::builder()
        .column_homogeneous(true)
        .vexpand(false)
        .height_request(MIDDLE_HEIGHT)
        .build();
    strip.add_css_class("groves-stats");
    let mut cells = Vec::new();
    for (s, (start, span)) in stats.iter().zip([(0, 3), (3, 3), (6, 3), (9, 4)]) {
        let cell = stat_cell(s);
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
            .spacing(14)
            .build();
        root.add_css_class("groves-card");
        Self {
            root,
            shape: None,
            middle: None,
        }
    }

    fn apply(&mut self, v: &CardView, id: &GroveId, sender: &ComponentSender<App>) {
        let shape = shape_of(v);
        if self.shape.as_ref() != Some(&shape) {
            self.rebuild(v, id, sender);
            self.shape = Some(shape);
            return;
        }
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

    fn rebuild(&mut self, v: &CardView, id: &GroveId, sender: &ComponentSender<App>) {
        while let Some(child) = self.root.first_child() {
            self.root.remove(&child);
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
                let (strip, cells) = stats_strip(stats);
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
        self.root.append(&action_row(v, id, sender, false));
    }
}

// ---- the frame -------------------------------------------------------------

pub fn build(window: &adw::ApplicationWindow, sender: &ComponentSender<App>) -> Ui {
    let tx = sender.input_sender().clone();
    // Sidebar.
    let sidebar_list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::Single)
        .build();
    sidebar_list.add_css_class("navigation-sidebar");
    sidebar_list.add_css_class("groves-sidebar");
    let storage_label = label("Grove storage", &[]);
    let storage_sub = label("", &["groves-muted", "groves-caption"]);
    storage_sub.set_wrap(true);
    let storage_bar = gtk::LevelBar::builder()
        .min_value(0.0)
        .max_value(100.0)
        .value(0.0)
        .build();
    let storage_box = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(5)
        .hexpand(true)
        .build();
    storage_box.append(&storage_label);
    storage_box.append(&storage_bar);
    storage_box.append(&storage_sub);
    let storage = gtk::Box::builder()
        .spacing(10)
        .margin_start(18)
        .margin_end(18)
        .margin_bottom(14)
        .margin_top(8)
        .build();
    let drive =
        gtk::Image::from_icon_name(tool_icon("hard-drive-symbolic", "drive-harddisk-symbolic"));
    drive.add_css_class("groves-muted");
    storage.append(&drive);
    storage.append(&storage_box);
    let sidebar_scroll = gtk::ScrolledWindow::builder()
        .child(&sidebar_list)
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
    // The parent and its arrow share one Back action. The kit's path field
    // would also make the current grove a button.
    let back_content = gtk::Box::default();
    let arrow =
        gtk::Image::from_icon_name(tool_icon("chevron-left-symbolic", "go-previous-symbolic"));
    arrow.add_css_class("groves-back-arrow");
    back_content.append(&arrow);
    let parent_crumb = gtk::Box::builder().spacing(6).build();
    let parent = label("All groves", &["groves-parent"]);
    let separator =
        gtk::Image::from_icon_name(tool_icon("chevron-right-symbolic", "go-next-symbolic"));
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
    header.pack_start(&title_box);
    let header_actions = gtk::Box::builder().spacing(8).build();
    let search_toggle = gtk::ToggleButton::builder()
        .icon_name(tool_icon("search-symbolic", "system-search-symbolic"))
        .tooltip_text("Search (Ctrl+F)")
        .build();
    search_toggle.add_css_class("alder-tool");
    search_toggle.set_valign(gtk::Align::Center);
    let update_all = icon_button("view-refresh-symbolic", "Update all", &[]);
    {
        let tx = tx.clone();
        update_all.connect_clicked(move |_| tx.emit(Msg::UpdateAll));
    }
    let new_btn = icon_button("list-add-symbolic", "New grove", &[]);
    {
        let tx = tx.clone();
        new_btn.connect_clicked(move |_| tx.emit(Msg::NewGrove(None)));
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
    let footer_right = label("", &[]);
    let footer = gtk::Box::builder().spacing(8).build();
    footer.add_css_class("groves-footer");
    footer.append(&footer_left);
    footer.append(&footer_right);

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
        .map_or(0.0, f64::from);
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
        if collapse_sidebar {
            point.add_setter(&split, "collapsed", Some(&true.to_value()));
            let grid = tool_icon("layout-grid-symbolic", "view-grid-symbolic");
            point.add_setter(&arrow, "icon-name", Some(&grid.to_value()));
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

    // Sidebar clicks.
    {
        let tx = tx.clone();
        let split = split.downgrade();
        sidebar_list.connect_row_activated(move |_, row| {
            if let Some(split) = split.upgrade() {
                split.set_show_content(true);
            }
            let name = row.widget_name();
            if name == "all" {
                tx.emit(Msg::Show(Page::All));
            } else if name == "apps" {
                tx.emit(Msg::Show(Page::Apps));
            } else if name == "images" {
                tx.emit(Msg::Show(Page::Images));
            } else if let Ok(id) = GroveId::parse(name.as_str()) {
                tx.emit(Msg::Show(Page::Detail(id)));
            }
        });
    }
    // Keyboard: Ctrl+N new grove, Ctrl+F search, Escape back to All groves.
    let keys = gtk::ShortcutController::new();
    keys.set_scope(gtk::ShortcutScope::Global);
    let add = |keys: &gtk::ShortcutController,
               trigger: &str,
               msg: fn() -> Msg,
               tx: relm4::Sender<Msg>| {
        if let Some(t) = gtk::ShortcutTrigger::parse_string(trigger) {
            let action = gtk::CallbackAction::new(move |_, _| {
                tx.emit(msg());
                gtk::glib::Propagation::Stop
            });
            keys.add_shortcut(gtk::Shortcut::new(Some(t), Some(action)));
        }
    };
    add(&keys, "<Control>n", || Msg::NewGrove(None), tx.clone());
    add(&keys, "<Control>u", || Msg::UpdateAll, tx.clone());
    add(&keys, "<Control>e", || Msg::AskExportHere, tx.clone());
    {
        let toggle = search_toggle.clone();
        if let Some(t) = gtk::ShortcutTrigger::parse_string("<Control>f") {
            let action = gtk::CallbackAction::new(move |_, _| {
                toggle.set_active(!toggle.is_active());
                gtk::glib::Propagation::Stop
            });
            keys.add_shortcut(gtk::Shortcut::new(Some(t), Some(action)));
        }
    }
    window.add_controller(keys);
    Ui {
        toasts,
        sidebar_list,
        storage_label,
        storage_sub,
        storage_bar,
        title,
        header_actions,
        back,
        parent_crumb,
        bin,
        footer_left,
        footer_right,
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
    sender: &ComponentSender<App>,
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
    let tx = sender.input_sender().clone();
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

fn first_run(sender: &ComponentSender<App>) -> gtk::Widget {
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
    let sentence = centered("A grove is its own Linux, such as Ubuntu, Fedora or Arch, with its own packages and tools.", "groves-intro");
    col.append(
        &adw::Clamp::builder()
            .child(&sentence)
            .maximum_size(350)
            .tightening_threshold(350)
            .build(),
    );
    let new = icon_button(
        "list-add-symbolic",
        "New grove",
        &["primary", "groves-create"],
    );
    new.set_halign(gtk::Align::Center);
    {
        let tx = sender.input_sender().clone();
        new.connect_clicked(move |_| tx.emit(Msg::NewGrove(None)));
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
        let (letter, caption) = crate::dialogs::distribution_caption(d);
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
        let tx = sender.input_sender().clone();
        b.connect_clicked(move |_| tx.emit(Msg::NewGrove(Some(n))));
        row.append(&b);
    }
    col.append(&row);
    let hint = gtk::Box::builder()
        .spacing(8)
        .halign(gtk::Align::Center)
        .margin_top(26)
        .build();
    hint.add_css_class("groves-hint");
    hint.append(&gtk::Image::from_icon_name("utilities-terminal-symbolic"));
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
    rendered: &mut Rendered,
    sender: &ComponentSender<App>,
    shown: &[(GroveId, CardView)],
) -> gtk::Widget {
    // Let GTK recalculate the columns from the preferred card width. Setting
    // the minimum to the current count would prevent narrowing the window.
    let flow = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .homogeneous(true)
        .min_children_per_line(1)
        .max_children_per_line(3)
        .column_spacing(16)
        .row_spacing(16)
        .activate_on_single_click(false)
        .valign(gtk::Align::Start)
        .margin_top(16)
        .margin_bottom(20)
        .build();
    flow.add_css_class("groves-grid");
    rendered.cards.clear();
    for (id, view) in shown {
        let mut c = CardWidget::new();
        c.apply(view, id, sender);
        let child = gtk::FlowBoxChild::builder()
            .child(&c.root)
            .hexpand(true)
            .halign(gtk::Align::Fill)
            .build();
        child.add_css_class("groves-slot");
        // Enter on the focused card runs its primary action, Open terminal.
        let tx = sender.input_sender().clone();
        let open = view.actions.open_terminal;
        let i = id.clone();
        let key = gtk::EventControllerKey::new();
        key.connect_key_pressed(move |_, k, _, _| {
            if open && (k == gtk::gdk::Key::Return || k == gtk::gdk::Key::KP_Enter) {
                tx.emit(Msg::OpenTerminal(i.clone()));
                return gtk::glib::Propagation::Stop;
            }
            gtk::glib::Propagation::Proceed
        });
        child.add_controller(key);
        // Double click opens the detail view.
        let tx = sender.input_sender().clone();
        let i = id.clone();
        let click = gtk::GestureClick::new();
        click.connect_released(move |g, n, _, _| {
            if n == 2 {
                tx.emit(Msg::Show(Page::Detail(i.clone())));
                g.set_state(gtk::EventSequenceState::Claimed);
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
    let t = gtk::glib::DateTime::from_unix_local(secs).ok()?;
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
    let cell = StatCell { root, value, sub };
    cell.set(stat);
    cell
}

fn detail_page(
    app: &App,
    rendered: &mut Rendered,
    sender: &ComponentSender<App>,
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
    let actions = action_row(view, id, sender, true);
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
                    .is_some_and(|e| groves_core::limits::can_update(e.client.podman_semver()));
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
                    let tx = sender.input_sender().clone();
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
    if let Some(c) = &g.container {
        if let Some(date) = c.created.get(..10) {
            details.add(&kv("Created", date));
        }
    }
    let tabs = adw::SwitchRow::builder()
        .title("Open new terminal tabs here")
        .active(view.is_default)
        .build();
    {
        let tx = sender.input_sender().clone();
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
        let offset = gtk::glib::DateTime::now_local()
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
                &groves_core::history::when(now, e.at, offset),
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
        let tx = sender.input_sender().clone();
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
        let tx = sender.input_sender().clone();
        let i = id.clone();
        db.connect_clicked(move |_| tx.emit(Msg::AskDelete(i.clone())));
    }
    del.add_suffix(&db);
    maint.add(&del);
    left.append(&exported_group(app, g, id, sender));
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

fn refresh_extras(app: &App, g: &crate::app::Grove, ex: &Extras) {
    // CPU samples are tenths of a percent; the line is scaled to at least 10 % so idle stays low.
    ex.cpu
        .set(groves_core::stats::scaled(&g.cpu_series.values(), 100));
    ex.mem.set(groves_core::stats::scaled(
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
    ex.memory_note.set_visible(crate::detail::show_memory_note(
        g.memory.map(|m| m.limit),
        g.def.options.memory_limit,
    ));
    let disk = g.disk(&app.image_sizes);
    ex.bar.set(disk.share());
    ex.disk_note.set_label(&disk.detail());
    let updated = g
        .history
        .iter()
        .find(|e| matches!(e.kind, groves_core::history::Kind::Updated { .. }))
        .map(|e| {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let offset = gtk::glib::DateTime::now_local()
                .map(|t| t.utc_offset().as_seconds() / 1_000_000)
                .unwrap_or(0);
            format!(
                "Last updated {}",
                groves_core::history::when(now, e.at, offset)
            )
        });
    ex.when_note.set_label(&updated.unwrap_or_default());
    ex.when_note.set_visible(!ex.when_note.label().is_empty());
}

/// The "Exported" group of a grove's detail page.
fn exported_group(
    app: &App,
    g: &crate::app::Grove,
    id: &GroveId,
    sender: &ComponentSender<App>,
) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .title("EXPORTED TO THIS DESKTOP")
        .build();
    for item in app
        .exports
        .iter()
        .filter(|x| x.grove() == g.def.name.as_str())
    {
        group.add(&export_row(item, false, sender));
    }
    let add = adw::ActionRow::builder()
        .title("Export an app or command…")
        .activatable(true)
        .build();
    let plus = gtk::Image::from_icon_name("list-add-symbolic");
    plus.set_valign(gtk::Align::Center);
    plus.add_css_class("groves-export-icon");
    add.add_prefix(&plus);
    add.add_css_class("groves-add-export");
    if let (Ok(ctrl), Ok(e)) = (
        alder_view::Keycap::new("Ctrl"),
        alder_view::Keycap::new("E"),
    ) {
        add.add_suffix(&alder_ui::widgets::keycaps(&[ctrl, e]));
    }
    let tx = sender.input_sender().clone();
    let i = id.clone();
    add.connect_activated(move |_| tx.emit(Msg::AskExport(i.clone())));
    group.add(&add);
    group
}

fn export_row(
    item: &groves_engine::Export,
    show_grove: bool,
    sender: &ComponentSender<App>,
) -> adw::ActionRow {
    let (title, sub, kind, icon) = match item {
        groves_engine::Export::App(a) => (
            a.name.clone(),
            if show_grove {
                format!("in {}", a.grove)
            } else {
                "In the launcher".to_owned()
            },
            "App",
            "groves-window-symbolic",
        ),
        groves_engine::Export::Command { grove, command } => (
            command.clone(),
            format!("Runs in {grove} from any terminal"),
            "Command",
            "utilities-terminal-symbolic",
        ),
    };
    let row = adw::ActionRow::builder().title(title).subtitle(sub).build();
    row.add_prefix(&gtk::Image::from_icon_name(icon));
    row.add_suffix(&label(kind, &["groves-faint"]));
    let remove = gtk::Button::from_icon_name("window-close-symbolic");
    remove.add_css_class("flat");
    remove.set_valign(gtk::Align::Center);
    remove.set_tooltip_text(Some("Stop exporting"));
    let tx = sender.input_sender().clone();
    let item = item.clone();
    remove.connect_clicked(move |_| tx.emit(Msg::Unexport(item.clone())));
    row.add_suffix(&remove);
    row
}

fn library_page(title: &str, text: &str, content: Option<gtk::Widget>) -> gtk::Widget {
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
        None => page.append(&empty("folder-symbolic", title, "", Vec::new(), |_| {})),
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

fn apps_page(app: &App, sender: &ComponentSender<App>) -> gtk::Widget {
    if app.exports.is_empty() {
        return library_page(
            "Nothing exported yet",
            "Every app and command exported from any grove, with its grove.",
            None,
        );
    }
    let group = adw::PreferencesGroup::new();
    for item in &app.exports {
        group.add(&export_row(item, true, sender));
    }
    library_page(
        "Exported apps",
        "Every app and command exported from any grove, with its grove.",
        Some(group.upcast()),
    )
}

fn image_rows_of(app: &App) -> Vec<groves_core::library::ImageRow> {
    let users: Vec<(String, String)> = app
        .groves
        .iter()
        .filter_map(|g| {
            g.container
                .as_ref()
                .map(|c| (c.image_id.clone(), g.def.name.to_string()))
        })
        .collect();
    groves_core::library::image_rows(&app.images, &users)
}

fn images_page(app: &App) -> gtk::Widget {
    let rows = image_rows_of(app);
    let intro = "Base images on this computer, their size, and which groves use them.";
    if rows.is_empty() {
        return library_page("No images", intro, None);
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
        row.add_prefix(&gtk::Image::from_icon_name("groves-layers-symbolic"));
        row.add_suffix(&label(&r.size, &["groves-faint"]));
        group.add(&row);
    }
    library_page("Images", intro, Some(group.upcast()))
}

pub fn render(app: &App, w: &mut Widgets, sender: &ComponentSender<App>) {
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
    let screen = match &app.connection {
        crate::app::Connection::Connecting => Screen::Connecting,
        crate::app::Connection::Failed(e) => Screen::Failed(e.clone()),
        crate::app::Connection::Ready(_) | crate::app::Connection::Fixture
            if app.groves.is_empty() =>
        {
            Screen::FirstRun
        }
        crate::app::Connection::Ready(_) | crate::app::Connection::Fixture => match &page {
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
    let structure_same = r.screen.as_ref() == Some(&screen)
        && match &screen {
            Screen::All(..) => true,
            Screen::Detail(..) | Screen::Apps(_) | Screen::Images(_) => true,
            _ => true,
        };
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
                "network-server-symbolic",
                "Connecting to Podman",
                "",
                Vec::new(),
                |_| {},
            ),
            Screen::Failed(e) => diagnosis(e, sender),
            Screen::FirstRun => first_run(sender),
            Screen::All(..) => {
                if shown.is_empty() {
                    empty(
                        "system-search-symbolic",
                        "No grove matches",
                        "",
                        Vec::new(),
                        |_| {},
                    )
                } else {
                    cards_page(r, sender, &shown)
                }
            }
            Screen::Apps(_) => apps_page(app, sender),
            Screen::Images(_) => images_page(app),
            Screen::Detail(id, _) => match all_cards.iter().find(|(i, _)| i == id) {
                Some((_, v)) => detail_page(app, r, sender, id, v),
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
        // Same structure: update texts in place.
        match &screen {
            Screen::All(..) => {
                for ((id, c), (_, v)) in r.cards.iter_mut().zip(shown.iter()) {
                    c.apply(v, id, sender);
                }
            }
            Screen::Detail(id, _) => {
                if let Some(ex) = &r.extras {
                    if let Some(g) = app.groves.iter().find(|g| &g.def.id == id) {
                        refresh_extras(app, g, ex);
                    }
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
    ui.title.set_label(title);
    ui.title.set_tooltip_text(detail.then_some(title));
    ui.header_actions.set_visible(
        matches!(
            app.connection,
            crate::app::Connection::Ready(_) | crate::app::Connection::Fixture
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

    // Sidebar.
    let rows: Vec<SidebarRow> = app
        .groves
        .iter()
        .map(|g| {
            let v = &all_cards
                .iter()
                .find(|(i, _)| *i == g.def.id)
                .map(|(_, v)| v.clone());
            SidebarRow {
                id: g.def.id.clone(),
                name: g.def.name.to_string(),
                monogram: g.def.name.monogram(),
                tile: v.as_ref().map_or(Tile::Slate, |v| v.tile),
                dot: dot_class(&g.state),
            }
        })
        .collect();
    let library = (app.exports.len(), image_rows_of(app).len());
    if r.sidebar.as_ref() != Some(&rows) || r.library != Some(library) {
        rebuild_sidebar(&ui.sidebar_list, &rows, library);
        r.sidebar = Some(rows);
        r.library = Some(library);
    }
    select_sidebar(&ui.sidebar_list, &page);

    // Footer.
    let running = app
        .groves
        .iter()
        .filter(|g| matches!(g.state, State::Running | State::Updating(_)))
        .count();
    let updates: Vec<String> = app
        .groves
        .iter()
        .filter_map(|g| {
            g.updates.filter(|(n, _)| *n > 0).map(|(n, _)| {
                format!(
                    "{n} {} in {}",
                    if n == 1 { "update" } else { "updates" },
                    g.def.name
                )
            })
        })
        .collect();
    let mut left = if matches!(screen, Screen::FirstRun) {
        "No groves yet".to_owned()
    } else {
        format!("{} groves · {} running", app.groves.len(), running)
    };
    if let Some(u) = updates.first() {
        left.push_str(" · ");
        left.push_str(u);
    }
    let right = app.engine().map_or_else(String::new, |e| {
        format!(
            "Podman {} · {}",
            e.info.podman_version,
            if e.info.rootless {
                "rootless"
            } else {
                "rootful"
            }
        )
    });
    if r.footer.as_ref() != Some(&(left.clone(), right.clone())) {
        ui.footer_left.set_label(&left);
        ui.footer_right.set_label(&right);
        r.footer = Some((left, right));
    }

    // Storage.
    let total: u64 = app.groves.iter().filter_map(|g| g.disk_rw).sum();
    let free = free_space();
    let used = if matches!(screen, Screen::FirstRun) {
        "Nothing yet".to_owned()
    } else {
        format::bytes(total)
    };
    let text = match free {
        Some(f) => format!("{used} · {} free", format::bytes(f)),
        None => used,
    };
    let percent = free.map_or(0, |f| {
        let denom = total.saturating_add(f);
        u32::try_from(total.saturating_mul(100).checked_div(denom).unwrap_or(0)).unwrap_or(0)
    });
    if r.storage.as_ref() != Some(&(text.clone(), percent)) {
        ui.storage_label.set_label("Grove storage");
        ui.storage_bar.set_value(f64::from(percent));
        ui.storage_sub.set_label(&text);
        r.storage = Some((text, percent));
    }

    // Toast.
    if let Some(t) = &app.toast {
        if app.toast_seq != r.toast_seq {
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
}

fn free_space() -> Option<u64> {
    use gtk::gio::prelude::FileExt;
    let home = std::env::var_os("HOME")?;
    let info = gtk::gio::File::for_path(home)
        .query_filesystem_info("filesystem::free", gtk::gio::Cancellable::NONE)
        .ok()?;
    Some(info.attribute_uint64("filesystem::free"))
}

const APP_ICON: &str = "dev.alderlinux.Groves";

fn library_row(list: &gtk::ListBox, name: &str, icon: &str, text: &str, count: usize) {
    let row = gtk::ListBoxRow::new();
    row.set_widget_name(name);
    let b = gtk::Box::builder().spacing(10).build();
    let glyph = gtk::Image::from_icon_name(icon);
    glyph.add_css_class("groves-muted");
    b.append(&glyph);
    let t = label(text, &[]);
    t.set_hexpand(true);
    b.append(&t);
    b.append(&label(
        &count.to_string(),
        &["groves-muted", "groves-caption"],
    ));
    row.set_child(Some(&b));
    list.append(&row);
}

fn rebuild_sidebar(list: &gtk::ListBox, rows: &[SidebarRow], library: (usize, usize)) {
    while let Some(c) = list.first_child() {
        list.remove(&c);
    }
    let all = gtk::ListBoxRow::new();
    all.set_widget_name("all");
    let b = gtk::Box::builder().spacing(10).build();
    b.append(&gtk::Image::from_icon_name(tool_icon(
        "layout-grid-symbolic",
        "view-grid-symbolic",
    )));
    b.append(&gtk::Label::new(Some("All groves")));
    all.set_child(Some(&b));
    list.append(&all);
    let heading = |text| {
        let row = gtk::ListBoxRow::builder()
            .selectable(false)
            .activatable(false)
            .build();
        row.set_child(Some(&label(text, &["groves-sidebar-heading"])));
        list.append(&row);
    };
    if !rows.is_empty() {
        heading("GROVES");
    }
    for r in rows {
        let row = gtk::ListBoxRow::new();
        row.set_widget_name(r.id.as_str());
        let b = gtk::Box::builder().spacing(10).build();
        b.append(&tile_widget(r.monogram, r.tile, "row"));
        let n = short_label(&r.name, &[]);
        n.set_hexpand(true);
        b.append(&n);
        let dot = gtk::Box::builder().valign(gtk::Align::Center).build();
        dot.add_css_class("groves-dot");
        if !r.dot.is_empty() {
            dot.add_css_class(r.dot);
        }
        b.append(&dot);
        row.set_child(Some(&b));
        list.append(&row);
    }
    heading("LIBRARY");
    library_row(
        list,
        "apps",
        "groves-window-symbolic",
        "Exported apps",
        library.0,
    );
    library_row(
        list,
        "images",
        "groves-layers-symbolic",
        "Images",
        library.1,
    );
}

fn select_sidebar(list: &gtk::ListBox, page: &Page) {
    let want = match page {
        Page::All => "all".to_owned(),
        Page::Apps => "apps".to_owned(),
        Page::Images => "images".to_owned(),
        Page::Detail(id) => id.to_string(),
    };
    let mut child = list.first_child();
    while let Some(c) = child {
        if let Some(row) = c.downcast_ref::<gtk::ListBoxRow>() {
            if row.widget_name() == want.as_str() {
                list.select_row(Some(row));
                return;
            }
        }
        child = c.next_sibling();
    }
}

fn diagnosis(d: &groves_core::diagnosis::Diagnosis, sender: &ComponentSender<App>) -> gtk::Widget {
    use groves_core::diagnosis::Condition;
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
    status_page("dialog-warning-symbolic", &d.title, &text, &buttons, sender)
}
