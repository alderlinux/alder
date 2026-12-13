//! Alder Files: the browser window and its in-memory fixtures.
//!
//! `alder-files [--scheme system|light|dark]`; with the `fixture` feature also
//! `--fixture <name>`.

mod browser;
mod grid;
mod list;
mod listing;
mod style;

use alder_fileops::MemFs;
use alder_files_model as model;
use alder_ui::AppScheme;
use libadwaita as adw;
use libadwaita::glib::ExitCode;
use libadwaita::prelude::*;
use std::rc::Rc;

const APP_ID: &str = "dev.alderlinux.Files";
const USAGE: &str = "usage: alder-files [--scheme system|light|dark]";

/// What the command line asked for.
struct Options {
    scheme: AppScheme,
    style: style::Style,
    page: Page,
    #[cfg(feature = "fixture")]
    fixture: bool,
}

enum Page {
    Empty(alder_view::EmptyState),
    Browser(Box<model::State>, Rc<MemFs>),
}

// Resolve the first page before GTK starts. Never open a window for a failed render.
fn prepare(state: model::State, tree: Option<MemFs>, scheme: AppScheme) -> Result<Options, String> {
    let (state, command) = model::step(state, model::Event::Started);
    match command {
        model::Command::None => (),
        model::Command::List(..) | model::Command::Open(..) => {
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
        fixture: false,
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
        let (state, tree) = match name.as_str() {
            "empty" => (model::fixtures::empty(), None),
            "home" | "project" => {
                let (state, tree) = if name == "home" {
                    model::fixtures::home()
                } else {
                    model::fixtures::project()
                }
                .map_err(|e| format!("--fixture {name:?}: {e}"))?;
                (state, Some(tree))
            }
            _ => return Err(format!("--fixture: unknown fixture {name:?}")),
        };
        let mut options = prepare(state, tree, scheme)
            .map_err(|reason| format!("--fixture {name:?}: {reason}"))?;
        options.fixture = true;
        return Ok(options);
    }
    prepare(model::State::default(), None, scheme)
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
        // Never activate an existing Files window or receive a live launch in a fixture.
        app.set_flags(adw::gio::ApplicationFlags::NON_UNIQUE);
    }
    let scheme = options.scheme;
    app.connect_activate(move |app| {
        if let Some(window) = app.active_window() {
            window.present();
            return;
        }
        if !alder_ui::install_app_stylesheet(scheme) {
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
            Page::Empty(view) => {
                let page = adw::StatusPage::new();
                page.set_icon_name(Some(view.icon.as_str()));
                page.set_title(view.title.as_str());
                let content = adw::ToolbarView::new();
                content.add_top_bar(&adw::HeaderBar::new());
                content.set_content(Some(&page));
                window.set_content(Some(&content));
            }
            Page::Browser(state, tree) => {
                if let Err(reason) = browser::Browser::show(
                    &window,
                    *state.clone(),
                    tree.clone(),
                    options.style.icons,
                ) {
                    tracing::error!(%reason, "cannot show browser");
                    window.close();
                    return;
                }
            }
        }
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
        assert!(matches!(empty.page, Page::Empty(v) if v.title.as_str() == "No folder open"));
        let home = parse(&args(&["--fixture", "home"]))?;
        assert!(home.fixture && empty.fixture && !parse(&[])?.fixture);
        assert!(matches!(home.page, Page::Browser(s, _) if s.entries().len() == 17));
        let project = parse(&args(&["--fixture", "project"]))?;
        assert!(
            project.fixture
                && matches!(project.page, Page::Browser(s, _) if s.entries().len() == 14)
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
