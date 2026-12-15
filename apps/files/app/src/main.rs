//! Alder Files: the browser window and its in-memory fixtures.
//!
//! `alder-files [--scheme system|light|dark] [PATH]`; with the `fixture` feature also
//! `--fixture <name>`.

mod browser;
mod git;
mod grid;
mod grove;
mod grove_row;
mod list;
mod listing;
mod live;
mod project_row;
mod projects;
mod style;
mod tabs;

use alder_apps::door::{self, Door, DoorApp, FilesDoor};
#[cfg(feature = "fixture")]
use alder_fileops::MemFs;
use alder_fileops::Path;
use alder_fileops_gio::convert;
#[cfg(feature = "fixture")]
use alder_files_model as model;
use alder_ui::AppScheme;
use libadwaita as adw;
use libadwaita::glib::ExitCode;
use libadwaita::prelude::*;
use std::{
    cell::RefCell,
    path::Component,
    rc::{Rc, Weak},
};

const APP_ID: &str = "dev.alderlinux.Files";
const USAGE: &str = "usage: alder-files [--scheme system|light|dark] [[--folder] PATH]";

/// What the command line asked for.
struct Options {
    scheme: AppScheme,
    style: style::Style,
    page: Page,
}

enum Page {
    Live(Option<Path>),
    #[cfg(feature = "fixture")]
    Empty(alder_view::EmptyState),
    #[cfg(feature = "fixture")]
    Browser(Box<model::State>, Rc<MemFs>),
}

// Resolve the first page before GTK starts. Never open a window for a failed render.
#[cfg(feature = "fixture")]
fn prepare(state: model::State, tree: Option<MemFs>, scheme: AppScheme) -> Result<Options, String> {
    let (state, command) = model::step(state, model::Event::Started);
    match command {
        model::Command::None => (),
        model::Command::List(..)
        | model::Command::Open(..)
        | model::Command::CloseWindow
        | model::Command::Redraw => {
            return Err("unexpected command at startup".into());
        }
    }
    let page = match model::view(&state).map_err(|e| e.to_string())? {
        model::WindowView::Empty(view) => Page::Empty(view),
        model::WindowView::Browser(view) => {
            model::controls::Controls::new(&state, &view).map_err(|e| e.to_string())?;
            Page::Browser(
                Box::new(state),
                Rc::new(tree.ok_or("browser has no fixture tree")?),
            )
        }
    };
    Ok(Options {
        scheme,
        style: style::Style::load()?,
        page,
    })
}

fn parse(args: &[String]) -> Result<Options, String> {
    let mut scheme = AppScheme::System;
    #[cfg(feature = "fixture")]
    let mut fixture = None;
    let mut requested = None;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--scheme" => {
                scheme = match it.next().map(String::as_str) {
                    Some("system") => AppScheme::System,
                    Some("light") => AppScheme::Light,
                    Some("dark") => AppScheme::Dark,
                    _ => return Err("--scheme: expected system, light or dark".into()),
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
            "--folder" if requested.is_none() => {
                requested = Some(
                    it.next()
                        .filter(|p| !p.starts_with("--"))
                        .ok_or("--folder: missing path")?
                        .as_str(),
                )
            }
            path if requested.is_none() && !path.starts_with('-') => requested = Some(path),
            _ => return Err("unknown or extra argument".into()),
        }
    }
    #[cfg(feature = "fixture")]
    if let Some(name) = fixture {
        if requested.is_some() {
            return Err("--fixture cannot open a live folder".into());
        }
        let browser = match name.as_str() {
            "empty" => None,
            "home" => Some(model::fixtures::home()),
            "home-no-groves" => Some(model::fixtures::home_no_groves()),
            "project" => Some(model::fixtures::project()),
            "grove-rust" => Some(model::fixtures::grove_rust()),
            _ => return Err("--fixture: unknown fixture".into()),
        };
        let (state, tree) = match browser
            .transpose()
            .map_err(|e| format!("--fixture {name:?}: {e}"))?
        {
            None => (model::fixtures::empty(), None),
            Some((state, tree)) => (state, Some(tree)),
        };
        return prepare(state, tree, scheme)
            .map_err(|reason| format!("--fixture {name:?}: {reason}"));
    }
    if requested.is_some() && args.iter().any(|a| a == "--gapplication-service") {
        return Err("service activation cannot specify a folder".into());
    }
    Ok(Options {
        scheme,
        style: style::Style::load()?,
        page: Page::Live(requested.map(folder).transpose()?),
    })
}

/// A path is a folder, not a request to activate an arbitrary file. Resolve
/// relative arguments in the invoking process, before GApplication forwarding.
fn folder(argument: &str) -> Result<Path, String> {
    let args = ["--folder".into(), argument.into()];
    let Door::Files(FilesDoor::Open(path)) =
        door::parse(DoorApp::Files, &args).map_err(|e| e.to_string())?
    else {
        return Err("expected a folder".into());
    };
    if argument.is_empty() || adw::glib::Uri::parse_scheme(argument).is_some() {
        return Err("expected a local folder path".into());
    }
    let mut absolute = if path.is_absolute() {
        std::path::PathBuf::new()
    } else {
        std::env::current_dir().map_err(|e| e.to_string())?
    };
    let mut named = false;
    for part in path.components() {
        match part {
            Component::CurDir => (),
            Component::ParentDir if !named => {
                absolute.pop();
            }
            // An intermediate component may be a symlink. Don't guess its parent.
            Component::ParentDir => {
                return Err("use a path without internal .. components".into());
            }
            Component::Prefix(_) | Component::RootDir => absolute.push(part),
            Component::Normal(_) => {
                named = true;
                absolute.push(part);
            }
        }
    }
    convert::path_of(&absolute).ok_or_else(|| "expected an absolute UTF-8 folder path".into())
}

fn present(
    app: &adw::Application,
    options: &Options,
    active: &RefCell<Weak<browser::Browser>>,
    folder: Option<Path>,
) {
    if let Some(window) = app.active_window() {
        if let Some(path) = folder
            && let Some(browser) = active.borrow().upgrade()
        {
            browser.open_folder(path);
        }
        window.present();
        return;
    }
    if !alder_ui::install_app_stylesheet(options.scheme) {
        return;
    }
    #[cfg(feature = "fixture")]
    alder_ui::widgets::register_dev_icons();
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Files")
        .default_width(options.style.width)
        .default_height(options.style.height)
        .build();
    options
        .style
        .install(&libadwaita::gtk::prelude::WidgetExt::display(&window));
    match &options.page {
        Page::Live(_) => {
            let Some(home) = convert::path_of(&adw::glib::home_dir()) else {
                tracing::error!("Home is not an absolute UTF-8 path");
                window.close();
                return;
            };
            let browser = browser::Browser::live(&window, home.clone(), options.style.icons);
            browser.open_folder(folder.unwrap_or(home));
            active.replace(Rc::downgrade(&browser));
        }
        #[cfg(feature = "fixture")]
        Page::Empty(view) => {
            let page = adw::StatusPage::new();
            page.set_icon_name(Some(view.icon.as_str()));
            page.set_title(view.title.as_str());
            let content = adw::ToolbarView::new();
            content.add_top_bar(&adw::HeaderBar::new());
            content.set_content(Some(&page));
            window.set_content(Some(&content));
        }
        #[cfg(feature = "fixture")]
        Page::Browser(state, tree) => {
            let browser = browser::Browser::new(
                window.downgrade(),
                *state.clone(),
                browser::Source::Sample {
                    tree: tree.clone(),
                    service: model::fixtures::service_for(state),
                    launcher: alder_apps::open::FakeLauncher::new(),
                },
                options.style.icons,
            );
            if let Err(reason) = browser.render(&window, None) {
                tracing::error!(%reason, "cannot show browser");
                window.close();
                return;
            }
        }
    }
    window.present();
}

fn main() -> ExitCode {
    let _log = alder_log::init(&alder_domain::AppId::new(APP_ID));
    let Ok(args) = std::env::args_os()
        .skip(1)
        .map(std::ffi::OsString::into_string)
        .collect::<Result<Vec<_>, _>>()
    else {
        tracing::error!("expected UTF-8 arguments");
        return ExitCode::from(2);
    };
    let options = match parse(&args) {
        Ok(options) => Rc::new(options),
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
    let active = Rc::new(RefCell::new(Weak::new()));
    let mut run_args = vec!["alder-files".to_owned()];
    if args.iter().any(|a| a == "--gapplication-service") {
        run_args.push("--gapplication-service".into());
    }
    match &options.page {
        Page::Live(path) => {
            if let Some(path) = path {
                run_args.push(path.to_string());
            }
            app.set_flags(adw::gio::ApplicationFlags::HANDLES_OPEN);
            let options = options.clone();
            let active = active.clone();
            app.connect_open(move |app, files, _| {
                let [file] = files else {
                    tracing::error!("expected one folder");
                    return;
                };
                let Some(path) = file.path().as_deref().and_then(convert::path_of) else {
                    tracing::error!("expected a local UTF-8 folder path");
                    return;
                };
                present(app, &options, &active, Some(path));
            });
        }
        #[cfg(feature = "fixture")]
        Page::Browser(..) | Page::Empty(_) => app.set_flags(adw::gio::ApplicationFlags::NON_UNIQUE),
    }
    app.connect_activate(move |app| present(app, &options, &active, None));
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
    fn folder_arguments_are_local_and_resolved_before_forwarding() -> Result<(), String> {
        for arguments in [
            args(&["/test/./folder name/"]),
            args(&["--folder", "/test/folder name"]),
        ] {
            assert!(
                matches!(parse(&arguments)?.page, Page::Live(Some(path)) if path.to_string() == "/test/folder name")
            );
        }
        let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
        assert_eq!(
            Some(folder("./child")?),
            convert::path_of(&cwd.join("child"))
        );
        for arguments in [
            args(&["/one", "/two"]),
            args(&["--folder"]),
            args(&["--folder", "--fixture"]),
            args(&["sftp://host/path"]),
            args(&["/link/../path"]),
            args(&[""]),
        ] {
            assert!(parse(&arguments).is_err());
        }
        Ok(())
    }

    #[test]
    fn invalid_arguments_do_not_echo_paths_into_startup_logs() {
        for first in ["/folder", "--scheme", "--fixture"] {
            let result = parse(&args(&[first, "/private/folder"]));
            assert!(matches!(result, Err(message) if !message.contains("/private/folder")));
        }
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
        assert!(matches!(empty.page, Page::Empty(v) if v.title.as_str() == "No folder open"));
        let home = parse(&args(&["--fixture", "home"]))?;
        assert!(matches!(parse(&[])?.page, Page::Live(None)));
        assert!(parse(&args(&["--fixture", "home", "/sample"])).is_err());
        assert!(matches!(home.page, Page::Browser(s, _) if s.entries().len() == 17));
        let absent = parse(&args(&["--fixture", "home-no-groves"]))?;
        assert!(matches!(absent.page, Page::Browser(s, _) if s.entries().len() == 17));
        let project = parse(&args(&["--fixture", "project"]))?;
        assert!(matches!(project.page, Page::Browser(s, _) if s.entries().len() == 14));
        let rust = parse(&args(&["--fixture", "grove-rust"]))?;
        assert!(matches!(rust.page, Page::Browser(s, _) if s.doors(None).is_some()));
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
