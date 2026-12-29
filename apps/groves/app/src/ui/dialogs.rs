//! Dialogs. Each only collects a decision; the machine and the engine act on it.

use crate::ui::app::{CreateRequest, Msg};
use crate::ui::channel::Sender;
use alder_view::{Action, ActionId, Confirm, Emphasis, Label as ViewLabel, Text};
use groves_core::curated::{CURATED, Distro};
use groves_core::definition::{Definition, Options};
use groves_kernel::{GroveName, ImageRef};
use groves_model::limits::{Submitted, submit};
use libadwaita as adw;
use libadwaita::gtk;
use libadwaita::gtk::prelude::*;
use libadwaita::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

fn parent() -> Option<gtk::Widget> {
    gtk::Window::list_toplevels()
        .into_iter()
        .find_map(|w| {
            w.downcast::<gtk::Window>()
                .ok()
                .filter(|w| !w.has_css_class("groves-terminal-window"))
                .filter(|w| w.is_active() || w.is_visible())
        })
        .map(|w| w.upcast())
}

fn confirm_action(id: &str, text: &str, emphasis: Emphasis) -> Option<Action> {
    let mut action = Action::new(
        ActionId::new(id).ok()?,
        Text::new(text),
        ViewLabel::new(text).ok()?,
    );
    action.emphasis = emphasis;
    Some(action)
}

/// Change limits: a cap on cores and on memory, each optional.
///
/// A memory limit below what a running grove uses would get it killed by the kernel, so the
/// sheet says so plainly and asks a second time ([`groves_model::limits::submit`]); it never
/// kills silently (#655). `used` is the grove's memory in use now, `None` when unknown.
pub fn change_limits(
    tx: &Sender<Msg>,
    def: &Definition,
    host_cores: u32,
    host_mem: u64,
    running: bool,
    used: Option<u64>,
) {
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let dialog = adw::AlertDialog::builder()
        .heading(format!("Limits for {}", def.name))
        .body("A grove may use all of this computer, or less. The change applies at once, without restarting it.")
        .build();
    let col = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(10)
        .build();
    let cores = gtk::SpinButton::with_range(1.0, f64::from(host_cores.max(1)), 1.0);
    cores.set_value(f64::from(
        def.options.cpu_limit.unwrap_or(host_cores.max(1)),
    ));
    let cpu_on = gtk::CheckButton::with_label("Limit the cores it may use");
    cpu_on.set_active(def.options.cpu_limit.is_some());
    cores.set_sensitive(def.options.cpu_limit.is_some());
    let gb = gtk::SpinButton::with_range(0.5, (host_mem as f64 / GB).floor().max(1.0), 0.5);
    gb.set_digits(1);
    gb.set_value(
        def.options
            .memory_limit
            .map_or((host_mem as f64 / GB / 2.0).max(1.0), |m| m as f64 / GB),
    );
    let mem_on = gtk::CheckButton::with_label("Limit its memory (GB)");
    mem_on.set_active(def.options.memory_limit.is_some());
    gb.set_sensitive(def.options.memory_limit.is_some());
    for (check, spin) in [(&cpu_on, &cores), (&mem_on, &gb)] {
        let row = gtk::Box::builder().spacing(12).build();
        check.set_hexpand(true);
        row.append(check);
        row.append(spin);
        col.append(&row);
        let spin = spin.clone();
        check.connect_toggled(move |c| spin.set_sensitive(c.is_active()));
    }
    dialog.set_extra_child(Some(&col));
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("apply", "Change");
    dialog.set_response_appearance("apply", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    let tx = tx.clone();
    let id = def.id.clone();
    let name = def.name.to_string();
    dialog.connect_response(None, move |_, response| {
        if response == "apply" {
            let cpu = cpu_on
                .is_active()
                .then(|| u32::try_from(cores.value_as_int()).unwrap_or(1));
            let mem = mem_on.is_active().then(|| (gb.value() * GB) as u64);
            let send = |cpu, mem| tx.emit(Msg::ChangeLimits(id.clone(), cpu, mem));
            if let Submitted::NeedsConfirmation(warning) =
                submit(running, used, cpu, mem, false, send)
            {
                let ask = LimitsAsk {
                    id: id.clone(),
                    name: name.clone(),
                    cpu,
                    mem,
                    running,
                    used,
                };
                confirm_limits(&tx, &ask, warning);
            }
        }
    });
    dialog.present(parent().as_ref());
}

/// What the Limits sheet was asked to apply, kept for the second question.
#[derive(Clone)]
pub struct LimitsAsk {
    /// The grove.
    pub id: groves_kernel::GroveId,
    /// Its name, for the heading.
    pub name: String,
    /// The cores asked for.
    pub cpu: Option<u32>,
    /// The memory asked for, in bytes.
    pub mem: Option<u64>,
    /// Whether the grove is running.
    pub running: bool,
    /// Its memory in use, when known.
    pub used: Option<u64>,
}

/// The second question of the Limits sheet: a limit below what a running grove uses will stop
/// it. Cancel is the default; only the destructive answer sends the change.
pub fn confirm_limits(tx: &Sender<Msg>, ask: &LimitsAsk, warning: groves_model::limits::Warning) {
    let LimitsAsk {
        id,
        name,
        cpu,
        mem,
        running,
        used,
    } = ask.clone();
    let Some(host) = parent() else { return };
    let (Some(confirm), Some(cancel)) = (
        confirm_action("confirm", "Set limit and stop it", Emphasis::Danger),
        confirm_action("cancel", "Cancel", Emphasis::Plain),
    ) else {
        return;
    };
    let Ok(view) = Confirm::new(
        Text::new(format!("Set this limit and stop {name}?")),
        Text::new(warning.message()),
        confirm,
        cancel,
    ) else {
        return;
    };
    let tx = tx.clone();
    alder_ui::dialogs::present_confirm(&host, &view, move |answer| {
        if answer.as_str() == "confirm" {
            let send = |cpu, mem| tx.emit(Msg::ChangeLimits(id.clone(), cpu, mem));
            submit(running, used, cpu, mem, true, send);
        }
    });
}

/// Export: the apps installed in the grove, then a command by name. Apps that
/// are already exported are shown ticked and cannot be exported twice.
pub fn export(
    tx: &Sender<Msg>,
    def: &Definition,
    apps: Vec<groves_model::export::App>,
    done: &[String],
) {
    let dialog = adw::Dialog::builder()
        .title(format!("Export from {}", def.name))
        .content_width(520)
        .build();
    let body = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(18)
        .margin_start(20)
        .margin_end(20)
        .margin_top(12)
        .margin_bottom(20)
        .build();
    let intro = gtk::Label::builder()
        .label("An exported app appears in the launcher, marked with this grove. An exported command runs in the grove from any terminal on this computer.")
        .wrap(true)
        .xalign(0.0)
        .build();
    intro.add_css_class("groves-muted");
    body.append(&intro);
    let chosen: Rc<RefCell<Vec<groves_model::export::App>>> = Rc::default();
    let group = adw::PreferencesGroup::builder().title("Apps").build();
    if apps.is_empty() {
        group.set_description(Some("No graphical apps are installed in this grove yet."));
    }
    for app in apps {
        let already = done.contains(&app.id);
        let row = adw::ActionRow::builder()
            .title(&app.name)
            .subtitle(if app.comment.is_empty() {
                &app.id
            } else {
                &app.comment
            })
            .activatable(!already)
            .build();
        let check = gtk::CheckButton::new();
        check.set_active(already);
        check.set_sensitive(!already);
        row.add_prefix(&check);
        row.set_activatable_widget(Some(&check));
        if !already {
            let chosen = chosen.clone();
            check.connect_toggled(move |c| {
                let mut v = chosen.borrow_mut();
                v.retain(|a| a.id != app.id);
                if c.is_active() {
                    v.push(app.clone());
                }
            });
        }
        group.add(&row);
    }
    body.append(&group);
    let cmd_group = adw::PreferencesGroup::builder().title("A command").build();
    let command = adw::EntryRow::builder()
        .title("Command name, for example cargo")
        .build();
    cmd_group.add(&command);
    body.append(&cmd_group);
    let buttons = gtk::Box::builder()
        .spacing(12)
        .halign(gtk::Align::End)
        .build();
    let cancel = gtk::Button::with_label("Cancel");
    let go = gtk::Button::with_label("Export");
    go.add_css_class("suggested-action");
    buttons.append(&cancel);
    buttons.append(&go);
    body.append(&buttons);
    {
        let d = dialog.clone();
        cancel.connect_clicked(move |_| {
            d.close();
        });
    }
    {
        let d = dialog.clone();
        let tx = tx.clone();
        let id = def.id.clone();
        go.connect_clicked(move |_| {
            let text = command.text().trim().to_owned();
            let apps = chosen.borrow().clone();
            if apps.is_empty() && text.is_empty() {
                d.close();
                return;
            }
            tx.emit(Msg::DoExport(
                id.clone(),
                apps,
                (!text.is_empty()).then_some(text),
            ));
            d.close();
        });
    }
    let scroll = gtk::ScrolledWindow::builder()
        .child(&body)
        .propagate_natural_height(true)
        .max_content_height(680)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build();
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&adw::HeaderBar::new());
    tv.set_content(Some(&scroll));
    dialog.set_child(Some(&tv));
    dialog.present(parent().as_ref());
}

/// The captions from 08c are display copy, not an image or package manager lookup.
pub(crate) fn distribution_caption(distro: &Distro) -> (char, &'static str) {
    match distro.title {
        "Ubuntu 26.04 LTS" => ('U', "apt · long-term support"),
        "Fedora 45" => ('F', "dnf · Alder’s own base"),
        "Arch Linux" => ('A', "pacman · rolling"),
        "Debian 13" => ('D', "apt · stable"),
        "openSUSE Tumbleweed" => ('S', "zypper · rolling"),
        "Alpine 3.21" => ('A', "apk"),
        title => (title.chars().next().unwrap_or('?'), distro.image),
    }
}

fn sheet_icon(name: &str) -> gtk::Image {
    gtk::Image::builder()
        .icon_name(name)
        .accessible_role(gtk::AccessibleRole::Presentation)
        .pixel_size(14)
        .build()
}

fn selection_tick() -> gtk::Image {
    let tick = sheet_icon("check-symbolic");
    tick.add_css_class("groves-tick");
    tick
}

fn distribution_card(distro: &Distro) -> gtk::CheckButton {
    let (letter, caption) = distribution_caption(distro);
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    let tile = crate::ui::widgets::tile_widget(letter, distro.tile, "");
    tile.set_margin_end(8);
    content.append(&tile);
    let words = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(2)
        .valign(gtk::Align::Center)
        .hexpand(true)
        .build();
    for (text, class) in [
        (distro.title, "groves-distribution-title"),
        (caption, "groves-distribution-caption"),
    ] {
        let label = gtk::Label::builder()
            .label(text)
            .xalign(0.0)
            .wrap(true)
            .build();
        label.add_css_class(class);
        words.append(&label);
    }
    content.append(&words);
    let tick = selection_tick();
    tick.set_valign(gtk::Align::Start);
    content.append(&tick);
    let check = gtk::CheckButton::builder()
        .accessible_role(gtk::AccessibleRole::Radio)
        .tooltip_text(distro.image)
        .hexpand(true)
        .child(&content)
        .build();
    check.add_css_class("groves-distribution");
    check.update_property(&[
        gtk::accessible::Property::Label(distro.title),
        gtk::accessible::Property::Description(&format!("{caption}. {}", distro.image)),
    ]);
    check
}

fn distribution_picker(
    choice: &Rc<RefCell<usize>>,
    initial_name: &str,
    name_row: &gtk::Entry,
    other_row: &adw::EntryRow,
    selected_image: &gtk::Label,
) -> (adw::PreferencesGroup, Option<gtk::CheckButton>) {
    let distros = adw::PreferencesGroup::builder()
        .title("Distribution")
        .build();
    // Keep the custom entry below its radio. PreferencesGroup places rows before non-row widgets.
    let custom = adw::PreferencesGroup::builder().margin_top(8).build();
    custom.add(other_row);
    other_row.set_visible(false);
    other_row
        .bind_property("visible", &custom, "visible")
        .sync_create()
        .build();
    let grid = adw::WrapBox::builder()
        .child_spacing(8)
        .line_spacing(8)
        .line_homogeneous(true)
        .build();
    let widths = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
    let custom_label = "Use another image…";
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    content.append(&sheet_icon("layers-symbolic"));
    content.append(&gtk::Label::new(Some(custom_label)));
    content.append(&selection_tick());
    // The radio spans every column so Down from any bottom card reaches it.
    let other = gtk::CheckButton::builder()
        .accessible_role(gtk::AccessibleRole::Radio)
        .child(&content)
        .tooltip_text("Any image from a registry")
        .margin_top(8)
        .build();
    other.add_css_class("groves-other-image");
    other.update_property(&[gtk::accessible::Property::Label(custom_label)]);
    let mut selected = None;
    let initial = *choice.borrow();
    for (n, d) in CURATED.into_iter().enumerate() {
        let check = distribution_card(&d);
        widths.add_widget(&check);
        check.set_group(Some(&other));
        if n == initial {
            check.set_active(true);
            name_row.set_text(initial_name);
            selected_image.set_label(d.image);
            selected = Some(check.clone());
        }
        let selected_image = selected_image.clone();
        let choice = choice.clone();
        let name_row = name_row.clone();
        let other_row = other_row.clone();
        check.connect_toggled(move |c| {
            if c.is_active() {
                *choice.borrow_mut() = n;
                selected_image.set_label(d.image);
                other_row.set_visible(false);
                if name_row.text().is_empty() {
                    name_row.set_text(d.suggested);
                }
            }
        });
        grid.append(&check);
    }
    distros.add(&grid);
    {
        let selected_image = selected_image.clone();
        let choice = choice.clone();
        let other_row = other_row.clone();
        other.connect_toggled(move |c| {
            selected_image.set_visible(!c.is_active());
            if c.is_active() {
                *choice.borrow_mut() = CURATED.len();
                other_row.set_visible(true);
                other_row.grab_focus();
            }
        });
    }
    distros.add(&other);
    distros.add(&custom);
    (distros, selected)
}

// GTK scrolls to the text cursor alone. Reveal the whole Name group (including
// the shared validation message) on focus and when wrapping changes its height.
fn keep_validation_visible(
    field: &impl IsA<gtk::Widget>,
    name: &adw::PreferencesGroup,
    viewport: &gtk::Viewport,
) {
    let focus = gtk::EventControllerFocus::new();
    let reveal = {
        let focus = focus.downgrade();
        let name = name.downgrade();
        let viewport = viewport.downgrade();
        move || {
            if !focus.upgrade().is_some_and(|f| f.contains_focus()) {
                return;
            }
            if let (Some(name), Some(viewport)) = (name.upgrade(), viewport.upgrade()) {
                viewport.scroll_to(&name, None);
            }
        }
    };
    // Let the viewport finish its own focus handling first.
    let on_enter = reveal.clone();
    focus.connect_enter(move |_| {
        glib::idle_add_local_once(on_enter.clone());
    });
    field.add_controller(focus);
    if let Some(adjustment) = viewport.vadjustment() {
        adjustment.connect_changed(move |_| reveal());
    }
}

/// Optional pre-fill for Groves' New grove sheet (#1085).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewGrovePrefill {
    /// Curated distribution index (`0..CURATED.len()`).
    pub preset: Option<usize>,
    /// Optional validated suggested grove name (e.g. `"work"` from Terminal 16g).
    pub suggested_name: Option<GroveName>,
}

impl NewGrovePrefill {
    /// Pre-fill from an in-app starter button or plain "New grove".
    #[must_use]
    pub const fn from_preset(preset: Option<usize>) -> Self {
        Self {
            preset,
            suggested_name: None,
        }
    }

    /// Pre-fill from a validated [`alder_apps::door::NewGroveDraft`] handoff.
    #[must_use]
    pub fn from_draft(draft: &alder_apps::door::NewGroveDraft) -> Self {
        Self {
            preset: Some(draft.distro.curated_index()),
            suggested_name: draft.suggested_name.clone(),
        }
    }
}

/// Initial state of the New grove sheet decided purely inside Groves from the pre-fill and the
/// live roster (confirmation, collision detection, and default selection stay inside Groves).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NewGroveInitial {
    pub distro_index: usize,
    pub name: String,
    pub default_for_tabs: bool,
    pub problem: String,
    pub can_create: bool,
}

/// Validate the current New grove sheet fields against the existing grove names.
pub(crate) fn validate_new_grove_inputs(
    name_text: &str,
    choice_idx: usize,
    custom_image: &str,
    taken: &[String],
) -> (String, Option<(GroveName, ImageRef)>) {
    let name = GroveName::parse(name_text);
    let image_text = match CURATED.get(choice_idx) {
        Some(d) => d.image.to_owned(),
        None => custom_image.trim().to_owned(),
    };
    let image = ImageRef::parse(&image_text);
    let mut problem = String::new();
    match (&name, &image) {
        (Err(e), _) => problem = format!("The name: {e}."),
        (Ok(n), _) if taken.iter().any(|t| t == n.as_str()) => {
            problem = format!("There is already a grove called {n}.");
        }
        (_, Err(e)) => problem = format!("The image: {e}."),
        _ => {}
    }
    if name_text.is_empty() {
        problem.clear();
    }
    let ok = problem.is_empty() && !name_text.is_empty();
    let validated = if ok { name.ok().zip(image.ok()) } else { None };
    (problem, validated)
}

/// Resolve initial distribution selection, suggested name, default-for-tabs switch, and
/// collision state for the New grove sheet.
pub(crate) fn initial_new_grove_state(
    prefill: &NewGrovePrefill,
    taken: &[String],
    has_default: bool,
) -> NewGroveInitial {
    let distro_index = prefill.preset.filter(|&i| i < CURATED.len()).unwrap_or(0);
    let name = prefill.suggested_name.as_ref().map_or_else(
        || CURATED[distro_index].suggested.to_owned(),
        |n| n.as_str().to_owned(),
    );
    // Only pre-select "Make it the default for new terminal tabs" when no grove and no default
    // exist yet; never steal an existing default.
    let default_for_tabs = taken.is_empty() && !has_default;
    let (problem, validated) = validate_new_grove_inputs(&name, distro_index, "", taken);
    NewGroveInitial {
        distro_index,
        name,
        default_for_tabs,
        problem,
        can_create: validated.is_some(),
    }
}

/// New grove: one dialog, three parts: a distribution, a name, four options.
pub fn new_grove(
    tx: &Sender<Msg>,
    prefill: NewGrovePrefill,
    taken: Vec<String>,
    has_default: bool,
) {
    let dialog = new_grove_sheet(tx.clone(), prefill, taken, has_default);
    dialog.present(parent().as_ref());
}

fn new_grove_sheet(
    tx: Sender<Msg>,
    prefill: NewGrovePrefill,
    taken: Vec<String>,
    has_default: bool,
) -> adw::Dialog {
    let initial = initial_new_grove_state(&prefill, &taken, has_default);
    let dialog = adw::Dialog::builder()
        .title("New grove")
        .content_width(760)
        .build();
    dialog.add_css_class("groves-new");
    let body = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(16)
        .margin_start(28)
        .margin_end(28)
        .margin_bottom(6)
        .build();
    let intro = gtk::Label::builder()
        .label("A grove is its own Linux, such as Ubuntu, Fedora or Arch, with its own packages and tools.")
        .wrap(true)
        .xalign(0.0)
        .build();
    intro.add_css_class("groves-muted");
    intro.set_margin_bottom(4);
    body.append(&intro);

    // 1. Distribution.
    let choice: Rc<RefCell<usize>> = Rc::new(RefCell::new(initial.distro_index));
    let name_row = gtk::Entry::builder().width_request(260).build();
    let other_row = adw::EntryRow::builder()
        .title("Image, for example docker.io/library/debian:13")
        .build();
    // Never insert a hyphen into a registry reference when the footer wraps.
    let attributes = gtk::pango::AttrList::new();
    attributes.insert(gtk::pango::AttrInt::new_insert_hyphens(false));
    let selected_image = gtk::Label::builder()
        .xalign(0.0)
        .attributes(&attributes)
        .hexpand(true)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::Char)
        .build();
    selected_image.add_css_class("mono");
    selected_image.add_css_class("groves-mono");
    selected_image.add_css_class("groves-muted");
    let (distros, selected) = distribution_picker(
        &choice,
        &initial.name,
        &name_row,
        &other_row,
        &selected_image,
    );
    body.append(&distros);

    // 2. Name.
    let name = adw::PreferencesGroup::builder().title("Name").build();
    let name_line = adw::WrapBox::builder()
        .child_spacing(14)
        .line_spacing(6)
        .build();
    name_line.append(&name_row);
    let hint = gtk::Label::builder()
        .label("Lower-case letters, digits and hyphens. It is also the container's name.")
        .wrap(true)
        .xalign(0.0)
        .hexpand(true)
        .build();
    hint.add_css_class("groves-name-hint");
    name_row.update_property(&[
        gtk::accessible::Property::Label(&name.title()),
        gtk::accessible::Property::Description(&hint.text()),
    ]);
    name_line.append(&hint);
    name.add(&name_line);
    let error = gtk::Label::builder()
        .xalign(0.0)
        .margin_top(6)
        .margin_bottom(6)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .build();
    error.add_css_class("error");
    name.add(&error);
    body.append(&name);

    // 3. Options.
    let options = adw::PreferencesGroup::builder().title("Options").build();
    let own_home = adw::SwitchRow::builder()
        .title("Its own home")
        .active(true)
        .build();
    let projects = adw::SwitchRow::builder()
        .title("Share Projects")
        .subtitle("<tt>~/Projects</tt> is the same folder in every grove")
        .active(true)
        .build();
    let default = adw::SwitchRow::builder()
        .title("Make it the default for new terminal tabs")
        .active(initial.default_for_tabs)
        .build();
    default.add_css_class("groves-default-tabs");
    let limit = adw::SwitchRow::builder()
        .title("Limit resources")
        .subtitle("Off: the grove may use the whole computer")
        .active(false)
        .build();
    let cpu = adw::SpinRow::with_range(1.0, 64.0, 1.0);
    cpu.set_title("CPU cores");
    cpu.set_value(4.0);
    cpu.set_visible(false);
    let mem = adw::SpinRow::with_range(1.0, 256.0, 1.0);
    mem.set_title("Memory (GB)");
    mem.set_value(8.0);
    mem.set_visible(false);
    {
        let cpu = cpu.clone();
        let mem = mem.clone();
        limit.connect_active_notify(move |s| {
            cpu.set_visible(s.is_active());
            mem.set_visible(s.is_active());
        });
    }
    {
        let projects = projects.clone();
        own_home.connect_active_notify(move |s| projects.set_sensitive(s.is_active()));
    }
    options.add(&own_home);
    options.add(&projects);
    options.add(&default);
    options.add(&limit);
    options.add(&cpu);
    options.add(&mem);
    body.append(&options);

    // Actions.
    let buttons = gtk::Box::builder()
        .spacing(8)
        .margin_start(28)
        .margin_end(28)
        .margin_bottom(22)
        .margin_top(12)
        .build();
    let download = sheet_icon("download-symbolic");
    download.add_css_class("groves-muted");
    selected_image
        .bind_property("visible", &download, "visible")
        .sync_create()
        .build();
    let source = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    source.set_hexpand(true);
    source.append(&download);
    source.append(&selected_image);
    buttons.append(&source);
    let cancel = gtk::Button::with_label("Cancel");
    let create = gtk::Button::with_label("Create grove");
    cancel.add_css_class("alder-btn");
    create.add_css_class("alder-btn");
    create.add_css_class("primary");
    create.add_css_class("suggested-action");
    create.set_valign(gtk::Align::Center);
    cancel.set_valign(gtk::Align::Center);
    buttons.append(&cancel);
    buttons.append(&create);

    // Live validation.
    // The entries and Create own signal handlers which call this closure. Do
    // not retain the sheet (or the draft image name) after it is dismissed.
    let validate = {
        let name_row = name_row.downgrade();
        let other = other_row.downgrade();
        let choice = choice.clone();
        let error = error.downgrade();
        let create = create.downgrade();
        let own_home = own_home.downgrade();
        move || -> Option<(GroveName, ImageRef)> {
            let name_row = name_row.upgrade()?;
            let other = other.upgrade()?;
            let error = error.upgrade()?;
            let create = create.upgrade()?;
            let name_text = name_row.text().to_string();
            let idx = *choice.borrow();
            let custom_text = other.text().to_string();
            let (problem, validated) =
                validate_new_grove_inputs(&name_text, idx, &custom_text, &taken);
            error.set_label(&problem);
            error.set_visible(!problem.is_empty());
            let ok = validated.is_some();
            create.set_sensitive(ok);
            if let Some(home) = own_home.upgrade() {
                match &validated {
                    Some((n, _)) if home.is_active() => {
                        let name = glib::markup_escape_text(n.as_str());
                        home.set_subtitle(&format!(
                            "<tt>~/Groves/{name}</tt>, kept apart from your home"
                        ));
                    }
                    _ if home.is_active() => home.set_subtitle("Kept apart from your home"),
                    _ => home.set_subtitle("Shares your home on this computer"),
                }
            }
            validated
        }
    };
    let validate = Rc::new(validate);
    {
        let v = validate.clone();
        own_home.connect_active_notify(move |_| {
            v();
        });
        let v = validate.clone();
        name_row.connect_changed(move |_| {
            v();
        });
        let v = validate.clone();
        other_row.connect_changed(move |_| {
            v();
        });
        // Switching image sources changes the value to validate even without an edit.
        let v = validate.clone();
        other_row.connect_visible_notify(move |_| {
            v();
        });
    }
    validate();
    {
        let dialog = dialog.downgrade();
        cancel.connect_clicked(move |_| {
            if let Some(d) = dialog.upgrade() {
                d.close();
            }
        });
    }
    {
        let dialog = dialog.downgrade();
        let v = validate.clone();
        create.connect_clicked(move |_| {
            let Some(d) = dialog.upgrade() else { return };
            if let Some((name, image)) = v() {
                let options = Options {
                    own_home: own_home.is_active(),
                    share_projects: own_home.is_active() && projects.is_active(),
                    default_for_tabs: default.is_active(),
                    cpu_limit: limit.is_active().then(|| cpu.value() as u32),
                    memory_limit: limit
                        .is_active()
                        .then(|| (mem.value() as u64).saturating_mul(1_000_000_000)),
                };
                tx.emit(Msg::Create(CreateRequest {
                    name,
                    image,
                    options,
                }));
                d.close();
            }
        });
    }
    let viewport = gtk::Viewport::builder().child(&body).build();
    let scroll = gtk::ScrolledWindow::builder()
        .child(&viewport)
        .propagate_natural_height(true)
        .max_content_height(760)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build();
    keep_validation_visible(&name_row, &name, &viewport);
    keep_validation_visible(&other_row, &name, &viewport);
    let tv = adw::ToolbarView::new();
    let header = adw::HeaderBar::builder().show_title(false).build();
    let title = gtk::Label::new(Some(&dialog.title()));
    title.add_css_class("groves-new-title");
    header.pack_start(&title);
    tv.add_top_bar(&header);
    tv.set_content(Some(&scroll));
    tv.add_bottom_bar(&buttons);
    dialog.set_child(Some(&tv));
    dialog.set_default_widget(Some(&create));
    dialog.set_focus(selected.as_ref());
    dialog
}

/// Delete: removes the container; Projects are never touched; the grove's own
/// home is kept unless the user asks for the Trash, a second, separate consent.
pub fn confirm_delete(tx: &Sender<Msg>, def: &Definition) {
    let dialog = adw::AlertDialog::builder()
        .heading(format!("Delete {}?", def.name))
        .body("This removes the grove's packages and settings. Projects are never touched.")
        .build();
    let trash = gtk::CheckButton::with_label("Also move its home to the Trash");
    trash.set_visible(def.options.own_home && !def.adopted);
    dialog.set_extra_child(Some(&trash));
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("delete", "Delete grove");
    dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    let tx = tx.clone();
    let id = def.id.clone();
    dialog.connect_response(None, move |_, response| {
        if response == "delete" {
            tx.emit(Msg::ConfirmDelete(id.clone(), trash.is_active()));
        }
    });
    dialog.present(parent().as_ref());
}

/// Reset: says what goes and what stays, via the kit's confirmation dialog.
pub fn confirm_reset(tx: &Sender<Msg>, def: &Definition) {
    let Some(host) = parent() else { return };
    let (Some(confirm), Some(cancel)) = (
        confirm_action("reset", "Reset", Emphasis::Danger),
        confirm_action("cancel", "Cancel", Emphasis::Plain),
    ) else {
        return;
    };
    let Ok(view) = Confirm::new(
        Text::new(format!("Reset {}?", def.name)),
        Text::new(format!(
            "This rebuilds {} from its base image, {}.\n\nGone: installed packages and system changes.\nKept: its home, Projects, its name and its options.",
            def.name,
            def.image.short()
        )),
        confirm,
        cancel,
    ) else {
        return;
    };
    let tx = tx.clone();
    let id = def.id.clone();
    alder_ui::dialogs::present_confirm(&host, &view, move |answer| {
        if answer.as_str() == "reset" {
            tx.emit(Msg::ConfirmReset(id.clone()));
        }
    });
}

/// Copy for the first-time "Set up VS Code for groves?" consent dialog.
///
/// Native VS Code reaches host Podman directly via `podman-docker` (`need.shim == false`), so
/// only Microsoft's Dev Containers extension is mentioned. The Flatpak fallback (`need.shim ==
/// true`) also explains the host Podman helper.
pub(crate) fn code_setup_body(need: groves_backend::engine::VscodeNeed) -> &'static str {
    if need.shim {
        "VS Code reaches a grove through Microsoft's Dev Containers extension. Groves will install it into VS Code from the Visual Studio Marketplace, and give VS Code a small helper that passes its container commands to Podman.\n\nThis is done once. Nothing in your VS Code settings changes. VS Code will also ask once whether to trust the container; that is its own question, and \"Got It\" answers it."
    } else {
        "VS Code reaches a grove through Microsoft's Dev Containers extension. Groves will install it into VS Code from the Visual Studio Marketplace.\n\nThis is done once. Nothing in your VS Code settings changes. VS Code will also ask once whether to trust the container; that is its own question, and \"Got It\" answers it."
    }
}

/// Open in VS Code, the first time: says what will be set up, and that it comes from Microsoft.
pub fn confirm_code_setup(
    tx: &Sender<Msg>,
    id: groves_kernel::GroveId,
    need: groves_backend::engine::VscodeNeed,
) {
    let Some(host) = parent() else { return };
    let (Some(confirm), Some(cancel)) = (
        confirm_action("install", "Set up and open", Emphasis::Primary),
        confirm_action("cancel", "Cancel", Emphasis::Plain),
    ) else {
        return;
    };
    let Ok(view) = Confirm::new(
        Text::new("Set up VS Code for groves?"),
        Text::new(code_setup_body(need)),
        confirm,
        cancel,
    ) else {
        return;
    };
    let tx = tx.clone();
    alder_ui::dialogs::present_confirm(&host, &view, move |answer| {
        if answer.as_str() == "install" {
            tx.emit(Msg::CodeSetupConfirmed(id.clone()));
        }
    });
}

/// The package manager's output so far.
pub fn show_log(name: &str, log: &str) {
    let dialog = adw::Dialog::builder()
        .title(format!("Update log: {name}"))
        .content_width(720)
        .content_height(480)
        .build();
    let view = gtk::TextView::builder()
        .editable(false)
        .monospace(true)
        .left_margin(12)
        .right_margin(12)
        .top_margin(8)
        .build();
    view.buffer().set_text(if log.is_empty() {
        "No output yet."
    } else {
        log
    });
    let scroll = gtk::ScrolledWindow::builder().child(&view).build();
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&adw::HeaderBar::new());
    tv.set_content(Some(&scroll));
    dialog.set_child(Some(&tv));
    dialog.present(parent().as_ref());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_setup_copy_omits_podman_helper_when_no_shim_needed() {
        let native = code_setup_body(groves_backend::engine::VscodeNeed {
            extension: true,
            shim: false,
        });
        assert!(native.contains("Dev Containers extension"));
        assert!(!native.contains("Podman"));
        assert!(!native.contains("helper"));

        let flatpak = code_setup_body(groves_backend::engine::VscodeNeed {
            extension: true,
            shim: true,
        });
        assert!(flatpak.contains("Dev Containers extension"));
        assert!(flatpak.contains("Podman"));
    }

    #[test]
    fn distribution_captions_follow_the_catalogue_not_the_mockup_order() {
        let captions = CURATED.map(|d| distribution_caption(&d));
        assert_eq!(
            captions,
            [
                ('U', "apt · long-term support"),
                ('F', "dnf · Alder’s own base"),
                ('A', "pacman · rolling"),
                ('D', "apt · stable"),
                ('S', "zypper · rolling"),
                ('A', "apk"),
            ]
        );
        let unknown = Distro {
            title: "Example",
            ..CURATED[0]
        };
        assert_eq!(distribution_caption(&unknown), ('E', unknown.image));
    }

    fn descendants<T: IsA<gtk::Widget>>(root: &gtk::Widget) -> Vec<T> {
        let mut found = Vec::new();
        let mut next = root.first_child();
        while let Some(child) = next {
            next = child.next_sibling();
            if let Some(item) = child.downcast_ref::<T>() {
                found.push(item.clone());
            } else {
                found.extend(descendants::<T>(&child));
            }
        }
        found
    }

    #[test]
    fn first_run_handoff_prefill_handles_distros_default_and_work_collision() {
        use alder_apps::door::{NewGroveDraft, StarterDistro};

        // First run (no existing groves): Fedora + "work" selects Fedora, enables Create, and
        // marks it default for new terminal tabs.
        let draft =
            NewGroveDraft::new(StarterDistro::Fedora).with_name(GroveName::parse("work").unwrap());
        let first = initial_new_grove_state(&NewGrovePrefill::from_draft(&draft), &[], false);
        assert_eq!(CURATED[first.distro_index].title, "Fedora 45");
        assert_eq!(first.name, "work");
        assert!(first.default_for_tabs);
        assert!(first.can_create);
        assert!(first.problem.is_empty());

        // Existing "work" grove collision: pre-fills "work" but blocks Create with a clear error,
        // and never steals default selection.
        let collision = initial_new_grove_state(
            &NewGrovePrefill::from_draft(&draft),
            &["work".to_owned()],
            true,
        );
        assert_eq!(CURATED[collision.distro_index].title, "Fedora 45");
        assert_eq!(collision.name, "work");
        assert!(!collision.can_create);
        assert_eq!(collision.problem, "There is already a grove called work.");
        assert!(!collision.default_for_tabs);

        // Existing other grove without collision: allows Create but does not steal default.
        let second = initial_new_grove_state(
            &NewGrovePrefill::from_draft(&draft),
            &["rust".to_owned()],
            true,
        );
        assert!(second.can_create);
        assert!(!second.default_for_tabs);

        // Arch without suggested name falls back to Arch's curated suggestion ("sandbox").
        let arch = initial_new_grove_state(
            &NewGrovePrefill::from_draft(&NewGroveDraft::new(StarterDistro::Arch)),
            &[],
            false,
        );
        assert_eq!(CURATED[arch.distro_index].title, "Arch Linux");
        assert_eq!(arch.name, "sandbox");

        // Out-of-range preset clamps safely to 0 (Ubuntu).
        let clamped = initial_new_grove_state(&NewGrovePrefill::from_preset(Some(99)), &[], false);
        assert_eq!(clamped.distro_index, 0);
    }

    #[test]
    #[ignore = "requires a disposable GTK display with GTK_A11Y=test"]
    fn distribution_radios_keep_identity_name_and_custom_validation() {
        adw::init().unwrap();
        let (tx, _rx) = crate::ui::channel::channel();
        let sheet = new_grove_sheet(
            tx,
            NewGrovePrefill::from_preset(Some(1)),
            vec!["work".into()],
            false,
        );
        let root = sheet.child().unwrap();
        let create = sheet.default_widget().unwrap();
        let radios = descendants::<gtk::CheckButton>(&root);
        assert_eq!(radios.len(), CURATED.len() + 1);
        let (other, cards) = radios.split_last().unwrap();
        assert!(gtk::test_accessible_has_role(
            other,
            gtk::AccessibleRole::Radio
        ));
        assert!(gtk::test_accessible_has_property(
            other,
            gtk::AccessibleProperty::Label
        ));
        let fields = descendants::<adw::EntryRow>(&root);
        let name = descendants::<gtk::Entry>(&root).into_iter().next().unwrap();
        assert!(gtk::test_accessible_has_property(
            &name,
            gtk::AccessibleProperty::Label
        ));
        assert!(gtk::test_accessible_has_property(
            &name,
            gtk::AccessibleProperty::Description
        ));
        let home = descendants::<adw::SwitchRow>(&root)
            .into_iter()
            .find(|row| row.title() == "Its own home")
            .unwrap();
        let image = fields
            .iter()
            .find(|row| row.title().starts_with("Image"))
            .unwrap();
        let footer = descendants::<gtk::Label>(&root)
            .into_iter()
            .find(|l| l.has_css_class("groves-mono"))
            .unwrap();
        assert!(cards[1].is_active());
        assert_eq!(name.text(), CURATED[1].suggested);
        assert_eq!(footer.text(), CURATED[1].image);
        assert!(home.subtitle().unwrap().contains("~/Groves/rust"));
        for invalid in ["work", "not/a/name", ""] {
            name.set_text(invalid);
            assert!(!create.is_sensitive());
            assert!(!home.subtitle().unwrap().contains("~/Groves/"));
        }
        name.set_text("sample");
        home.set_active(false);
        assert_eq!(
            home.subtitle().as_deref(),
            Some("Shares your home on this computer")
        );
        home.set_active(true);
        assert!(home.subtitle().unwrap().contains("~/Groves/sample"));
        for (card, distro) in cards.iter().zip(CURATED) {
            assert!(gtk::test_accessible_has_role(
                card,
                gtk::AccessibleRole::Radio
            ));
            assert!(gtk::test_accessible_has_property(
                card,
                gtk::AccessibleProperty::Label
            ));
            assert!(gtk::test_accessible_has_property(
                card,
                gtk::AccessibleProperty::Description
            ));
            assert_eq!(card.tooltip_text().as_deref(), Some(distro.image));
            card.set_active(true);
            assert_eq!(radios.iter().filter(|b| b.is_active()).count(), 1);
            assert_eq!(footer.text(), distro.image);
            assert_eq!(name.text(), "sample");
            assert!(create.is_sensitive());
        }
        other.set_active(true);
        assert!(image.get_visible());
        assert!(!footer.get_visible());
        assert!(!create.is_sensitive());
        image.set_text("invalid image");
        assert!(!create.is_sensitive());
        cards[0].set_active(true);
        assert!(!image.get_visible());
        assert!(footer.get_visible());
        assert!(create.is_sensitive());
        other.set_active(true);
        assert_eq!(image.text(), "invalid image");
        assert!(!create.is_sensitive());
        image.set_text("example.org/dev:1");
        assert!(create.is_sensitive());
        name.set_text("");
        cards[2].set_active(true);
        assert_eq!(name.text(), CURATED[2].suggested);

        let sheet_ref = sheet.downgrade();
        let draft_ref = image.downgrade();
        drop((name, home, footer, create, fields, radios, root, sheet));
        assert!(sheet_ref.upgrade().is_none());
        assert!(draft_ref.upgrade().is_none());

        // GTK must stay on the same test thread.
        compact_sheet_keeps_validation_in_view();
    }

    fn compact_sheet_keeps_validation_in_view() {
        let window = adw::Window::builder()
            .default_width(420)
            .default_height(720)
            .resizable(false)
            .build();
        let (tx, _rx) = crate::ui::channel::channel();
        let sheet = new_grove_sheet(
            tx,
            NewGrovePrefill::from_preset(Some(1)),
            vec!["work".into()],
            false,
        );
        let root = sheet.child().unwrap();
        let view = &descendants::<gtk::Viewport>(&root)[0];
        let name = &descendants::<gtk::Entry>(&root)[0];
        let image = &descendants::<adw::EntryRow>(&root)[0];
        let error = descendants::<gtk::Label>(&root)
            .into_iter()
            .find(|l| l.has_css_class("error"))
            .unwrap();
        let check = |field: &gtk::Widget, reason: &str| {
            assert!(error.text().contains(reason));
            wait_for_layout(reason, || {
                let Some(visible) = view.compute_bounds(view) else {
                    return false;
                };
                field.state_flags().contains(gtk::StateFlags::FOCUS_WITHIN)
                    && [field, error.upcast_ref()].iter().all(|item| {
                        item.is_mapped()
                            && item.height() > 0
                            && item
                                .compute_bounds(view)
                                .is_some_and(|b| visible.contains_rect(&b))
                    })
            });
        };
        window.present();
        sheet.present(Some(&window));
        wait_for_layout("initial focus", || window.is_active() && view.height() > 0);
        assert!(name.grab_focus());
        name.set_text("bad/name");
        check(name.upcast_ref(), "The name:");
        name.set_text("work");
        check(name.upcast_ref(), "already a grove");
        name.set_text("sample");
        assert!(!error.get_visible());
        let radios = descendants::<gtk::CheckButton>(&root);
        radios.last().unwrap().set_active(true);
        image.set_text("invalid image");
        check(image.upcast_ref(), "The image:");
        image.set_text("example.org/dev:1");
        assert!(!error.get_visible());
        sheet.force_close();
        window.close();
    }

    fn wait_for_layout(reason: &str, ready: impl Fn() -> bool) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while !ready() {
            assert!(
                std::time::Instant::now() < deadline,
                "layout did not settle: {reason}"
            );
            glib::MainContext::default().iteration(false);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
}
