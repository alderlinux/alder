//! Alder Files: the browser window and its in-memory fixtures.
//!
//! `alder-files [--scheme system|light|dark] [[--folder] PATH | --show PATH...]`; with the `fixture` feature also
//! `--fixture <name>`.

mod bookmarks;
mod browser;
mod dnd;
mod expiry;
mod file_art;
mod filemanager;
mod git;
mod grid;
mod grove;
mod grove_row;
mod jobs;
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
use alder_fileops_gio::convert;
#[cfg(feature = "fixture")]
use alder_files_model as model;
use alder_ui::AppScheme;
use libadwaita as adw;
use libadwaita::glib::ExitCode;
use libadwaita::prelude::*;
use std::{
    cell::RefCell,
    ffi::OsString,
    path::{Component, PathBuf},
    rc::{Rc, Weak},
};

const APP_ID: &str = "dev.alderlinux.Files";
const USAGE: &str =
    "usage: alder-files [--scheme system|light|dark] [[--folder] PATH | --show PATH...]";

/// The door a running instance is handed: `alder_apps::door`'s own arguments, as byte strings.
const DOOR_ACTION: &str = "door";
type DoorPayload = Vec<Vec<u8>>;

fn payload(door: &FilesDoor) -> adw::glib::Variant {
    use std::os::unix::ffi::OsStrExt;
    let args: DoorPayload = Door::Files(door.clone())
        .to_args()
        .iter()
        .map(|a| a.as_bytes().to_vec())
        .collect();
    args.to_variant()
}

/// What a peer on the session bus sent, read by the same parser as the command line.
fn unpayload(variant: &adw::glib::Variant) -> Option<FilesDoor> {
    use std::os::unix::ffi::OsStringExt;
    let args: Vec<OsString> = variant
        .get::<DoorPayload>()?
        .into_iter()
        .map(OsString::from_vec)
        .collect();
    match door::parse(DoorApp::Files, &args) {
        Ok(Door::Files(door)) => Some(door),
        _ => None,
    }
}

#[cfg(feature = "fixture")]
type Sample = (
    alder_files_model::jobs::Jobs,
    alder_domain::Timestamp,
    (alder_files_model::jobs::Job, alder_files_model::jobs::Link),
);

/// What the command line asked for.
struct Options {
    scheme: AppScheme,
    style: style::Style,
    page: Page,
    /// A recorded sample's jobs, taken by the host when the application starts.
    #[cfg(feature = "fixture")]
    sample: RefCell<Option<Sample>>,
}

/// What every window shares: the one that shows a door, and the jobs.
struct Session {
    browser: RefCell<Weak<browser::Browser>>,
    host: Rc<jobs::Host>,
}

enum Page {
    Live(Option<FilesDoor>),
    #[cfg(feature = "fixture")]
    Empty(alder_view::EmptyState),
    #[cfg(feature = "fixture")]
    Browser(Box<model::State>, Rc<MemFs>),
    /// `--fixture trash`: the same window with the Trash page open (#785).
    #[cfg(feature = "fixture")]
    Trash(Box<model::State>, Rc<MemFs>),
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
        | model::Command::Mount(_)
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
        #[cfg(feature = "fixture")]
        sample: RefCell::default(),
    })
}

fn parse(args: &[String]) -> Result<Options, String> {
    let mut scheme = AppScheme::System;
    #[cfg(feature = "fixture")]
    let mut fixture = None;
    let mut door_args: Vec<OsString> = Vec::new();
    let mut bare: Option<&str> = None;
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
            flag @ ("--folder" | "--show") => {
                let value = it
                    .next()
                    .filter(|p| !p.starts_with("--"))
                    .ok_or_else(|| format!("{flag}: missing path"))?;
                door_args.extend([OsString::from(flag), OsString::from(value)]);
            }
            path if bare.is_none() && !path.starts_with('-') => bare = Some(path),
            _ => return Err("unknown or extra argument".into()),
        }
    }
    #[cfg(feature = "fixture")]
    if let Some(name) = fixture {
        if bare.is_some() || !door_args.is_empty() {
            return Err("--fixture cannot open a live folder".into());
        }
        if name == "copy-conflict" {
            // Recorded from the job machine: the window, and the job that is asking.
            let (state, tree, jobs, now, parked) = model::fixtures::copy_conflict()
                .map_err(|e| format!("--fixture {name:?}: {e}"))?
                .into_parts();
            let options = prepare(state, Some(tree), scheme)
                .map_err(|reason| format!("--fixture {name:?}: {reason}"))?;
            options.sample.replace(Some((jobs, now, parked)));
            return Ok(options);
        }
        if name == "trash" {
            let (state, tree, _) =
                model::fixtures::trash().map_err(|e| format!("--fixture {name:?}: {e}"))?;
            let mut options = prepare(state, Some(tree), scheme)
                .map_err(|reason| format!("--fixture {name:?}: {reason}"))?;
            if let Page::Browser(state, tree) = options.page {
                options.page = Page::Trash(state, tree);
            }
            return Ok(options);
        }
        let browser = match name.as_str() {
            "no-folder" => None,
            "empty" => Some(model::fixtures::empty()),
            "home" => Some(model::fixtures::home()),
            "home-no-groves" => Some(model::fixtures::home_no_groves()),
            "project" => Some(model::fixtures::project()),
            "grove-rust" => Some(model::fixtures::grove_rust()),
            "devices" => Some(model::fixtures::devices()),
            "kinds" => Some(model::fixtures::kinds(model::ViewMode::Grid)),
            "kinds-list" => Some(model::fixtures::kinds(model::ViewMode::List)),
            _ => return Err("--fixture: unknown fixture".into()),
        };
        let (state, tree) = match browser
            .transpose()
            .map_err(|e| format!("--fixture {name:?}: {e}"))?
        {
            None => (model::fixtures::no_folder(), None),
            Some((state, tree)) => (state, Some(tree)),
        };
        return prepare(state, tree, scheme)
            .map_err(|reason| format!("--fixture {name:?}: {reason}"));
    }
    if let Some(path) = bare {
        if !door_args.is_empty() {
            return Err("unknown or extra argument".into());
        }
        door_args = vec!["--folder".into(), path.into()];
    }
    if !door_args.is_empty() && args.iter().any(|a| a == "--gapplication-service") {
        return Err("service activation cannot specify a folder".into());
    }
    let door = if door_args.is_empty() {
        None
    } else {
        match door::parse(DoorApp::Files, &door_args).map_err(|e| e.to_string())? {
            Door::Files(door) => Some(resolve(door)?),
            _ => return Err("expected a Files door".into()),
        }
    };
    Ok(Options {
        scheme,
        style: style::Style::load()?,
        page: Page::Live(door),
        #[cfg(feature = "fixture")]
        sample: RefCell::default(),
    })
}

/// Resolve relative arguments in the invoking process, before the door is handed to a running
/// instance. A folder that cannot be resolved ends the launch; an item to show that cannot be is
/// reported (by count, never by name) and ignored.
fn resolve(door: FilesDoor) -> Result<FilesDoor, String> {
    match door {
        FilesDoor::Open(path) => absolute(&path).map(FilesDoor::Open),
        FilesDoor::Show(items) => {
            let total = items.len();
            let kept: Vec<PathBuf> = items.iter().filter_map(|i| absolute(i).ok()).collect();
            if kept.len() != total {
                tracing::warn!(
                    ignored = total - kept.len(),
                    "ignored items that are not local paths"
                );
            }
            Ok(FilesDoor::Show(kept))
        }
    }
}

/// A local path as an absolute one. `..` is only followed before the first named component:
/// an intermediate component may be a symlink, and its parent is not ours to guess.
fn absolute(path: &std::path::Path) -> Result<PathBuf, String> {
    let argument = path.to_str().ok_or("expected a UTF-8 path")?;
    if argument.is_empty() || adw::glib::Uri::parse_scheme(argument).is_some() {
        return Err("expected a local folder path".into());
    }
    let mut absolute = if path.is_absolute() {
        PathBuf::new()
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
    convert::path_of(&absolute).ok_or("expected an absolute UTF-8 folder path")?;
    Ok(absolute)
}

fn present(app: &adw::Application, options: &Options, active: &Session, door: Option<FilesDoor>) {
    if let Some(window) = app.active_window() {
        if let Some(door) = door
            && let Some(browser) = { active.browser.borrow().upgrade() }
        {
            browser.open_door(door);
        }
        window.present();
        return;
    }
    if !alder_ui::install_app_stylesheet(options.scheme) {
        return;
    }
    #[cfg(feature = "fixture")]
    alder_ui::widgets::register_dev_icons();
    // From a build tree the app's own tile is not installed yet.
    #[cfg(feature = "fixture")]
    if let Some(display) = adw::gtk::gdk::Display::default() {
        adw::gtk::IconTheme::for_display(&display)
            .add_search_path(concat!(env!("CARGO_MANIFEST_DIR"), "/../data/icons"));
    }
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
            let browser = browser::Browser::live(
                &window,
                home.clone(),
                options.style.icons,
                active.host.clone(),
            );
            if let Some(door) = door {
                browser.open_door(door);
            }
            if !browser.is_open() {
                browser.open_folder(home);
            }
            active.browser.replace(Rc::downgrade(&browser));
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
        Page::Browser(state, tree) | Page::Trash(state, tree) => {
            let browser = browser::Browser::new(
                window.downgrade(),
                *state.clone(),
                browser::Source::Sample {
                    tree: tree.clone(),
                    service: model::fixtures::service_for(state),
                    launcher: alder_apps::open::FakeLauncher::new(),
                },
                options.style.icons,
                active.host.clone(),
            );
            if matches!(options.page, Page::Trash(..)) {
                browser.open_trash();
            } else if let Err(reason) = browser.render(&window, None) {
                tracing::error!(%reason, "cannot show browser");
                window.close();
                return;
            }
        }
    }
    window.present();
}

#[cfg(feature = "fixture")]
fn sample_of(options: &Options) -> Option<Sample> {
    options.sample.take()
}

#[cfg(not(feature = "fixture"))]
fn sample_of(_: &Options) -> Option<()> {
    None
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
    let host = match sample_of(&options) {
        #[cfg(feature = "fixture")]
        Some(sample) => {
            let (jobs, now, parked) = sample;
            jobs::Host::sample(&app, jobs, now, parked)
        }
        _ => jobs::Host::new(&app),
    };
    if matches!(options.page, Page::Live(_)) {
        host.follow_devices(Box::new(alder_fileops_gio::GioDevices::new()));
        expiry::start();
    }
    let ticking = host.clone();
    adw::glib::timeout_add_local(std::time::Duration::from_millis(150), move || {
        ticking.tick();
        adw::glib::ControlFlow::Continue
    });
    let active = Rc::new(Session {
        browser: RefCell::default(),
        host,
    });
    // This launch's own door: opened here if this is the first instance, else handed over.
    let mut initial = match &options.page {
        Page::Live(door) => door.clone(),
        #[cfg(feature = "fixture")]
        _ => None,
    };
    match &options.page {
        Page::Live(_) => {
            app.set_flags(adw::gio::ApplicationFlags::HANDLES_OPEN);
            let (options_o, active_o) = (options.clone(), active.clone());
            app.connect_open(move |app, files, _| {
                let [file] = files else {
                    tracing::error!("expected one folder");
                    return;
                };
                let Some(path) = file.path().filter(|p| convert::path_of(p).is_some()) else {
                    tracing::error!("expected a local UTF-8 folder path");
                    return;
                };
                present(app, &options_o, &active_o, Some(FilesDoor::Open(path)));
            });
            // The same door for a running instance's own bus peers: `org.freedesktop.FileManager1`
            // (below) and a second `alder-files` launch.
            let door_action =
                adw::gio::SimpleAction::new(DOOR_ACTION, Some(&DoorPayload::static_variant_type()));
            let weak = app.downgrade();
            let (options_d, active_d) = (options.clone(), active.clone());
            door_action.connect_activate(move |_, parameter| {
                let Some(door) = parameter.and_then(unpayload) else {
                    tracing::warn!("refused a malformed door");
                    return;
                };
                if let Some(app) = weak.upgrade() {
                    present(&app, &options_d, &active_d, Some(door));
                }
            });
            app.add_action(&door_action);
            let weak = app.downgrade();
            let (options, active) = (options.clone(), active.clone());
            app.connect_startup(move |_| {
                let (weak, options, active) = (weak.clone(), options.clone(), active.clone());
                // Only the primary instance gets here, so only it serves the interface.
                let _owner = filemanager::own(move |door| {
                    if let Some(app) = weak.upgrade() {
                        present(&app, &options, &active, Some(door));
                    }
                });
            });
        }
        #[cfg(feature = "fixture")]
        Page::Browser(..) | Page::Trash(..) | Page::Empty(_) => {
            app.set_flags(adw::gio::ApplicationFlags::NON_UNIQUE)
        }
    }
    let mut run_args = vec!["alder-files"];
    if args.iter().any(|a| a == "--gapplication-service") {
        run_args.push("--gapplication-service");
    }
    if let Some(door) = initial.as_ref()
        && app.register(adw::gio::Cancellable::NONE).is_ok()
        && app.is_remote()
    {
        app.activate_action(DOOR_ACTION, Some(&payload(door)));
        initial = None;
    }
    let initial = RefCell::new(initial);
    app.connect_activate(move |app| present(app, &options, &active, initial.take()));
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

    fn door_of(list: &[&str]) -> Result<Option<FilesDoor>, String> {
        match parse(&args(list))?.page {
            Page::Live(door) => Ok(door),
            #[cfg(feature = "fixture")]
            _ => Err("not live".into()),
        }
    }

    #[test]
    fn folder_arguments_are_local_and_resolved_before_forwarding() -> Result<(), String> {
        for arguments in [
            args(&["/test/./folder name/"]),
            args(&["--folder", "/test/folder name"]),
        ] {
            assert!(matches!(
                parse(&arguments)?.page,
                Page::Live(Some(FilesDoor::Open(p))) if p == std::path::Path::new("/test/folder name")
            ));
        }
        let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
        assert_eq!(
            absolute(std::path::Path::new("./child"))?,
            cwd.join("child")
        );
        for arguments in [
            args(&["/one", "/two"]),
            args(&["--folder"]),
            args(&["--folder", "--fixture"]),
            args(&["--show"]),
            args(&["--show", "--scheme"]),
            args(&["--folder", "/a", "--folder", "/b"]),
            args(&["--folder", "/a", "--show", "/b"]),
            args(&["--show", "/a", "/b"]),
            args(&["sftp://host/path"]),
            args(&["/link/../path"]),
            args(&[""]),
        ] {
            assert!(parse(&arguments).is_err(), "{arguments:?}");
        }
        Ok(())
    }

    #[test]
    fn show_arguments_are_items_resolved_here_and_refused_ones_are_ignored() -> Result<(), String> {
        let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
        assert_eq!(
            door_of(&[
                "--show",
                "/a/b.txt",
                "--show",
                "rel.txt",
                "--show",
                "/x/../y",
                "--show",
                "sftp://h/p"
            ])?,
            Some(FilesDoor::Show(vec![
                "/a/b.txt".into(),
                cwd.join("rel.txt")
            ]))
        );
        assert_eq!(door_of(&[])?, None);
        Ok(())
    }

    #[test]
    fn a_door_survives_the_trip_to_a_running_instance() {
        for door in [
            FilesDoor::Show(vec!["/a b/c".into(), "/d".into()]),
            FilesDoor::Show(vec![]),
            FilesDoor::Open("/e".into()),
        ] {
            assert_eq!(unpayload(&payload(&door)), Some(door));
        }
        // A peer's malformed door is refused, not repaired.
        for bad in [
            vec![b"--wat".to_vec(), b"/a".to_vec()],
            vec![b"--folder".to_vec()],
            vec![
                b"--folder".to_vec(),
                b"/a".to_vec(),
                b"--show".to_vec(),
                b"/b".to_vec(),
            ],
        ] {
            assert_eq!(unpayload(&bad.to_variant()), None);
        }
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
        let empty = parse(&args(&["--fixture", "no-folder"]))?;
        assert!(matches!(empty.page, Page::Empty(v) if v.title.as_str() == "No folder open"));
        let empty_folder = parse(&args(&["--fixture", "empty"]))?;
        assert!(matches!(empty_folder.page, Page::Browser(s, _) if s.entries().is_empty()));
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
