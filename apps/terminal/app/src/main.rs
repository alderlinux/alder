//! Alder Terminal: a tabbed window over the session backend.
//!
//! `alder-terminal [--scheme system|light|dark]`; with the `fixture` feature also
//! `--fixture <name>`.

pub mod backend;
mod commands;
mod groves;
mod gutter;
mod header;
mod menu;
mod panes;
mod paths;
mod search;
mod window;

use alder_terminal_model as model;
use alder_ui::AppScheme;
use libadwaita as adw;
use libadwaita::glib::ExitCode;
use libadwaita::prelude::*;

const APP_ID: &str = "dev.alderlinux.Terminal";
const USAGE: &str = "usage: alder-terminal [--scheme system|light|dark]";

/// What the command line asked for.
struct Options {
    scheme: AppScheme,
    state: model::State,
    #[cfg(feature = "fixture")]
    fixture: bool,
    #[cfg(feature = "fixture")]
    show_menu: bool,
    #[cfg(feature = "fixture")]
    show_search: bool,
    #[cfg(feature = "fixture")]
    show_blocks: bool,
    #[cfg(feature = "fixture")]
    show_close: bool,
}

// Resolve the first page before GTK starts. Never open a window for a failed render.
fn prepare(state: model::State, scheme: AppScheme) -> Result<Options, String> {
    let (state, command) = model::step(state, model::Event::Started);
    match command {
        model::Command::None => (),
        model::Command::ReadGrove(..)
        | model::Command::ShowMenu
        | model::Command::OpenGroves
        | model::Command::Notice(_)
        | model::Command::ReadDefault
        | model::Command::WatchGrove(..)
        | model::Command::StartGrove(..)
        | model::Command::Start(..)
        | model::Command::Completed(..)
        | model::Command::CloseWindow
        | model::Command::IdExhausted => {
            return Err("unexpected command at startup".into());
        }
    }
    model::view(&state).map_err(|e| e.to_string())?;
    Ok(Options {
        scheme,
        state,
        #[cfg(feature = "fixture")]
        fixture: false,
        #[cfg(feature = "fixture")]
        show_menu: false,
        #[cfg(feature = "fixture")]
        show_search: false,
        #[cfg(feature = "fixture")]
        show_blocks: false,
        #[cfg(feature = "fixture")]
        show_close: false,
    })
}

fn parse(args: &[String]) -> Result<Options, String> {
    let mut scheme = AppScheme::System;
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
            #[cfg(feature = "fixture")]
            "--fixture" => {
                let name = it.next().ok_or("--fixture: missing name")?;
                if fixture.replace(name).is_some() {
                    return Err("--fixture: specify only one fixture".into());
                }
            }
            // The bus starts the app with this; GApplication reads it, not us.
            "--gapplication-service" => {}
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    #[cfg(feature = "fixture")]
    if let Some(name) = fixture {
        let state = model::fixtures::named(name)
            .ok_or_else(|| format!("--fixture: unknown fixture {name:?}"))?;
        let mut options =
            prepare(state, scheme).map_err(|reason| format!("--fixture {name:?}: {reason}"))?;
        options.fixture = true;
        options.show_menu = name == "new-tab-menu";
        options.show_search = name == "search-open";
        options.show_blocks = name == "three-tabs";
        options.show_close = name == "close-running";
        return Ok(options);
    }
    prepare(model::State::default(), scheme)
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
    #[cfg(feature = "fixture")]
    if options.fixture {
        // A fixture must neither activate nor be activated by a live instance.
        app.set_flags(adw::gio::ApplicationFlags::NON_UNIQUE);
    }
    app.connect_activate(move |app| {
        if let Some(window) = app.active_window() {
            window.present();
            return;
        }
        alder_ui::install_app_stylesheet(options.scheme);
        #[cfg(any(debug_assertions, feature = "fixture"))]
        alder_ui::widgets::register_dev_icons();
        if let Err(error) = window::present(app, &options) {
            tracing::error!(%error, "cannot open Terminal");
        }
    });
    // The arguments are ours; GApplication is only told the bus-activation flag.
    let service = args.iter().any(|a| a == "--gapplication-service");
    let run_args: &[&str] = if service {
        &["alder-terminal", "--gapplication-service"]
    } else {
        &["alder-terminal"]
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
        let empty = parse(&args(&["--fixture", "empty"])).unwrap();
        assert!(empty.fixture && empty.state == model::fixtures::empty());
        let host = parse(&args(&["--fixture", "host-only"])).unwrap();
        assert!(host.fixture && host.state == model::fixtures::host_only().unwrap());
        let menu = parse(&args(&["--fixture", "new-tab-menu"])).unwrap();
        assert!(
            menu.fixture
                && menu.show_menu
                && menu.state == model::fixtures::new_tab_menu().unwrap()
        );
        let split = parse(&args(&["--fixture", "three-splits"])).unwrap();
        assert!(split.fixture && !split.show_menu && split.state.is_split());
        let close = parse(&args(&["--fixture", "close-running"])).unwrap();
        assert!(close.show_close && close.state == split.state);
        let search = parse(&args(&["--fixture", "search-open"])).unwrap();
        assert!(search.show_search && search.state == split.state);
        let tabs = parse(&args(&["--fixture", "three-tabs"])).unwrap();
        assert!(
            tabs.fixture
                && tabs.show_blocks
                && tabs.state == model::fixtures::three_tabs().unwrap()
        );
        assert!(!parse(&[]).unwrap().fixture);
        assert!(parse(&args(&["--fixture", "empty", "--fixture", "three-tabs"])).is_err());
        assert!(parse(&args(&["--fixture", "unknown"])).is_err());
        assert!(parse(&args(&["--fixture"])).is_err());
    }

    #[cfg(not(feature = "fixture"))]
    #[test]
    fn regular_build_refuses_the_fixture_flag() {
        assert!(parse(&args(&["--fixture", "empty"])).is_err());
    }

    #[test]
    fn an_unknown_scheme_or_argument_is_refused() {
        assert!(parse(&args(&["--scheme", "graphite"])).is_err());
        assert!(parse(&args(&["--wat"])).is_err());
    }
}
