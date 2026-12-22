//! Alder Welcome: the window that opens on the first sign-in (#190).
//!
//! `alder-welcome [--autostart] [--scheme system|light|dark]`; with the `fixture` feature also
//! `--fixture installing|ready|offline`. `--autostart` is what the session starts: it opens the
//! window only when the switch at the foot of Welcome is on, and otherwise exits at once.
//!
//! The model decides; this file shows it. Nothing here blocks the desktop: the window is an
//! ordinary one, and what it learns about the machine arrives as events.

mod machine;
mod restore_dialog;
mod restore_io;
mod window;

use alder_ui::AppScheme;
use alder_welcome_model as model;
use libadwaita as adw;
use libadwaita::glib::ExitCode;
use libadwaita::prelude::*;

const APP_ID: &str = "dev.alderlinux.Welcome";
const USAGE: &str = "usage: alder-welcome [--autostart] [--scheme system|light|dark]";

/// What the command line asked for.
struct Options {
    scheme: AppScheme,
    autostart: bool,
    #[cfg(feature = "fixture")]
    fixture: Option<String>,
    #[cfg(feature = "fixture")]
    restore: Option<String>,
}

fn parse(args: &[String]) -> Result<Options, String> {
    let mut options = Options {
        scheme: AppScheme::System,
        autostart: false,
        #[cfg(feature = "fixture")]
        fixture: None,
        #[cfg(feature = "fixture")]
        restore: None,
    };
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--autostart" => options.autostart = true,
            "--scheme" => {
                options.scheme = match it.next().map(String::as_str) {
                    Some("system") => AppScheme::System,
                    Some("light") => AppScheme::Light,
                    Some("dark") => AppScheme::Dark,
                    other => return Err(format!("--scheme: unknown scheme {other:?}")),
                }
            }
            #[cfg(feature = "fixture")]
            "--fixture" => match it.next() {
                Some(name) if model::fixtures::named(name).is_some() => {
                    options.fixture = Some(name.clone());
                }
                other => return Err(format!("--fixture: unknown fixture {other:?}")),
            },
            #[cfg(feature = "fixture")]
            "--restore" => match it.next() {
                Some(name) if model::fixtures::restore_named(name).is_some() => {
                    options.restore = Some(name.clone());
                }
                other => return Err(format!("--restore: unknown step {other:?}")),
            },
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
    let store = alder_config_gio::Store::open();
    if options.autostart && !machine::show_at_sign_in(&store) {
        return ExitCode::SUCCESS;
    }
    #[cfg(feature = "fixture")]
    let fixture = options.fixture.as_deref().and_then(model::fixtures::named);
    #[cfg(not(feature = "fixture"))]
    let fixture: Option<model::State> = None;

    #[cfg(feature = "fixture")]
    let restore = options
        .restore
        .as_deref()
        .and_then(model::fixtures::restore_named);
    #[cfg(not(feature = "fixture"))]
    let restore: Option<model::restore::Restore> = None;

    let app = adw::Application::builder().application_id(APP_ID).build();
    let scheme = options.scheme;
    app.connect_activate(move |app| {
        if let Some(window) = app.active_window() {
            window.present();
            return;
        }
        alder_ui::install_app_stylesheet(scheme);
        window::open(app, fixture.clone(), restore.clone());
    });
    // The arguments are ours; GApplication is told none of them.
    app.run_with_args(&["alder-welcome"])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn no_arguments_follow_the_system_and_open_the_window() {
        assert!(matches!(parse(&[]), Ok(o) if o.scheme == AppScheme::System && !o.autostart));
    }

    #[test]
    fn autostart_and_scheme_are_read() {
        let o =
            parse(&args(&["--autostart", "--scheme", "dark"])).unwrap_or_else(|e| panic!("{e}"));
        assert!(o.autostart && o.scheme == AppScheme::Dark);
    }

    #[test]
    fn an_unknown_scheme_or_argument_is_refused() {
        assert!(parse(&args(&["--scheme", "graphite"])).is_err());
        assert!(parse(&args(&["--wat"])).is_err());
    }
}
