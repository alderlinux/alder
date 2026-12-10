//! Alder taskbar, Phase 0: a plain GTK 4 layer-shell bar on the bottom edge. One icon per app,
//! marks for running and focused, a click focuses. Fed by KWin's window list; no polling.
//!
//! Not the v3 design (no frost, previews or tray). It exists to prove the window-list route.

use std::cell::RefCell;
use std::rc::Rc;

use alder_kwin::{Event, KwinWindows};
use alder_shell_model::{ClickAction, Desktops, TaskbarItem, WindowList};
use gtk::prelude::*;
use gtk::{gio, glib};
use gtk4 as gtk;
use gtk4_layer_shell::{Edge, Layer, LayerShell};

const BAR_HEIGHT: i32 = 48;

const CSS: &str = "
window.alder-bar { background: #F3F0E8; color: #1D2320; }
button.task { background: transparent; border: none; box-shadow: none; padding: 4px 8px; margin: 0 2px; border-radius: 8px; min-height: 0; min-width: 0; }
button.task:hover { background: rgba(29,35,32,0.08); }
button.task.focused { background: rgba(184,92,42,0.14); }
button.task.attention { background: rgba(183,128,27,0.28); }
.mark { background: #8B9189; border-radius: 2px; min-width: 4px; min-height: 3px; }
.mark.focused { background: #B85C2A; min-width: 14px; }
label.clock { font-weight: 600; margin: 0 14px; }
label.status { color: #963329; margin: 0 14px; }
";

struct App {
    list: WindowList,
    desktops: Desktops,
    kwin: Option<KwinWindows>,
    shown: Vec<TaskbarItem>,
    tasks: gtk::Box,
}

impl App {
    fn apply(&mut self, ev: Event) {
        match ev {
            Event::Window(w) => self.list.apply(w),
            Event::Desktop(d) => self.desktops.apply(d),
        }
    }
}

type Shared = Rc<RefCell<App>>;

fn icon_for(item: &TaskbarItem) -> gtk::Image {
    let app = item.app.as_str();
    // The app's desktop file knows the best icon; the window's own icon name is the fallback.
    let from_desktop = gio_unix::DesktopAppInfo::new(&format!("{app}.desktop"))
        .or_else(|| gio_unix::DesktopAppInfo::new(&format!("{}.desktop", app.to_lowercase())))
        .and_then(|d| gio::prelude::AppInfoExt::icon(&d));
    let img = match (from_desktop, &item.icon) {
        (Some(i), _) => gtk::Image::from_gicon(&i),
        (None, Some(name)) => gtk::Image::from_icon_name(name),
        (None, None) => gtk::Image::from_icon_name(&app.to_lowercase()),
    };
    img.set_pixel_size(28);
    img
}

fn build_button(item: &TaskbarItem, app: &Shared) -> gtk::Button {
    let col = gtk::Box::new(gtk::Orientation::Vertical, 3);
    col.set_halign(gtk::Align::Center);
    col.append(&icon_for(item));
    let marks = gtk::Box::new(gtk::Orientation::Horizontal, 3);
    marks.set_halign(gtk::Align::Center);
    marks.set_height_request(3);
    for _ in 0..item.running_marks() {
        let m = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        m.add_css_class("mark");
        if item.focused.is_some() {
            m.add_css_class("focused");
        }
        marks.append(&m);
    }
    col.append(&marks);
    let b = gtk::Button::new();
    b.set_child(Some(&col));
    b.add_css_class("task");
    if item.focused.is_some() {
        b.add_css_class("focused");
    }
    if item.attention {
        b.add_css_class("attention");
    }
    b.set_tooltip_text(Some(item.app.as_str()));
    let item = item.clone();
    let app = app.clone();
    b.connect_clicked(move |_| {
        let action = item.click();
        eprintln!("click {}: {:?}", item.app, action);
        if let Some(k) = &app.borrow().kwin {
            match action {
                ClickAction::Activate(w) => k.activate(w),
                ClickAction::Minimize(w) => k.minimize(w),
                ClickAction::Launch(_) => {}
            }
        }
    });
    b
}

fn refresh(app: &Shared) {
    let items = app.borrow().list.taskbar(&[]);
    if items == app.borrow().shown {
        return;
    }
    eprintln!(
        "window list: {} windows, {} icons: {}",
        app.borrow().list.len(),
        items.len(),
        items
            .iter()
            .map(|i| format!(
                "{}x{}{}",
                i.app,
                i.windows.len(),
                if i.focused.is_some() { "*" } else { "" }
            ))
            .collect::<Vec<_>>()
            .join(" ")
    );
    let tasks = app.borrow().tasks.clone();
    while let Some(c) = tasks.first_child() {
        tasks.remove(&c);
    }
    for item in &items {
        tasks.append(&build_button(item, app));
    }
    app.borrow_mut().shown = items;
}

fn activate(application: &gtk::Application) {
    let provider = gtk::CssProvider::new();
    provider.load_from_string(CSS);
    let Some(display) = gtk::gdk::Display::default() else {
        eprintln!("no display: is WAYLAND_DISPLAY set?");
        return;
    };
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );

    let window = gtk::ApplicationWindow::new(application);
    window.add_css_class("alder-bar");
    window.init_layer_shell();
    window.set_namespace(Some("alder-taskbar"));
    window.set_layer(Layer::Top);
    for e in [Edge::Left, Edge::Right, Edge::Bottom] {
        window.set_anchor(e, true);
    }
    window.auto_exclusive_zone_enable();
    window.set_default_size(-1, BAR_HEIGHT);
    window.set_height_request(BAR_HEIGHT);

    let tasks = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    tasks.set_halign(gtk::Align::Center);
    let clock = gtk::Label::new(None);
    clock.add_css_class("clock");
    let status = gtk::Label::new(None);
    status.add_css_class("status");

    let overlay = gtk::CenterBox::new();
    overlay.set_start_widget(Some(&status));
    overlay.set_center_widget(Some(&tasks));
    overlay.set_end_widget(Some(&clock));
    window.set_child(Some(&overlay));

    let tick = {
        let clock = clock.clone();
        move || {
            if let Ok(now) = glib::DateTime::now_local() {
                if let Ok(s) = now.format("%H:%M") {
                    clock.set_text(&s);
                }
            }
        }
    };
    tick();
    glib::timeout_add_seconds_local(10, move || {
        tick();
        glib::ControlFlow::Continue
    });

    let app: Shared = Rc::new(RefCell::new(App {
        list: WindowList::new(),
        desktops: Desktops::new(),
        kwin: None,
        shown: vec![],
        tasks,
    }));

    match alder_kwin::connect() {
        Ok(mut k) => {
            eprintln!(
                "window list: bound org_kde_plasma_window_management v{}",
                k.version
            );
            for ev in k.take_events() {
                app.borrow_mut().apply(ev);
            }
            let fd = k.fd();
            app.borrow_mut().kwin = Some(k);
            let a2 = app.clone();
            glib_unix::unix_fd_add_local(
                fd,
                glib::IOCondition::IN | glib::IOCondition::ERR | glib::IOCondition::HUP,
                move |_, cond| {
                    if cond.intersects(glib::IOCondition::ERR | glib::IOCondition::HUP) {
                        eprintln!("compositor connection lost; exiting");
                        std::process::exit(1);
                    }
                    let events = a2.borrow_mut().kwin.as_mut().map(|k| k.dispatch());
                    match events {
                        Some(Ok(evs)) => {
                            for ev in evs {
                                a2.borrow_mut().apply(ev);
                            }
                            refresh(&a2);
                        }
                        Some(Err(e)) => {
                            eprintln!("window list: {e}");
                            std::process::exit(1);
                        }
                        None => {}
                    }
                    glib::ControlFlow::Continue
                },
            );
            refresh(&app);
        }
        Err(e) => {
            eprintln!("window list unavailable: {e}");
            status.set_text("no window list");
        }
    }
    // Keep the state alive for the life of the window: the closure owns it.
    window.connect_destroy(move |_| drop(app.clone()));
    window.present();
}

fn main() -> glib::ExitCode {
    let application = gtk::Application::builder()
        .application_id("org.alder.Taskbar")
        .build();
    application.connect_activate(activate);
    application.run()
}
