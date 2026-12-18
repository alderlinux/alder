//! Alder Monitor: `alder-monitor [--scheme system|light|dark|charcoal]`.
//! The `fixture` feature also accepts a named model fixture.

mod apps;
mod groves;
mod live;
mod overview;
mod processor;
mod rows;
mod style;
mod window;

use alder_monitor_model as model;
use alder_ui::AppScheme;
use libadwaita as adw;
use libadwaita::glib::ExitCode;
use libadwaita::prelude::*;

const APP_ID: &str = "dev.alderlinux.Monitor";

struct Options {
    scheme: AppScheme,
    empty: model::EmptyState,
    overview: Option<model::OverviewView>,
    service: bool,
    fixture: bool,
    initial_page: Option<&'static str>,
    sample: Option<model::Readings>,
}

/// Resolve the fixture and its view before GTK starts. An invalid fixture must
/// never fall back to the live app or activate an existing window.
fn parse(args: &[String]) -> Result<Options, String> {
    let mut scheme = AppScheme::System;
    let mut service = false;
    #[cfg(feature = "fixture")]
    let mut fixture = None;
    #[cfg(feature = "fixture")]
    let mut initial_page = None;
    #[cfg(not(feature = "fixture"))]
    let initial_page = None;
    let mut it = args.iter().map(String::as_str);
    while let Some(arg) = it.next() {
        match arg {
            "--scheme" => {
                scheme = match it.next() {
                    Some("system") => AppScheme::System,
                    Some("light") => AppScheme::Light,
                    Some("dark" | "charcoal") => AppScheme::Dark,
                    _ => return Err("--scheme requires system, light, dark or charcoal".into()),
                };
            }
            #[cfg(feature = "fixture")]
            "--fixture" => {
                if fixture.is_some() {
                    return Err("specify only one fixture".into());
                }
                let name = it.next().ok_or("missing fixture name")?;
                let state = model::fixtures::named(name).ok_or("unknown fixture")?;
                initial_page = match name {
                    "apps-rust-open" => Some("apps"),
                    "processor-building" => Some("cpu"),
                    _ => None,
                };
                fixture = Some(state);
            }
            "--gapplication-service" => service = true,
            _ => return Err("unknown argument".into()),
        }
    }
    #[cfg(feature = "fixture")]
    let (state, fixture) = match fixture {
        Some(_) if service => return Err("a fixture cannot run as a service".into()),
        Some(state) => (state, true),
        None => (model::State::default(), false),
    };
    #[cfg(not(feature = "fixture"))]
    let (state, fixture) = (model::State::default(), false);
    let (state, model::Command::None) = model::step(state, model::Event::Started);
    let empty = model::view(&state).map_err(|error| format!("initial view: {error}"))?;
    let overview = state.readings.as_ref().map(model::overview);
    Ok(Options {
        scheme,
        empty,
        overview,
        service,
        fixture,
        initial_page,
        sample: state.readings,
    })
}

fn main() -> ExitCode {
    let _log = alder_log::init(&alder_domain::AppId::new(APP_ID));
    let args: Vec<_> = std::env::args().skip(1).collect();
    let options = match parse(&args) {
        Ok(options) => options,
        Err(message) => {
            let usage = if cfg!(feature = "fixture") {
                "alder-monitor [--scheme system|light|dark|charcoal] [--fixture empty|overview-building|overview-quiet|overview-no-groves|apps-rust-open|processor-building]"
            } else {
                "alder-monitor [--scheme system|light|dark|charcoal]"
            };
            tracing::error!(%message, usage, "cannot start Monitor");
            return ExitCode::from(2);
        }
    };
    let style = match style::Style::load() {
        Ok(style) => style,
        Err(error) => {
            tracing::error!(%error, "cannot load Monitor styles");
            return ExitCode::FAILURE;
        }
    };
    let app = adw::Application::builder().application_id(APP_ID).build();
    if options.fixture {
        app.set_flags(adw::gio::ApplicationFlags::NON_UNIQUE);
    }
    let size = style.size;
    app.connect_startup(move |_| {
        alder_ui::install_app_stylesheet(options.scheme);
        #[cfg(any(debug_assertions, feature = "fixture"))]
        alder_ui::widgets::register_dev_icons();
        style.install();
    });
    let service = options.service;
    let options = std::rc::Rc::new(options);
    app.connect_activate(move |app| {
        if let Some(window) = app.active_window() {
            window.present();
            return;
        }
        if let Err(error) = window::present(app, options.clone(), size) {
            tracing::error!(%error, "cannot display Monitor");
            app.quit();
        }
    });
    // Only GApplication's own service flag goes through to GLib.
    let run_args: &[&str] = if service {
        &["alder-monitor", "--gapplication-service"]
    } else {
        &["alder-monitor"]
    };
    app.run_with_args(run_args)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(args: &[&str]) -> Result<Options, String> {
        parse(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn scheme_defaults_to_system_and_charcoal_is_the_dark_scheme() {
        assert_eq!(options(&[]).unwrap().scheme, AppScheme::System);
        for (name, expected) in [
            ("system", AppScheme::System),
            ("light", AppScheme::Light),
            ("dark", AppScheme::Dark),
            ("charcoal", AppScheme::Dark),
        ] {
            assert_eq!(options(&["--scheme", name]).unwrap().scheme, expected);
        }
        assert!(options(&["--scheme"]).is_err());
        assert!(options(&["--scheme", "graphite"]).is_err());
        assert!(options(&["--unknown"]).is_err());
    }

    #[test]
    fn service_mode_is_explicit() {
        assert!(!options(&[]).unwrap().service);
        assert!(options(&["--gapplication-service"]).unwrap().service);
    }

    #[cfg(feature = "fixture")]
    #[test]
    fn fixture_mode_requires_one_known_name_and_no_service() {
        let empty = options(&["--fixture", "empty", "--scheme", "dark"]).unwrap();
        assert!(empty.fixture);
        assert_eq!(empty.scheme, AppScheme::Dark);
        assert_eq!(empty.empty, model::view(&model::fixtures::empty()).unwrap());
        assert!(empty.overview.is_none());
        assert!(!options(&[]).unwrap().fixture);
        assert!(options(&["--fixture"]).is_err());
        assert!(options(&["--fixture", "unknown"]).is_err());
        assert!(options(&["--fixture", "empty", "--fixture", "empty"]).is_err());
        assert!(options(&["--fixture", "empty", "--gapplication-service"]).is_err());
    }

    #[cfg(feature = "fixture")]
    #[test]
    fn populated_fixtures_never_silently_display_the_empty_scaffold() {
        assert_eq!(
            options(&["--fixture", "processor-building"])
                .unwrap()
                .initial_page,
            Some("cpu")
        );
        for name in [
            "overview-building",
            "overview-quiet",
            "overview-no-groves",
            "apps-rust-open",
            "processor-building",
        ] {
            let parsed = options(&["--fixture", name]).unwrap();
            assert!(parsed.fixture);
            let readings = model::fixtures::named(name).unwrap().readings.unwrap();
            assert_eq!(parsed.overview.unwrap(), model::overview(&readings));
            assert!(options(&["--fixture", name, "--gapplication-service"]).is_err());
        }
    }

    #[cfg(not(feature = "fixture"))]
    #[test]
    fn regular_build_refuses_the_fixture_flag() {
        assert!(options(&["--fixture", "empty"]).is_err());
    }
}
