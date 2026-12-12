//! Dialogs. Each only collects a decision; the machine and the engine act on it.

use crate::app::{App, CreateRequest, Msg};
use groves_core::curated::CURATED;
use groves_core::definition::{Definition, Options};
use groves_core::limits::{submit, Submitted};
use groves_kernel::{GroveName, ImageRef};
use relm4::adw::prelude::*;
use relm4::prelude::*;
use relm4::{adw, gtk};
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

/// Change limits: a cap on cores and on memory, each optional.
///
/// A memory limit below what a running grove uses would get it killed by the kernel, so the
/// sheet says so plainly and asks a second time ([`groves_core::limits::submit`]); it never
/// kills silently (#655). `used` is the grove's memory in use now, `None` when unknown.
pub fn change_limits(
    sender: &ComponentSender<App>,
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
    let tx = sender.input_sender().clone();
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
pub fn confirm_limits(
    tx: &relm4::Sender<Msg>,
    ask: &LimitsAsk,
    warning: groves_core::limits::Warning,
) {
    let LimitsAsk {
        id,
        name,
        cpu,
        mem,
        running,
        used,
    } = ask.clone();
    let sure = adw::AlertDialog::builder()
        .heading(format!("Set this limit and stop {name}?"))
        .body(warning.message())
        .build();
    sure.add_response("cancel", "Cancel");
    sure.add_response("confirm", "Set limit and stop it");
    sure.set_response_appearance("confirm", adw::ResponseAppearance::Destructive);
    sure.set_default_response(Some("cancel"));
    sure.set_close_response("cancel");
    let tx = tx.clone();
    sure.connect_response(None, move |_, response| {
        if response == "confirm" {
            let send = |cpu, mem| tx.emit(Msg::ChangeLimits(id.clone(), cpu, mem));
            submit(running, used, cpu, mem, true, send);
        }
    });
    sure.present(parent().as_ref());
}

/// Export: the apps installed in the grove, then a command by name. Apps that
/// are already exported are shown ticked and cannot be exported twice.
pub fn export(
    sender: &ComponentSender<App>,
    def: &Definition,
    apps: Vec<groves_core::export::App>,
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
    let chosen: Rc<RefCell<Vec<groves_core::export::App>>> = Rc::default();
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
        let tx = sender.input_sender().clone();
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

/// New grove: one dialog, three parts: a distribution, a name, four options.
pub fn new_grove(sender: &ComponentSender<App>, preset: Option<usize>, taken: Vec<String>) {
    let dialog = adw::Dialog::builder()
        .title("New grove")
        .content_width(560)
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
        .label("A grove is its own Linux, such as Ubuntu, Fedora or Arch, with its own packages and tools.")
        .wrap(true)
        .xalign(0.0)
        .build();
    intro.add_css_class("groves-muted");
    body.append(&intro);

    // 1. Distribution.
    let choice: Rc<RefCell<usize>> = Rc::new(RefCell::new(preset.unwrap_or(0)));
    let distros = adw::PreferencesGroup::builder()
        .title("Distribution")
        .build();
    let name_row = adw::EntryRow::builder().title("Name").build();
    let other_row = adw::EntryRow::builder()
        .title("Image, for example docker.io/library/debian:13")
        .build();
    other_row.set_visible(false);
    let mut first: Option<gtk::CheckButton> = None;
    let rows_count = CURATED.len();
    for (n, d) in CURATED.iter().enumerate() {
        let row = adw::ActionRow::builder()
            .title(d.title)
            .subtitle(d.image)
            .activatable(true)
            .build();
        row.add_css_class("property");
        let check = gtk::CheckButton::new();
        if let Some(f) = &first {
            check.set_group(Some(f));
        } else {
            first = Some(check.clone());
        }
        check.set_active(n == preset.unwrap_or(0));
        row.add_prefix(&check);
        row.set_activatable_widget(Some(&check));
        let choice = choice.clone();
        let name_row = name_row.clone();
        let other = other_row.clone();
        let suggested = d.suggested;
        check.connect_toggled(move |c| {
            if c.is_active() {
                *choice.borrow_mut() = n;
                other.set_visible(false);
                if name_row.text().is_empty() {
                    name_row.set_text(suggested);
                }
            }
        });
        distros.add(&row);
    }
    let use_other = adw::ActionRow::builder()
        .title("Use another image…")
        .subtitle("Any image from a registry")
        .activatable(true)
        .build();
    let check = gtk::CheckButton::new();
    if let Some(f) = &first {
        check.set_group(Some(f));
    }
    use_other.add_prefix(&check);
    use_other.set_activatable_widget(Some(&check));
    {
        let choice = choice.clone();
        let other = other_row.clone();
        check.connect_toggled(move |c| {
            if c.is_active() {
                *choice.borrow_mut() = rows_count;
                other.set_visible(true);
                other.grab_focus();
            }
        });
    }
    distros.add(&use_other);
    distros.add(&other_row);
    body.append(&distros);
    if let Some(n) = preset {
        if let Some(d) = CURATED.get(n) {
            name_row.set_text(d.suggested);
        }
    } else if let Some(d) = CURATED.first() {
        name_row.set_text(d.suggested);
    }

    // 2. Name.
    let name_group = adw::PreferencesGroup::builder()
        .title("Name")
        .description("Lower-case letters, digits and hyphens. It is also the container's name.")
        .build();
    name_group.add(&name_row);
    body.append(&name_group);

    // 3. Options.
    let options = adw::PreferencesGroup::builder().title("Options").build();
    let own_home = adw::SwitchRow::builder()
        .title("Its own home")
        .subtitle("~/Groves/<name>, kept apart from your home")
        .active(true)
        .build();
    let projects = adw::SwitchRow::builder()
        .title("Share Projects")
        .subtitle("~/Projects is the same folder in every grove")
        .active(true)
        .build();
    let default = adw::SwitchRow::builder()
        .title("Make it the default for new terminal tabs")
        .active(false)
        .build();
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
    let error = gtk::Label::builder().xalign(0.0).wrap(true).build();
    error.add_css_class("error");
    body.append(&error);
    let buttons = gtk::Box::builder()
        .spacing(8)
        .halign(gtk::Align::End)
        .build();
    let cancel = gtk::Button::with_label("Cancel");
    let create = gtk::Button::with_label("Create grove");
    create.add_css_class("suggested-action");
    buttons.append(&cancel);
    buttons.append(&create);
    body.append(&buttons);

    // Live validation.
    let validate = {
        let name_row = name_row.clone();
        let other = other_row.clone();
        let choice = choice.clone();
        let error = error.clone();
        let create = create.clone();
        move || -> Option<(GroveName, ImageRef)> {
            let name_text = name_row.text().to_string();
            let name = GroveName::parse(&name_text);
            let image_text = match CURATED.get(*choice.borrow()) {
                Some(d) => d.image.to_owned(),
                None => other.text().trim().to_owned(),
            };
            let image = ImageRef::parse(&image_text);
            let mut problem = String::new();
            match (&name, &image) {
                (Err(e), _) => problem = format!("The name: {e}."),
                (Ok(n), _) if taken.iter().any(|t| t == n.as_str()) => {
                    problem = format!("There is already a grove called {n}.")
                }
                (_, Err(e)) => problem = format!("The image: {e}."),
                _ => {}
            }
            if name_text.is_empty() {
                problem.clear();
            }
            error.set_label(&problem);
            let ok = problem.is_empty() && !name_text.is_empty();
            create.set_sensitive(ok);
            if ok {
                name.ok().zip(image.ok())
            } else {
                None
            }
        }
    };
    let validate = Rc::new(validate);
    {
        let v = validate.clone();
        name_row.connect_changed(move |_| {
            v();
        });
        let v = validate.clone();
        other_row.connect_changed(move |_| {
            v();
        });
    }
    validate();
    {
        let d = dialog.clone();
        cancel.connect_clicked(move |_| {
            d.close();
        });
    }
    {
        let d = dialog.clone();
        let tx = sender.input_sender().clone();
        let v = validate.clone();
        create.connect_clicked(move |_| {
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
    let scroll = gtk::ScrolledWindow::builder()
        .child(&body)
        .propagate_natural_height(true)
        .max_content_height(760)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build();
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&adw::HeaderBar::new());
    tv.set_content(Some(&scroll));
    dialog.set_child(Some(&tv));
    dialog.set_default_widget(Some(&create));
    dialog.present(parent().as_ref());
}

/// Delete: removes the container; Projects are never touched; the grove's own
/// home is kept unless the user asks for the Trash, a second, separate consent.
pub fn confirm_delete(sender: &ComponentSender<App>, def: &Definition) {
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
    let tx = sender.input_sender().clone();
    let id = def.id.clone();
    dialog.connect_response(None, move |_, response| {
        if response == "delete" {
            tx.emit(Msg::ConfirmDelete(id.clone(), trash.is_active()));
        }
    });
    dialog.present(parent().as_ref());
}

/// Reset: says what goes and what stays.
pub fn confirm_reset(sender: &ComponentSender<App>, def: &Definition) {
    let dialog = adw::AlertDialog::builder()
        .heading(format!("Reset {}?", def.name))
        .body(format!(
            "This rebuilds {} from its base image, {}.\n\nGone: installed packages and system changes.\nKept: its home, Projects, its name and its options.",
            def.name,
            def.image.short()
        ))
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("reset", "Reset");
    dialog.set_response_appearance("reset", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    let tx = sender.input_sender().clone();
    let id = def.id.clone();
    dialog.connect_response(None, move |_, response| {
        if response == "reset" {
            tx.emit(Msg::ConfirmReset(id.clone()));
        }
    });
    dialog.present(parent().as_ref());
}

/// Open in VS Code, the first time: says what will be set up, and that it comes from Microsoft.
pub fn confirm_code_setup(sender: &ComponentSender<App>, id: groves_kernel::GroveId) {
    let dialog = adw::AlertDialog::builder()
        .heading("Set up VS Code for groves?")
        .body(
            "VS Code reaches a grove through Microsoft's Dev Containers extension. Groves will install it into VS Code from the Visual Studio Marketplace, and give VS Code a small helper that passes its container commands to Podman.\n\nThis is done once. Nothing in your VS Code settings changes. VS Code will also ask once whether to trust the container; that is its own question, and \"Got It\" answers it.",
        )
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("install", "Set up and open");
    dialog.set_response_appearance("install", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("install"));
    dialog.set_close_response("cancel");
    let tx = sender.input_sender().clone();
    dialog.connect_response(None, move |_, response| {
        if response == "install" {
            tx.emit(Msg::CodeSetupConfirmed(id.clone()));
        }
    });
    dialog.present(parent().as_ref());
}

/// The package manager's output so far.
pub fn show_log(_sender: &ComponentSender<App>, name: &str, log: &str) {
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
