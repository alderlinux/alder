//! Alder Editor: model-driven tabs with a GtkSourceView buffer per document.
//!
//! `alder-editor [--scheme system|light|dark]`; with the `fixture` feature also
//! `--fixture <name>`.

mod chrome;
mod commands;
mod files;
mod find;
mod focus;
mod guides;
mod outline;
mod persist;
mod preview;
mod window;

use alder_editor_model as model;
use alder_ui::AppScheme;
use libadwaita as adw;
use libadwaita::glib::ExitCode;
use libadwaita::prelude::*;
#[cfg(feature = "fixture")]
use std::collections::BTreeMap;
use std::{cell::RefCell, rc::Rc};

const APP_ID: &str = "dev.alderlinux.Editor";
const USAGE: &str = "usage: alder-editor [--scheme system|light|dark] [FILE...]";

/// What the command line asked for.
struct Options {
    scheme: AppScheme,
    state: model::State,
    #[cfg(feature = "fixture")]
    fixture_text: Option<&'static str>,
    #[cfg(feature = "fixture")]
    extra_texts: BTreeMap<model::DocumentId, &'static str>,
    #[cfg(feature = "fixture")]
    project: Option<model::fixtures::Project>,
    #[cfg(feature = "fixture")]
    script: Option<model::fixtures::Script>,
    #[cfg(feature = "fixture")]
    find: Option<model::fixtures::Find>,
    #[cfg(feature = "fixture")]
    quick_open: Option<model::fixtures::QuickOpen>,
    #[cfg(feature = "fixture")]
    failed: Option<(model::failed::Why, usize)>,
}

// Resolve the first page before GTK starts. Never open a window for a failed render.
fn prepare(state: model::State, scheme: AppScheme) -> Result<Options, String> {
    let (state, command) = model::step(state, model::Event::Started);
    match command {
        model::Command::None => (),
        model::Command::ChooseDestination(..)
        | model::Command::Write { .. }
        | model::Command::Keep(..)
        | model::Command::Reload(..)
        | model::Command::DropDraft(_)
        | model::Command::IdExhausted => {
            return Err("unexpected command at startup".into());
        }
    }
    model::view(&state).map_err(|e| e.to_string())?;
    Ok(Options {
        scheme,
        state,
        #[cfg(feature = "fixture")]
        fixture_text: None,
        #[cfg(feature = "fixture")]
        extra_texts: BTreeMap::new(),
        #[cfg(feature = "fixture")]
        project: None,
        #[cfg(feature = "fixture")]
        script: None,
        #[cfg(feature = "fixture")]
        find: None,
        #[cfg(feature = "fixture")]
        quick_open: None,
        #[cfg(feature = "fixture")]
        failed: None,
    })
}

fn parse(args: &[String]) -> Result<Options, String> {
    let mut scheme = AppScheme::System;
    let mut positional = false;
    #[cfg(feature = "fixture")]
    let mut fixture = None;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--scheme" => {
                let value = it
                    .next()
                    .map(String::as_str)
                    .ok_or("--scheme requires system, light, dark or charcoal")?;
                scheme = alder_ui::app::parse_scheme(value)?;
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
            // Files are GApplication's: it opens them here or in the running Editor.
            other if !other.starts_with('-') || other == "-" => positional = true,
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    #[cfg(feature = "fixture")]
    if fixture.is_some() && positional {
        return Err("files cannot be combined with --fixture".into());
    }
    #[cfg(not(feature = "fixture"))]
    let _ = positional;
    #[cfg(feature = "fixture")]
    if let Some(name) = fixture {
        let input = model::fixtures::fixture(name)
            .ok_or_else(|| format!("--fixture: unknown fixture {name:?}"))?;
        let mut options = prepare(input.state, scheme)
            .map_err(|reason| format!("--fixture {name:?}: {reason}"))?;
        options.fixture_text = Some(input.text);
        options.extra_texts = input.extra_texts;
        options.project = input.project;
        options.script = input.script;
        options.find = input.find;
        options.quick_open = input.quick_open;
        options.failed = input.failed;
        return Ok(options);
    }
    prepare(model::State::default(), scheme)
}

/// The arguments that are files: everything that is not an option or an option's value.
fn files(args: &[String]) -> Vec<String> {
    let mut found = Vec::new();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--scheme" | "--fixture" => {
                it.next();
            }
            other if other.starts_with('-') && other != "-" => (),
            other => found.push(other.to_owned()),
        }
    }
    found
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

    let app = adw::Application::builder()
        .application_id(APP_ID)
        .flags(adw::gio::ApplicationFlags::HANDLES_OPEN)
        .build();
    #[cfg(feature = "fixture")]
    if options.fixture_text.is_some() {
        app.set_flags(app.flags() | adw::gio::ApplicationFlags::NON_UNIQUE);
    }
    let driver: Rc<RefCell<Option<Rc<window::Window>>>> = Rc::default();
    let slot = driver.clone();
    app.connect_activate(move |app| {
        if let Some(window) = app.active_window() {
            window.present();
            return;
        }
        sourceview5::init();
        alder_ui::app::install(options.scheme);
        match window::present(app, &options) {
            Ok(window) => *slot.borrow_mut() = Some(window),
            Err(error) => tracing::error!(%error, "cannot open Editor"),
        }
    });
    app.connect_open(move |app, files, _| {
        let existed = driver.borrow().is_some();
        if !existed {
            app.activate();
        }
        let Some(window) = driver.borrow().clone() else {
            return;
        };
        let paths: Vec<_> = files.iter().filter_map(|f| f.path()).collect();
        if paths.len() != files.len() {
            tracing::warn!("only local files can be opened");
        }
        window.open_paths(&paths);
        // On cold start `app.activate()` already presented the new window and consumed the
        // Wayland activation token; presenting again would send an untrusted self-token.
        // On warm start (Editor already running behind Files), present once here with the
        // activation token delivered in `Open`'s `platform_data` (#1499).
        if existed
            && let Some(window) = app
                .active_window()
                .or_else(|| app.windows().into_iter().next())
        {
            window.present();
        }
    });
    // The arguments are ours; GApplication is only told the bus-activation flag.
    let service = args.iter().any(|a| a == "--gapplication-service");
    let mut run_args = vec!["alder-editor".to_owned()];
    if service {
        run_args.push("--gapplication-service".into());
    }
    run_args.extend(files(&args));
    app.run_with_args(&run_args)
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
        assert_eq!(empty.fixture_text, Some(""));
        assert_eq!(empty.state, model::fixtures::empty());
        for (name, text) in [
            ("lisbon", model::fixtures::LISBON_TEXT),
            ("quick-open", model::fixtures::LISBON_TEXT),
            ("rust-code", model::fixtures::RUST_CODE_TEXT),
            ("find-open", model::fixtures::FIND_TEXT),
            ("save-failed", model::fixtures::LISBON_TEXT),
            ("split-view", model::fixtures::SPLIT_MODEL_TEXT),
        ] {
            let options = parse(&args(&["--fixture", name])).unwrap();
            assert_eq!(options.state, model::fixtures::named(name).unwrap());
            assert_eq!(options.fixture_text, Some(text));
        }
        assert!(parse(&[]).unwrap().fixture_text.is_none());
        assert!(parse(&args(&["--fixture", "empty", "--fixture", "lisbon"])).is_err());
        assert!(parse(&args(&["--fixture", "unknown"])).is_err());
        assert!(parse(&args(&["--fixture"])).is_err());
    }

    #[cfg(not(feature = "fixture"))]
    #[test]
    fn regular_build_refuses_the_fixture_flag() {
        assert!(parse(&args(&["--fixture", "empty"])).is_err());
    }

    #[test]
    fn files_are_the_arguments_that_are_not_options() {
        let list = args(&[
            "--scheme",
            "dark",
            "a.txt",
            "--gapplication-service",
            "/tmp/b.md",
        ]);
        assert!(parse(&list).is_ok());
        assert_eq!(files(&list), ["a.txt", "/tmp/b.md"]);
        assert!(files(&[]).is_empty());
    }

    #[cfg(feature = "fixture")]
    #[test]
    fn files_and_a_fixture_do_not_mix() {
        assert!(parse(&args(&["--fixture", "empty", "a.txt"])).is_err());
    }

    #[test]
    fn an_unknown_scheme_or_argument_is_refused() {
        assert!(parse(&args(&["--scheme", "graphite"])).is_err());
        assert!(parse(&args(&["--wat"])).is_err());
    }

    #[test]
    fn editor_desktop_and_service_support_dbus_activation_with_startup_notify() {
        let desktop = include_str!("../../data/dev.alderlinux.Editor.desktop");
        let service = include_str!("../../data/dev.alderlinux.Editor.service");
        assert!(desktop.lines().any(|l| l == "DBusActivatable=true"));
        assert!(desktop.lines().any(|l| l == "StartupNotify=true"));
        assert!(desktop.lines().any(|l| l == "Exec=alder-editor %U"));
        assert!(service.lines().any(|l| l == format!("Name={APP_ID}")));
        assert!(
            service
                .lines()
                .any(|l| l == "Exec=alder-editor --gapplication-service")
        );
        assert!(parse(&args(&["--gapplication-service"])).is_ok());
    }
}
