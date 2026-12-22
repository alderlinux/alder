//! Alder Settings (#413): the sidebar of pages, the Appearance page of
//! `13-settings-appearance`, which shows what `appearance.toml` says, edits it in place and
//! follows it (#414), the Sound page of `21d-settings-sound` (#416)
//! and the Power page of `21i-settings-power` (#418).
//!
//! `alder-settings [--scheme system|light|dark] [--page <id>]`; with the `fixture` feature also
//! `--fixture <name>`.

mod machine;
mod pages;
mod parts;
mod power;
mod power_page;
mod preview;
mod sound;
mod sound_page;
mod style;
mod window;

use alder_config_gio::Store;
use alder_settings_model as model;
use alder_tokens::Tokens;
use alder_ui::AppScheme;
use libadwaita::glib::ExitCode;
use libadwaita::prelude::*;
use libadwaita::{self as adw, gtk};

const APP_ID: &str = "dev.alderlinux.Settings";
const USAGE: &str = "usage: alder-settings [--scheme system|light|dark] [--page <id>]";

/// What the command line asked for.
struct Options {
    scheme: AppScheme,
    /// The page to open on.
    page: Option<model::Page>,
    #[cfg(feature = "fixture")]
    fixture: Option<String>,
}

fn parse(args: &[String]) -> Result<Options, String> {
    let mut scheme = AppScheme::System;
    let mut page = None;
    #[cfg(feature = "fixture")]
    let mut fixture = None;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--scheme" => {
                scheme = match it.next().map(String::as_str) {
                    Some("system") => AppScheme::System,
                    Some("light") => AppScheme::Light,
                    Some("dark") => AppScheme::Dark,
                    other => return Err(format!("--scheme: unknown scheme {other:?}")),
                }
            }
            "--page" => {
                let id = it.next().ok_or("--page: missing name")?;
                page = Some(
                    model::Page::from_id(id)
                        .ok_or_else(|| format!("--page: unknown page {id:?}"))?,
                );
            }
            #[cfg(feature = "fixture")]
            "--fixture" => {
                let name = it.next().ok_or("--fixture: missing name")?;
                if model::fixtures::named(name).is_none() {
                    return Err(format!("--fixture: unknown fixture {name:?}"));
                }
                if fixture.replace(name.clone()).is_some() {
                    return Err("--fixture: specify only one fixture".into());
                }
            }
            // The bus starts the app with this; GApplication reads it, not us.
            "--gapplication-service" => {}
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    Ok(Options {
        scheme,
        page,
        #[cfg(feature = "fixture")]
        fixture,
    })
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
    let state = match options.page {
        Some(page) => model::step(state, model::Event::Select(page)).0,
        None => state,
    };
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

fn main() -> ExitCode {
    let _log = alder_log::init(&alder_domain::AppId::new(APP_ID));
    let args: Vec<String> = std::env::args().skip(1).collect();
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

    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_activate(move |app| {
        if let Some(window) = app.active_window() {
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
        }
        install_style(&tokens);
        let (state, store) = first(&options);
        if let Err(error) = window::open(app, state, store, tokens) {
            tracing::error!(%error, "cannot draw Settings");
        }
    });
    // The arguments are ours; GApplication is only told the bus-activation flag.
    let service = args.iter().any(|a| a == "--gapplication-service");
    let run_args: &[&str] = if service {
        &["alder-settings", "--gapplication-service"]
    } else {
        &["alder-settings"]
    };
    app.run_with_args(run_args)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn no_arguments_follow_the_system() {
        assert!(matches!(parse(&[]), Ok(o) if o.scheme == AppScheme::System));
    }

    #[test]
    fn scheme_names_select_the_scheme() {
        assert!(
            matches!(parse(&args(&["--scheme", "dark"])), Ok(o) if o.scheme == AppScheme::Dark)
        );
        assert!(
            matches!(parse(&args(&["--scheme", "light"])), Ok(o) if o.scheme == AppScheme::Light)
        );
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
    fn regular_build_refuses_the_fixture_flag() {
        assert!(parse(&args(&["--fixture", "appearance-light"])).is_err());
    }

    #[test]
    fn an_unknown_scheme_or_argument_is_refused() {
        assert!(parse(&args(&["--scheme", "graphite"])).is_err());
        assert!(parse(&args(&["--wat"])).is_err());
    }
}
