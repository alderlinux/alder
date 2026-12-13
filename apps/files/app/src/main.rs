//! Alder Files: an empty libadwaita window in Alder's colours (the scaffold).
//!
//! `alder-files [--scheme system|light|dark]`; with the `fixture` feature also
//! `--fixture <name>`.

use alder_files_model as model;
use alder_ui::AppScheme;
use libadwaita as adw;
use libadwaita::glib::ExitCode;
use libadwaita::prelude::*;

const APP_ID: &str = "dev.alderlinux.Files";
const USAGE: &str = "usage: alder-files [--scheme system|light|dark]";

/// What the command line asked for.
struct Options {
    scheme: AppScheme,
    icon: String,
    title: String,
}

// Resolve the first page before GTK starts. Never open a window for a failed render.
fn prepare(state: model::State, scheme: AppScheme) -> Result<Options, String> {
    let (state, command) = model::step(state, model::Event::Started);
    match command {
        model::Command::None => (),
        model::Command::List(..) | model::Command::Open(..) => {
            return Err("unexpected command at startup".into());
        }
    }
    let view = match model::view(&state).map_err(|e| e.to_string())? {
        model::WindowView::Empty(view) => view,
        model::WindowView::Browser(_) => {
            return Err("this window cannot draw the browser yet".into());
        }
    };
    Ok(Options {
        scheme,
        icon: view.icon.as_str().into(),
        title: view.title.as_str().into(),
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
            .map_err(|e| format!("--fixture {name:?}: {e}"))?
            .ok_or_else(|| format!("--fixture: unknown fixture {name:?}"))?;
        return prepare(state, scheme).map_err(|reason| format!("--fixture {name:?}: {reason}"));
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
    let scheme = options.scheme;
    app.connect_activate(move |app| {
        if let Some(window) = app.active_window() {
            window.present();
            return;
        }
        alder_ui::install_app_stylesheet(scheme);
        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title("Files")
            .default_width(900)
            .default_height(640)
            .build();
        let page = adw::StatusPage::new();
        page.set_icon_name(Some(&options.icon));
        page.set_title(&options.title);
        let content = adw::ToolbarView::new();
        content.add_top_bar(&adw::HeaderBar::new());
        content.set_content(Some(&page));
        window.set_content(Some(&content));
        window.present();
    });
    // The arguments are ours; GApplication is only told the bus-activation flag.
    let service = args.iter().any(|a| a == "--gapplication-service");
    let run_args: &[&str] = if service {
        &["alder-files", "--gapplication-service"]
    } else {
        &["alder-files"]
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
    fn fixture_mode_selects_only_named_states() -> Result<(), String> {
        let empty = parse(&args(&["--fixture", "empty"]))?;
        let expected = prepare(model::fixtures::empty(), AppScheme::System)?;
        assert_eq!((empty.icon, empty.title), (expected.icon, expected.title));
        let home = parse(&args(&["--fixture", "home"]));
        assert!(
            matches!(home, Err(e) if e.contains("home") && e.contains("cannot draw the browser"))
        );
        let refused = parse(&args(&["--fixture", "empty", "--fixture", "empty"]));
        assert!(matches!(refused, Err(e) if e.contains("only one fixture")));
        assert!(parse(&args(&["--fixture", "unknown"])).is_err());
        assert!(parse(&args(&["--fixture"])).is_err());
        Ok(())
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
