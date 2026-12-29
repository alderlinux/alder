//! Alder Monitor: `alder-monitor [--scheme system|light|dark|charcoal] [--grove NAME | --app ID]`.
//! The `fixture` feature also accepts a named model fixture.

mod apps;
mod end;
mod graphics;
mod groves;
mod link;
mod live;
mod loading;
mod memory;
mod network;
mod overview;
mod power;
mod processes;
mod processor;
mod rows;
mod search;
mod startup;
mod storage;
mod style;
mod window;

use std::{ffi::OsString, rc::Rc};

use alder_apps::door::{self, Door, DoorApp, MonitorDoor};
use alder_monitor_model as model;
use alder_ui::AppScheme;
use libadwaita as adw;
use libadwaita::prelude::*;
use libadwaita::{
    gio,
    glib::{ExitCode, VariantTy},
};

const APP_ID: &str = DoorApp::Monitor.bus_name();

struct Options {
    scheme: AppScheme,
    empty: model::EmptyState,
    overview: Option<model::OverviewView>,
    service: bool,
    door_args: Vec<OsString>,
    fixture: bool,
    initial_page: Option<&'static str>,
    sample: Option<model::Readings>,
    ending: model::ending::Ending,
    query: String,
    startup: Option<model::startup::StartupState>,
    process_mode: model::processes::Mode,
    selected_process: Option<alder_proc::ProcessRef>,
    screen: model::InitialScreen,
}

fn parse_door(args: &[OsString]) -> Result<MonitorDoor, String> {
    let Door::Monitor(target) = door::parse(DoorApp::Monitor, args).map_err(|e| e.to_string())?
    else {
        return Err("expected a Monitor door".into());
    };
    Ok(target)
}

/// Resolve the fixture and its view before GTK starts. An invalid fixture must
/// never fall back to the live app or activate an existing window.
fn parse(args: &[OsString]) -> Result<Options, String> {
    let mut scheme = AppScheme::System;
    let mut service = false;
    #[cfg(feature = "fixture")]
    let mut fixture = None;
    #[cfg(feature = "fixture")]
    let mut initial_page = None;
    #[cfg(not(feature = "fixture"))]
    let initial_page = None;
    let mut door_args = Vec::new();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.to_str() {
            Some("--scheme") => {
                let value = it
                    .next()
                    .and_then(|v| v.to_str())
                    .ok_or("--scheme requires system, light, dark or charcoal")?;
                scheme = alder_ui::app::parse_scheme(value)?;
            }
            #[cfg(feature = "fixture")]
            Some("--fixture") => {
                if fixture.is_some() {
                    return Err("specify only one fixture".into());
                }
                let name = it
                    .next()
                    .and_then(|v| v.to_str())
                    .ok_or("missing fixture name")?;
                let state = model::fixtures::named(name).ok_or("unknown fixture")?;
                initial_page = match name {
                    "apps-rust-open" | "apps-groves-down" | "end-waiting" | "search-results"
                    | "search-empty" | "all-processes" => Some("apps"),
                    "processor-building" => Some("cpu"),
                    "memory-building" => Some("memory"),
                    "graphics-shared" => Some("gpu"),
                    "storage-drives" => Some("disk"),
                    "network-connected" | "network-several" => Some("net"),
                    "power-battery" => Some("power"),
                    "startup-apps" => Some("startup"),
                    _ => None,
                };
                fixture = Some(state);
            }
            Some("--gapplication-service") => service = true,
            // Keep door flag/value pairs intact, including non-UTF-8 values.
            // Only the shared parser decides what they mean.
            _ => {
                door_args.push(arg.clone());
                door_args.extend(it.next().cloned());
            }
        }
    }
    if !door_args.is_empty() {
        parse_door(&door_args)?;
        if service {
            return Err("a service launch cannot specify a door".into());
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
        door_args,
        fixture,
        initial_page,
        sample: state.readings,
        ending: state.ending,
        query: state.query,
        startup: state.startup,
        process_mode: state.process_mode,
        selected_process: state.selected_process,
        screen: state.screen,
    })
}

fn main() -> ExitCode {
    let _log = alder_log::init(&alder_domain::AppId::new(APP_ID));
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let options = match parse(&args) {
        Ok(options) => options,
        Err(message) => {
            let usage = if cfg!(feature = "fixture") {
                "alder-monitor [--scheme system|light|dark|charcoal] [--grove NAME | --app ID] [--fixture empty|loading|reading-failed|overview-building|overview-quiet|overview-no-groves|apps-rust-open|apps-groves-down|all-processes|processor-building|memory-building|graphics-shared|power-battery|startup-apps|end-waiting|search-results|search-empty|storage-drives|network-connected|network-several]"
            } else {
                "alder-monitor [--scheme system|light|dark|charcoal] [--grove NAME | --app ID]"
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
    let mut run_args = vec![OsString::from("alder-monitor")];
    run_args.extend(options.door_args.iter().cloned());
    let app = application(options, style);
    app.run_with_args_os(&run_args)
}

fn application(options: Options, style: style::Style) -> adw::Application {
    let mut flags =
        gio::ApplicationFlags::HANDLES_COMMAND_LINE | gio::ApplicationFlags::HANDLES_OPEN;
    if options.fixture {
        flags |= gio::ApplicationFlags::NON_UNIQUE;
    }
    if options.service {
        flags |= gio::ApplicationFlags::IS_SERVICE;
    }
    let app = adw::Application::builder()
        .application_id(APP_ID)
        .flags(flags)
        .build();
    let size = style.size;
    app.connect_startup(move |_| {
        alder_ui::app::install(options.scheme);
        style.install();
    });
    let present = Rc::new(window::presenter(options, size));
    let activate = present.clone();
    app.connect_activate(move |app| activate(app, None));

    // Only door argv cross the single-instance boundary. The primary parses
    // again because other clients can call the exported action directly.
    let dispatch =
        Rc::new(
            move |app: &adw::Application, args: &[OsString]| match parse_door(args) {
                Ok(target) => {
                    present(app, Some(target));
                    ExitCode::SUCCESS
                }
                Err(error) => {
                    tracing::warn!(%error, "ignoring invalid Monitor door");
                    ExitCode::from(2)
                }
            },
        );
    let command = dispatch.clone();
    app.connect_command_line(move |app, line| {
        let args: Vec<_> = line.arguments().into_iter().skip(1).collect();
        if args.is_empty() {
            app.activate();
            return ExitCode::SUCCESS;
        }
        command(app, &args)
    });
    let open = gio::SimpleAction::new("open", Some(VariantTy::STRING_ARRAY));
    let weak = app.downgrade();
    open.connect_activate(move |_, parameter| {
        if let Some(app) = weak.upgrade()
            && let Some(args) = parameter.and_then(|v| v.get::<Vec<String>>())
        {
            let args: Vec<_> = args.into_iter().map(OsString::from).collect();
            dispatch(&app, &args);
        }
    });
    app.add_action(&open);
    // GApplication Open carries files, not door argv. Never turn a path or
    // URI into an app id or a grove name.
    app.connect_open(|_, _, _| {
        tracing::warn!("Monitor cannot open files; use the open action with door arguments");
    });
    app
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(args: &[&str]) -> Result<Options, String> {
        parse(&args.iter().map(OsString::from).collect::<Vec<_>>())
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
    fn only_shared_door_arguments_are_forwarded() {
        use std::os::unix::ffi::OsStringExt;
        for target in [
            MonitorDoor::Grove(groves_core::kernel::GroveName::parse("rust").unwrap()),
            MonitorDoor::App(alder_domain::AppId::new("org.example.Editor")),
        ] {
            let args = Door::Monitor(target.clone()).to_args();
            let mut command = args.clone();
            command.extend(["--scheme".into(), "light".into()]);
            let parsed = parse(&command).unwrap();
            assert_eq!(parsed.door_args, args);
            assert_eq!(parse_door(&parsed.door_args).unwrap(), target);
        }
        for args in [
            vec!["--grove"],
            vec!["--grove", "not a name"],
            vec!["--app", ".desktop"],
            vec!["--app", "chrome", "--grove", "rust"],
            vec!["--app", "chrome", "--gapplication-service"],
            vec!["--page", "apps"],
            vec!["file:///tmp/rust"],
        ] {
            assert!(options(&args).is_err());
        }
        assert!(parse(&["--app".into(), OsString::from_vec(vec![0xff])]).is_err());
    }

    #[cfg(feature = "fixture")]
    #[test]
    fn open_action_reuses_the_filtered_window_and_rejects_files() {
        use adw::gtk;
        if std::env::var("ALDER_TEST_MONITOR_DOOR").as_deref() != Ok("1") {
            return;
        }
        fn find(widget: &gtk::Widget, class: &str) -> Option<gtk::Widget> {
            if widget.has_css_class(class) {
                return Some(widget.clone());
            }
            std::iter::successors(widget.first_child(), gtk::Widget::next_sibling)
                .find_map(|child| find(&child, class))
        }
        adw::init().unwrap();
        let options = options(&["--fixture", "processor-building"]).unwrap();
        let app = application(options, style::Style::load().unwrap());
        assert!(app.flags().contains(gio::ApplicationFlags::NON_UNIQUE));
        app.register(gio::Cancellable::NONE).unwrap();
        let open = |args: &[&str]| app.activate_action("open", Some(&args.to_variant()));
        app.open(&[gio::File::for_uri("file:///tmp/rust")], "");
        open(&["--app", "chrome", "--grove", "rust"]);
        assert!(app.windows().is_empty());
        open(&["--app", "chrome"]);
        let window = app.active_window().unwrap();
        let query = find(window.upcast_ref(), "process-query")
            .unwrap()
            .downcast::<gtk::SearchEntry>()
            .unwrap();
        let selected = || find(window.upcast_ref(), "selected");
        let app_row = selected().unwrap();
        assert!(!app_row.next_sibling().unwrap().is_visible());
        query.set_text("chrome");
        query.emit_by_name::<()>("search-changed", &[]);
        open(&["--grove", "bad name"]);
        assert_eq!(query.text(), "chrome");
        assert_eq!(selected().unwrap(), app_row);
        open(&["--grove", "rust"]);
        assert!(query.text().is_empty());
        let grove = selected().unwrap();
        assert_ne!(grove, app_row);
        assert!(grove.next_sibling().unwrap().is_visible());
        open(&["--grove", "rust"]);
        assert_eq!(selected().unwrap(), grove);
        assert!(grove.next_sibling().unwrap().is_visible());
        open(&["--grove", "docs"]);
        assert!(selected().is_none());
        assert_eq!(app.windows(), std::slice::from_ref(&window));
        window.close();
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
            "apps-groves-down",
            "all-processes",
            "processor-building",
            "memory-building",
            "graphics-shared",
            "power-battery",
            "startup-apps",
        ] {
            let parsed = options(&["--fixture", name]).unwrap();
            assert!(parsed.fixture);
            let readings = model::fixtures::named(name).unwrap().readings.unwrap();
            assert_eq!(parsed.overview.unwrap(), model::overview(&readings));
            assert!(options(&["--fixture", name, "--gapplication-service"]).is_err());
        }
        let loading = options(&["--fixture", "loading"]).unwrap();
        assert!(loading.fixture);
        assert_eq!(loading.screen, model::InitialScreen::Loading);
        assert!(loading.overview.is_none());
        let failed = options(&["--fixture", "reading-failed"]).unwrap();
        assert!(failed.fixture);
        assert_eq!(failed.screen, model::InitialScreen::ReadingFailed);
        assert!(failed.overview.is_none());
        let down = options(&["--fixture", "apps-groves-down"]).unwrap();
        assert_eq!(down.initial_page, Some("apps"));
    }

    #[cfg(not(feature = "fixture"))]
    #[test]
    fn regular_build_refuses_the_fixture_flag() {
        assert!(options(&["--fixture", "empty"]).is_err());
    }
}
