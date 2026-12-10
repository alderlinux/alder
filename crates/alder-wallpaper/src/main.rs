//! `alder-wallpaper`: one background layer surface per monitor showing the wallpaper, scaled to
//! cover. KWin draws no wallpaper without Plasma's shell (Phase 0 findings), so the shell does.
//!
//! The picture is `$ALDER_WALLPAPER`, else the image's default: Fen at dawn
//! (`design/assets/wallpapers/fen-dawn.svg`, installed under /usr/share/backgrounds/alder/).
//! If it cannot be loaded the surface is the paper colour from the tokens, never black.

use std::path::PathBuf;

use gtk::prelude::*;
use gtk::{gdk, gio};
use gtk4 as gtk;
use gtk4_layer_shell::{Edge, Layer, LayerShell};

const DEFAULT: &str = "/usr/share/backgrounds/alder/fen-dawn.svg";

fn path() -> PathBuf {
    std::env::var_os("ALDER_WALLPAPER")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT))
}

fn surface(app: &gtk::Application, monitor: &gdk::Monitor, file: &gio::File) {
    let window = gtk::Window::new();
    window.set_application(Some(app));
    window.add_css_class("alder-wallpaper");
    alder_ui::layer_surface(
        &window,
        "alder-wallpaper",
        Layer::Background,
        &[Edge::Top, Edge::Bottom, Edge::Left, Edge::Right],
    );
    window.set_monitor(Some(monitor));
    // -1: ignore other surfaces' exclusive zones, so the picture runs under the bar.
    window.set_exclusive_zone(-1);
    let picture = gtk::Picture::for_file(file);
    picture.set_content_fit(gtk::ContentFit::Cover);
    window.set_child(Some(&picture));
    window.present();
}

fn activate(app: &gtk::Application) {
    alder_ui::install_stylesheet(false);
    let Some(display) = gdk::Display::default() else {
        eprintln!("alder-wallpaper: no display");
        return;
    };
    let file = gio::File::for_path(path());
    if !file.query_exists(gio::Cancellable::NONE) {
        eprintln!(
            "alder-wallpaper: {} does not exist; showing the paper colour",
            path().display()
        );
    }
    let monitors = display.monitors();
    for i in 0..monitors.n_items() {
        if let Some(m) = monitors
            .item(i)
            .and_then(|o| o.downcast::<gdk::Monitor>().ok())
        {
            surface(app, &m, &file);
        }
    }
    // A monitor plugged in later gets its own surface.
    let app2 = app.clone();
    let file2 = file.clone();
    monitors.connect_items_changed(move |list, pos, _removed, added| {
        for i in pos..pos.saturating_add(added) {
            if let Some(m) = list.item(i).and_then(|o| o.downcast::<gdk::Monitor>().ok()) {
                surface(&app2, &m, &file2);
            }
        }
    });
}

fn main() -> gtk::glib::ExitCode {
    let app = gtk::Application::builder()
        .application_id("org.alder.Wallpaper")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(activate);
    app.run()
}
