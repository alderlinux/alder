//! Alder {{Name}}: an empty libadwaita window in Alder's colours (the scaffold).
//!
//! `alder-{{name}} [--scheme system|light|dark]`; with the `fixture` feature also
//! `--fixture <name>`.

use alder_{{name}}_model as model;
use alder_ui::AppScheme;
use libadwaita as adw;
use libadwaita::glib::ExitCode;
use libadwaita::prelude::*;

const APP_ID: &str = "dev.alderlinux.{{Name}}";
const USAGE: &str = "usage: alder-{{name}} [--scheme system|light|dark]";

/// What the command line asked for.
struct Options {
    scheme: AppScheme,
    #[cfg(feature = "fixture")]
    fixture: Option<model::State>,
}

fn parse(args: &[String]) -> Result<Options, String> {
    let mut options = Options {
        scheme: AppScheme::System,
        #[cfg(feature = "fixture")]
        fixture: None,
    };
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--scheme" => {
                options.scheme = match it.next().map(String::as_str) {
                    Some("system") => AppScheme::System,
                    Some("light") => AppScheme::Light,
                    Some("dark") => AppScheme::Dark,
                    other => return Err(format!("--scheme: unknown scheme {other:?}")),
                }
            }
            #[cfg(feature = "fixture")]
            "--fixture" => {
                let name = it.next().ok_or("--fixture: missing name")?;
                options.fixture = Some(
                    model::fixtures::named(name)
                        .ok_or_else(|| format!("--fixture: unknown fixture {name:?}"))?,
                );
            }
            // The bus starts the app with this; GApplication reads it, not us.
            "--gapplication-service" => {}
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    Ok(options)
}

fn main() -> ExitCode {
    let _log = alder_log::init(&alder_domain::AppId::new(APP_ID));
    let args: Vec<String> = std::env::args().skip(1).collect();
    let options = match parse(&args) {
        Ok(options) => options,
        Err(message) => {
            tracing::error!(%message, usage = USAGE, "bad command line");
            return ExitCode::from(2);
        }
    };
    #[cfg(feature = "fixture")]
    let state = options.fixture.unwrap_or_default();
    #[cfg(not(feature = "fixture"))]
    let state = model::State::default();
    let (state, command) = model::step(state, model::Event::Started);
    // No wildcard: a command the model gains is a compile error here until it is carried out.
    match command {
        model::Command::None => {}
    }
    // The window draws what the model says or says why it cannot; it never opens blank.
    let view = match model::view(&state) {
        Ok(view) => view,
        Err(error) => {
            tracing::error!(%error, "the model's view cannot be drawn");
            return ExitCode::from(1);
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
            .title("{{Name}}")
            .default_width(900)
            .default_height(640)
            .build();
        let page = adw::StatusPage::new();
        page.set_icon_name(Some(view.icon.as_str()));
        page.set_title(view.title.as_str());
        let content = adw::ToolbarView::new();
        content.add_top_bar(&adw::HeaderBar::new());
        content.set_content(Some(&page));
        window.set_content(Some(&content));
        window.present();
    });
    // The arguments are ours; GApplication is only told the bus-activation flag.
    let service = args.iter().any(|a| a == "--gapplication-service");
    let run_args: &[&str] = if service {
        &["alder-{{name}}", "--gapplication-service"]
    } else {
        &["alder-{{name}}"]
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
        assert!(
            matches!(parse(&args(&["--fixture", "empty"])), Ok(o) if o.fixture == Some(model::fixtures::empty()))
        );
        assert!(parse(&args(&["--fixture", "unknown"])).is_err());
        assert!(parse(&args(&["--fixture"])).is_err());
    }

    #[cfg(feature = "fixture")]
    #[test]
    fn every_named_fixture_is_accepted_and_has_a_view_to_draw() {
        for name in model::fixtures::NAMES {
            let options = parse(&args(&["--fixture", name]));
            assert!(
                options
                    .as_ref()
                    .is_ok_and(|o| o.fixture.as_ref().is_some_and(|s| model::view(s).is_ok())),
                "--fixture {name} would open nothing"
            );
        }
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
