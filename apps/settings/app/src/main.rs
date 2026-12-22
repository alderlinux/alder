//! Alder Settings (#413): the sidebar of pages, the Appearance page of
//! `13-settings-appearance`, which shows what `appearance.toml` says, edits it in place and
//! follows it (#414), the Sound page of `21d-settings-sound` (#416),
//! the Power page of `21i-settings-power` (#418), the Network page of
//! `21-settings-network` (#417) and the Displays page of `21f-settings-displays` (#421).
//!
//! `alder-settings [--scheme system|light|dark] [--page <id>]`; with the `fixture` feature also
//! `--fixture <name>`.
//!
//! `--page` is the app's door (#481, `alder_apps::door`). The app is single-instance: a second
//! launch hands its door to the running window, as does the `open` action with the same words.

mod bluetooth;
mod bluetooth_page;
mod displays;
mod displays_page;
mod machine;
mod network;
mod network_page;
mod network_sheet;
mod pages;
mod parts;
mod power;
mod power_page;
mod preview;
mod sound;
mod sound_page;
mod style;
mod window;

use std::ffi::OsString;

use alder_apps::door::DoorApp;
use alder_config_gio::Store;
use alder_settings_model as model;
use alder_tokens::Tokens;
use alder_ui::AppScheme;
use libadwaita::glib::{ExitCode, VariantTy};
use libadwaita::prelude::*;
use libadwaita::{self as adw, gio, gtk};
use std::rc::Rc;

const APP_ID: &str = DoorApp::Settings.bus_name();
const USAGE: &str = "usage: alder-settings [--scheme system|light|dark] [--page <id>]";

/// What the command line asked for.
struct Options {
    scheme: AppScheme,
    /// Started by the bus, with no window to show yet.
    service: bool,
    /// What is left for the door to read.
    door: Vec<OsString>,
    #[cfg(feature = "fixture")]
    fixture: Option<String>,
}

fn parse(args: &[OsString]) -> Result<Options, String> {
    let mut scheme = AppScheme::System;
    let mut service = false;
    let mut door = Vec::new();
    #[cfg(feature = "fixture")]
    let mut fixture = None;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.to_str() {
            Some("--scheme") => {
                scheme = match it.next().and_then(|v| v.to_str()) {
                    Some("system") => AppScheme::System,
                    Some("light") => AppScheme::Light,
                    Some("dark") => AppScheme::Dark,
                    other => return Err(format!("--scheme: unknown scheme {other:?}")),
                }
            }
            #[cfg(feature = "fixture")]
            Some("--fixture") => {
                let name = it
                    .next()
                    .and_then(|v| v.to_str())
                    .ok_or("--fixture: missing name")?;
                if model::fixtures::named(name).is_none() {
                    return Err(format!("--fixture: unknown fixture {name:?}"));
                }
                if fixture.replace(name.to_owned()).is_some() {
                    return Err("--fixture: specify only one fixture".into());
                }
            }
            // The bus starts the app with this.
            Some("--gapplication-service") => service = true,
            // Flag and value stay together; only the shared parser says what they mean.
            _ => {
                door.push(arg.clone());
                door.extend(it.next().cloned());
            }
        }
    }
    Ok(Options {
        scheme,
        service,
        door,
        #[cfg(feature = "fixture")]
        fixture,
    })
}

/// The event a door asks for. A door that is refused is reported and ignored.
fn knock(args: &[OsString]) -> Option<model::Event> {
    if args.is_empty() {
        return None;
    }
    model::door::read(args)
        .inspect_err(|error| tracing::warn!(%error, "ignoring the door"))
        .ok()
}

/// The first state and the store it came from: a fixture's, or what the machine's files say.
fn first(options: &Options) -> (model::State, Option<Store>) {
    #[cfg(feature = "fixture")]
    if let Some(state) = options.fixture.as_deref().and_then(model::fixtures::named) {
        return (state, None);
    }
    #[cfg(not(feature = "fixture"))]
    let _ = options;
    let store = Store::open();
    let home = std::env::var("HOME").unwrap_or_default();
    let (state, _) = model::step(model::State::new(home), model::report(&store));
    (state, Some(store))
}

/// Draws the tokens' colours under Settings' own layout, for the scheme now in force.
fn paint(tokens: &Tokens, provider: &gtk::CssProvider) {
    // The kit switches this setting with the scheme, so it says which palette is in force.
    let dark = gtk::Settings::default().is_some_and(|s| s.is_gtk_application_prefer_dark_theme());
    match style::css(tokens, dark) {
        Ok(css) => provider.load_from_string(&css),
        Err(error) => tracing::error!(%error, "cannot style Settings"),
    }
}

fn install_style(tokens: &Tokens) {
    let Some(display) = gtk::gdk::Display::default() else {
        return;
    };
    let provider = gtk::CssProvider::new();
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
    );
    paint(tokens, &provider);
    let tokens = tokens.clone();
    if let Some(settings) = gtk::Settings::default() {
        settings.connect_gtk_application_prefer_dark_theme_notify(move |_| {
            paint(&tokens, &provider);
        });
    }
}

/// The mockups' app icons, for a fixture's rows in a build tree.
#[cfg(feature = "fixture")]
fn register_app_icons() {
    if let Some(display) = gtk::gdk::Display::default() {
        let theme = gtk::IconTheme::for_display(&display);
        theme.add_search_path(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../design/assets/app-icons"
        ));
        theme.add_search_path(concat!(env!("CARGO_MANIFEST_DIR"), "/../data/icons"));
    }
}

/// Shows the window, at the door's page if one was given: the open window if there is one.
fn present(app: &adw::Application, options: &Options, event: Option<model::Event>) {
    if let Some(window) = app.active_window() {
        if let Some(event) = event {
            window::deliver(event);
        }
        window.present();
        return;
    }
    let tokens = match Tokens::load() {
        Ok(tokens) => tokens,
        Err(error) => {
            tracing::error!(%error, "cannot load the tokens");
            return;
        }
    };
    alder_ui::install_app_stylesheet(options.scheme);
    #[cfg(feature = "fixture")]
    if options.fixture.is_some() {
        alder_ui::widgets::register_dev_icons();
        register_app_icons();
        // A capture waits for the window to stop changing: nothing in it moves.
        if let Some(settings) = gtk::Settings::default() {
            settings.set_gtk_enable_animations(false);
        }
    }
    install_style(&tokens);
    let (mut state, store) = first(options);
    if let Some(event) = event {
        // The window asks for what the page needs once it is up.
        state = model::step(state, event).0;
    }
    if let Err(error) = window::open(app, state, store, tokens) {
        tracing::error!(%error, "cannot draw Settings");
    }
}

fn application(options: Options) -> adw::Application {
    let mut flags =
        gio::ApplicationFlags::HANDLES_COMMAND_LINE | gio::ApplicationFlags::HANDLES_OPEN;
    #[cfg(feature = "fixture")]
    if options.fixture.is_some() {
        flags |= gio::ApplicationFlags::NON_UNIQUE;
    }
    if options.service {
        flags |= gio::ApplicationFlags::IS_SERVICE;
    }
    let app = adw::Application::builder()
        .application_id(APP_ID)
        .flags(flags)
        .build();
    let options = Rc::new(options);
    let activate = Rc::clone(&options);
    app.connect_activate(move |app| present(app, &activate, None));

    // A second launch's words arrive here, in the running app.
    let command = Rc::clone(&options);
    app.connect_command_line(move |app, line| {
        let args: Vec<_> = line.arguments().into_iter().skip(1).collect();
        present(app, &command, knock(&args));
        ExitCode::SUCCESS
    });

    // The same words for a peer on the bus.
    let open = gio::SimpleAction::new("open", Some(VariantTy::STRING_ARRAY));
    let weak = app.downgrade();
    open.connect_activate(move |_, parameter| {
        if let Some(app) = weak.upgrade()
            && let Some(args) = parameter.and_then(|v| v.get::<Vec<String>>())
        {
            let args: Vec<_> = args.into_iter().map(OsString::from).collect();
            if let Some(event) = knock(&args) {
                present(&app, &options, Some(event));
            }
        }
    });
    app.add_action(&open);
    app.connect_open(|_, _, _| {
        tracing::warn!("Settings opens no files; use the open action with a door's arguments");
    });
    app
}

fn main() -> ExitCode {
    let _log = alder_log::init(&alder_domain::AppId::new(APP_ID));
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let options = match parse(&args) {
        Ok(options) => options,
        Err(message) => {
            let extra = if cfg!(feature = "fixture") {
                " [--fixture <name>]"
            } else {
                ""
            };
            tracing::error!(%message, usage = %format_args!("{USAGE}{extra}"), "cannot start");
            return ExitCode::from(2);
        }
    };
    // Only the door crosses to a running instance; GApplication reads nothing of ours.
    let mut run_args = vec![OsString::from("alder-settings")];
    run_args.extend(options.door.iter().cloned());
    application(options).run_with_args_os(&run_args)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    #[test]
    fn no_arguments_follow_the_system() {
        assert!(matches!(parse(&[]), Ok(o) if o.scheme == AppScheme::System && o.door.is_empty()));
    }

    #[test]
    fn scheme_names_select_the_scheme() {
        assert!(
            matches!(parse(&args(&["--scheme", "dark"])), Ok(o) if o.scheme == AppScheme::Dark)
        );
        assert!(
            matches!(parse(&args(&["--scheme", "light"])), Ok(o) if o.scheme == AppScheme::Light)
        );
        assert!(parse(&args(&["--scheme", "graphite"])).is_err());
    }

    #[test]
    fn everything_else_is_the_doors_to_read() {
        let line = ["--page", "sound", "--scheme", "dark"];
        let got = parse(&args(&line)).map(|o| o.door);
        assert_eq!(got, Ok(args(&["--page", "sound"])));
        assert_eq!(
            knock(&args(&["--page", "sound"])),
            Some(model::Event::Select(model::Page::Sound))
        );
        assert_eq!(knock(&args(&["--wat"])), None);
    }

    #[cfg(feature = "fixture")]
    #[test]
    fn fixture_mode_selects_only_named_states() {
        for name in model::fixtures::NAMES {
            let options = parse(&args(&["--fixture", name])).unwrap();
            assert!(first(&options).1.is_none(), "a fixture opens no store");
        }
        let twice = [
            "--fixture",
            "appearance-light",
            "--fixture",
            "appearance-dark",
        ];
        let refused = parse(&args(&twice));
        assert!(matches!(refused, Err(e) if e.contains("only one fixture")));
        assert!(parse(&args(&["--fixture", "unknown"])).is_err());
        assert!(parse(&args(&["--fixture"])).is_err());
    }

    #[cfg(not(feature = "fixture"))]
    #[test]
    fn regular_build_ignores_the_fixture_flag() {
        let options = parse(&args(&["--fixture", "appearance-light"])).unwrap();
        assert_eq!(knock(&options.door), None);
    }
}
