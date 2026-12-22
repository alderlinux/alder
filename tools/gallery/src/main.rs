//! `gallery [--scheme light|dark|system] [--page NAME] [--size WxH]`: one window with the kit's pages.
//! `cargo xtask shot` photographs it; see docs/design-parity.md.

mod charts;
mod dialogs;
mod frame;
mod open;
mod pages;
mod palette;
mod small;
mod usage;

use alder_tokens::Tokens;
use alder_ui::Scheme;
use gtk4 as gtk;
use gtk4::prelude::*;
use pages::{Context, PAGES};

struct Options {
    scheme: Scheme,
    /// `--scheme system`: install the stylesheet the way an app does and follow the portal.
    system: bool,
    page: Option<String>,
    size: (i32, i32),
}

fn parse() -> Result<Options, String> {
    let mut o = Options {
        scheme: Scheme::Light,
        system: false,
        page: None,
        size: (960, 720),
    };
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut value = |what: &str| args.next().ok_or(format!("{what} needs a value"));
        match a.as_str() {
            "--scheme" => {
                o.scheme = match value("--scheme")?.as_str() {
                    "system" => {
                        o.system = true;
                        Scheme::Light
                    }
                    "light" => Scheme::Light,
                    "dark" => Scheme::Dark,
                    other => {
                        return Err(format!("unknown scheme `{other}` (light, dark or system)"));
                    }
                }
            }
            "--page" => {
                let p = value("--page")?;
                if !PAGES.iter().any(|x| x.name == p) {
                    let names: Vec<_> = PAGES.iter().map(|x| x.name).collect();
                    return Err(format!("unknown page `{p}` (one of {})", names.join(", ")));
                }
                o.page = Some(p);
            }
            "--size" => {
                let v = value("--size")?;
                o.size = v
                    .split_once('x')
                    .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
                    .ok_or("--size is WxH")?;
            }
            other => return Err(format!("unknown argument `{other}`")),
        }
    }
    Ok(o)
}

fn main() -> gtk::glib::ExitCode {
    let opts = match parse() {
        Ok(o) => o,
        Err(e) => {
            eprintln!("gallery: {e}");
            return gtk::glib::ExitCode::from(2);
        }
    };
    let app = gtk::Application::builder()
        .application_id("dev.alderlinux.Gallery")
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(move |app| {
        let tokens = match Tokens::load() {
            Ok(t) => t,
            Err(e) => {
                eprintln!("gallery: the embedded tokens do not parse: {e}");
                app.quit();
                return;
            }
        };
        if opts.system {
            alder_ui::install_app_stylesheet(alder_ui::AppScheme::System);
        } else {
            let css = gtk::CssProvider::new();
            css.load_from_string(&alder_ui::stylesheet(&tokens, opts.scheme, false));
            if let Some(display) = gtk::gdk::Display::default() {
                gtk::style_context_add_provider_for_display(
                    &display,
                    &css,
                    gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
                );
            }
        }
        alder_ui::widgets::register_dev_icons();
        // The sidebars' app tiles, from the drawn art.
        if let Some(display) = gtk::gdk::Display::default() {
            gtk::IconTheme::for_display(&display).add_search_path(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../design/assets/app-icons"
            ));
        }
        let cx = Context {
            tokens: &tokens,
            scheme: opts.scheme,
        };
        let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
        for page in PAGES
            .iter()
            .filter(|p| opts.page.as_deref().is_none_or(|n| n == p.name))
        {
            body.append(&(page.build)(&cx));
        }
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_child(Some(&body));
        let window = gtk::ApplicationWindow::builder()
            .application(app)
            .title("Alder gallery")
            .default_width(opts.size.0)
            .default_height(opts.size.1)
            .child(&scroll)
            .build();
        window.present();
    });
    app.run_with_args::<&str>(&[])
}
