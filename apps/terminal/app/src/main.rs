//! Alder Terminal: a tabbed window over the session backend.
//!
//! `alder-terminal [--scheme system|light|dark] [--resident] [--place host|grove=NAME [--folder PATH]]
//! [-- COMMAND [ARG...]]`; `-e` is the same as `--`, the form `xdg-terminal-exec` falls back to.
//! With the `fixture` feature also `--fixture <name>`.
//!
//! `--place` and `--folder` are the door other apps use (#1350): a tab in a grove or on the host.
//! Their words are read by `alder_apps::door`, and a second launch hands them to the running
//! instance. A door never carries a command.
//!
//! The command is the caller's own argument vector, run on the host (#758, Terminal RFC
//! question 9). It is read here, before the door, from the words after the first `--` or
//! `-e`, which nothing interprets: not a shell, not this parser, not GApplication, which is
//! never given them. A second launch hands them to the running instance as an action.

pub mod backend;
mod commands;
mod groves;
mod gutter;
mod header;
mod links;
mod menu;
mod panes;
mod paths;
mod search;
mod settings;
mod window;

use alder_apps::door::{self, Door, DoorApp, Place};
use alder_terminal_model as model;
use alder_ui::AppScheme;
use libadwaita as adw;
use libadwaita::glib::{self, ExitCode};
use libadwaita::prelude::*;
use std::cell::RefCell;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::rc::Rc;

const APP_ID: &str = "dev.alderlinux.Terminal";
const USAGE: &str = "usage: alder-terminal [--scheme system|light|dark] [--resident] \
[--place host|grove=NAME [--folder PATH]] [-- COMMAND [ARG...]]";

/// What the command line asked for.
struct Options {
    scheme: AppScheme,
    /// The caller's command (`-- COMMAND…` or `-e`) or door words, if either was given.
    ask: Option<Request>,
    /// The bus started us: GApplication reads this flag, nothing else of ours.
    service: bool,
    /// Stay running with no window, so F12 has someone to call (#1201).
    resident: bool,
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

/// What a launch asks the window for. Never both a command and a door.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Request {
    /// Run the caller's own command on the host (#758).
    Run(model::HostCommand),
    /// The door's words, as `alder_apps::door` reads them (#1350).
    Open(Vec<OsString>),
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
        | model::Command::StartAt(..)
        | model::Command::Run(..)
        | model::Command::Completed(..)
        | model::Command::CloseWindow
        | model::Command::IdExhausted => {
            return Err("unexpected command at startup".into());
        }
    }
    model::view(&state).map_err(|e| e.to_string())?;
    Ok(Options {
        scheme,
        ask: None,
        service: false,
        resident: false,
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
    let directory = std::env::current_dir().ok();
    let environment: Vec<(String, String)> = std::env::vars_os()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
        .collect();
    parse_in_env(args, directory, environment)
}

#[cfg(test)]
fn parse_in(args: &[String], directory: Option<std::path::PathBuf>) -> Result<Options, String> {
    parse_in_env(args, directory, Vec::new())
}

/// `directory` is where the caller stands, so a relative path in its command means what it
/// meant to them even when a running instance starts the command. `environment` is filtered
/// through `model::env_forward` only for `-- COMMAND` launches (#1190).
fn parse_in_env(
    args: &[String],
    directory: Option<std::path::PathBuf>,
    environment: Vec<(String, String)>,
) -> Result<Options, String> {
    let mut scheme = AppScheme::System;
    let mut service = false;
    let mut resident = false;
    let mut door = Vec::new();
    let mut words = None;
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
            "--gapplication-service" => service = true,
            // The session's own instance (`alder-terminal.service`): it holds the application so
            // that it outlives its last window and the quick terminal's key always has a listener.
            "--resident" => {
                resident = true;
                service = true;
            }
            // The door's two words, each with its value: kept as given for its own parser.
            "--place" | "--folder" => {
                door.push(OsString::from(arg));
                door.extend(it.next().map(OsString::from));
            }
            // Everything after the first of these is the command, as given.
            "--" | "-e" => {
                words = Some(it.by_ref().cloned().collect::<Vec<_>>());
                break;
            }
            other if other.starts_with("--place=") || other.starts_with("--folder=") => {
                door.push(OsString::from(other));
            }
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    let ask = match words {
        Some(_) if !door.is_empty() => {
            return Err("--place and --folder cannot be combined with a command".into());
        }
        Some(words) => Some(Request::Run(
            model::HostCommand::with_environment(words, directory, environment).map_err(
                |error| match error {
                    model::CommandError::Missing => "-- and -e need a command to run".to_owned(),
                    model::CommandError::NoProgram => "the command's program is empty".to_owned(),
                    model::CommandError::Nul => "the command holds a NUL byte".to_owned(),
                    model::CommandError::Directory => {
                        "the working directory is not absolute".to_owned()
                    }
                },
            )?,
        )),
        None if !door.is_empty() => Some(Request::Open(from_here(door, directory.as_deref()))),
        None => None,
    };
    #[cfg(feature = "fixture")]
    if let Some(name) = fixture {
        if ask.is_some() {
            return Err("--fixture cannot be combined with a command or a door".into());
        }
        let state = model::fixtures::named(name)
            .ok_or_else(|| format!("--fixture: unknown fixture {name:?}"))?;
        let mut options =
            prepare(state, scheme).map_err(|reason| format!("--fixture {name:?}: {reason}"))?;
        options.fixture = true;
        options.service = service;
        options.resident = resident;
        options.show_menu = name == "new-tab-menu";
        options.show_search = name == "search-open";
        options.show_blocks = name == "three-tabs";
        options.show_close = name == "close-running";
        return Ok(options);
    }
    let mut options = prepare(model::State::default(), scheme)?;
    options.ask = ask;
    options.service = service;
    options.resident = resident;
    Ok(options)
}

/// A relative host folder means what it meant where the caller stood, not wherever a running
/// instance stands. Words that are not a door are kept, so the window can say why.
fn from_here(words: Vec<OsString>, directory: Option<&Path>) -> Vec<OsString> {
    match (door::parse(DoorApp::Terminal, &words), directory) {
        (
            Ok(Door::Terminal {
                place: Place::Host,
                folder: Some(folder),
            }),
            Some(directory),
        ) if folder.is_relative() => Door::Terminal {
            place: Place::Host,
            folder: Some(directory.join::<PathBuf>(folder)),
        }
        .to_args(),
        _ => words,
    }
}

/// The action a second launch uses to hand its door's words to the running instance.
const OPEN_ACTION: &str = "open-place";

fn open_payload(words: &[OsString]) -> glib::Variant {
    alder_ui::app::encode_door_args(words)
}

/// The words a peer sent. The window reads them with the door's parser, like a command line.
fn open_words(variant: &glib::Variant) -> Option<Vec<OsString>> {
    alder_ui::app::decode_door_args(variant)
}

/// The action a second launch uses to hand its command to the running instance: the words as
/// byte strings, the directory it stood in (empty for none), and the safe forwarded caller
/// environment pairs (#758, #1190). Never a shell string.
const RUN_ACTION: &str = "run";
type RunPayload = (Vec<Vec<u8>>, Vec<u8>, Vec<(Vec<u8>, Vec<u8>)>);

fn payload(command: &model::HostCommand) -> glib::Variant {
    use std::os::unix::ffi::OsStrExt;
    let words: Vec<Vec<u8>> = std::iter::once(command.program())
        .chain(command.args().iter().map(String::as_str))
        .map(|word| word.as_bytes().to_vec())
        .collect();
    let directory = command
        .directory()
        .map(|directory| directory.as_os_str().as_bytes().to_vec())
        .unwrap_or_default();
    let env: Vec<(Vec<u8>, Vec<u8>)> = command
        .environment()
        .iter()
        .map(|(k, v)| (k.as_bytes().to_vec(), v.as_bytes().to_vec()))
        .collect();
    (words, directory, env).to_variant()
}

/// Read what a peer on the session bus sent. It is validated and re-filtered like the command
/// line so a peer cannot bypass `model::env_forward`.
fn unpayload(variant: &glib::Variant) -> Option<model::HostCommand> {
    use model::env_forward;
    use std::os::unix::ffi::OsStringExt;
    let (words, directory, raw_env) = variant.get::<RunPayload>()?;
    if raw_env.len() > env_forward::MAX_ENTRIES {
        return None;
    }
    let words = words
        .into_iter()
        .map(String::from_utf8)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    let directory = (!directory.is_empty())
        .then(|| std::path::PathBuf::from(std::ffi::OsString::from_vec(directory)));
    let mut env = Vec::with_capacity(raw_env.len());
    let mut total_bytes: usize = 0;
    for (raw_key, raw_val) in raw_env {
        let key = String::from_utf8(raw_key).ok()?;
        let val = String::from_utf8(raw_val).ok()?;
        if !env_forward::is_valid_key(&key) || val.contains('\0') {
            return None;
        }
        let cost = env_forward::entry_bytes(&key, &val);
        if cost > env_forward::MAX_ENTRY_BYTES {
            return None;
        }
        total_bytes = total_bytes.checked_add(cost)?;
        if total_bytes > env_forward::MAX_TOTAL_BYTES {
            return None;
        }
        env.push((key, val));
    }
    model::HostCommand::with_environment(words, directory, env).ok()
}

/// The stylesheet and icons, once, by whichever window comes first: the first window or the
/// quick terminal (an app action can start the process with no `activate`).
fn ensure_style(scheme: AppScheme) {
    thread_local!(static DONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    if !DONE.replace(true) {
        alder_ui::app::install(scheme);
    }
}

fn main() -> ExitCode {
    let _log = alder_log::init(&alder_domain::AppId::new(APP_ID));
    // The words of a command are the caller's: refuse bytes that are not text rather than
    // change them, and never print them.
    let args: Result<Vec<String>, _> = std::env::args_os()
        .skip(1)
        .map(|a| a.into_string())
        .collect();
    let Ok(args) = args else {
        tracing::error!(
            usage = USAGE,
            "cannot start: an argument is not valid UTF-8"
        );
        return ExitCode::from(2);
    };
    let mut options = match parse(&args) {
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
    // What arrives before the window exists waits here; afterwards the window does it.
    let window: Rc<RefCell<Option<window::Handle>>> = Rc::default();
    let early: Rc<RefCell<Vec<Request>>> = Rc::default();
    let take: Rc<dyn Fn(Request)> = {
        let window = window.clone();
        let early = early.clone();
        Rc::new(move |request: Request| {
            let handle = window.borrow().clone();
            match handle {
                Some(handle) if window::run(&handle, request.clone()) => (),
                _ => early.borrow_mut().push(request),
            }
        })
    };
    let run = adw::gio::SimpleAction::new(RUN_ACTION, Some(&RunPayload::static_variant_type()));
    let forwarded = take.clone();
    run.connect_activate(move |_, parameter| match parameter.and_then(unpayload) {
        Some(command) => forwarded(Request::Run(command)),
        None => tracing::warn!("refused a malformed command"),
    });
    app.add_action(&run);
    let open = adw::gio::SimpleAction::new(OPEN_ACTION, Some(glib::VariantTy::BYTE_STRING_ARRAY));
    open.connect_activate(move |_, parameter| match parameter.and_then(open_words) {
        Some(words) => take(Request::Open(words)),
        None => tracing::warn!("refused a malformed request to open"),
    });
    app.add_action(&open);
    window::quick::install(&app, options.scheme);
    // This launch's own request: met here if this is the first instance, else handed over.
    early.borrow_mut().extend(options.ask.take());
    if !early.borrow().is_empty()
        && app.register(adw::gio::Cancellable::NONE).is_ok()
        && app.is_remote()
    {
        for request in early.take() {
            match request {
                Request::Run(command) => {
                    app.activate_action(RUN_ACTION, Some(&payload(&command)));
                }
                Request::Open(words) => {
                    app.activate_action(OPEN_ACTION, Some(&open_payload(&words)));
                }
            }
        }
    }
    let service = options.service;
    let _hold = options.resident.then(|| app.hold());
    app.connect_activate(move |app| {
        // Something waiting means the main window is not there, though the quick terminal may be.
        if early.borrow().is_empty()
            && let Some(active) = app.active_window()
        {
            active.present();
            return;
        }
        ensure_style(options.scheme);
        match window::present(app, &options, early.take()) {
            Ok(handle) => *window.borrow_mut() = Some(handle),
            Err(error) => tracing::error!(%error, "cannot open Terminal"),
        }
    });
    // The arguments are ours; GApplication is only told the bus-activation flag.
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
    fn resident_is_a_service_that_stays() {
        let options = parse(&args(&["--resident"])).unwrap();
        assert!(options.resident && options.service);
        assert!(!parse(&args(&["--gapplication-service"])).unwrap().resident);
        assert!(!parse(&args(&["--", "ls", "--resident"])).unwrap().resident);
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

    fn run_of(list: &[&str]) -> Result<Option<model::HostCommand>, String> {
        parse_in(&args(list), Some("/work".into())).map(|o| {
            o.ask.map(|ask| match ask {
                Request::Run(command) => command,
                Request::Open(words) => panic!("a door, not a command: {words:?}"),
            })
        })
    }

    fn command_of(options: Options) -> model::HostCommand {
        match options.ask {
            Some(Request::Run(command)) => command,
            other => panic!("not a command: {other:?}"),
        }
    }

    /// The door the running instance would read after this command line.
    fn door_of(list: &[&str]) -> Result<Door, door::DoorError> {
        let ask = parse_in(&args(list), Some("/work".into())).unwrap().ask;
        let Some(Request::Open(words)) = ask else {
            panic!("not a door: {ask:?}");
        };
        let words = open_words(&open_payload(&words)).unwrap();
        door::parse(DoorApp::Terminal, &words)
    }

    fn work() -> Place {
        Place::Grove(groves_core::kernel::GroveName::parse("work").unwrap())
    }

    #[test]
    fn the_door_opens_a_grove_with_or_without_a_folder() {
        assert_eq!(
            door_of(&["--place", "grove=work"]),
            Ok(Door::Terminal {
                place: work(),
                folder: None
            })
        );
        assert_eq!(
            door_of(&["--place", "grove=work", "--folder", "/srv/x"]),
            Ok(Door::Terminal {
                place: work(),
                folder: Some("/srv/x".into())
            })
        );
    }

    #[test]
    fn a_host_folder_means_what_it_meant_to_the_caller() {
        for (given, meant) in [("/tmp/a b", "/tmp/a b"), ("src", "/work/src")] {
            assert_eq!(
                door_of(&["--place", "host", "--folder", given]),
                Ok(Door::Terminal {
                    place: Place::Host,
                    folder: Some(meant.into())
                })
            );
        }
    }

    #[test]
    fn what_the_door_refuses_reaches_the_window_to_be_said() {
        for list in [
            &["--folder", "/tmp"][..],
            &["--place", "elsewhere"],
            &["--place", "grove=../x"],
            &["--place"],
            &["--place=host"],
        ] {
            assert!(door_of(list).is_err(), "{list:?}");
        }
    }

    #[test]
    fn words_after_the_double_dash_are_the_command_verbatim() {
        let command = run_of(&["--", "sh", "-c", "echo $HOME; ls *", "--scheme", "-e", ""])
            .unwrap()
            .unwrap();
        assert_eq!(command.program(), "sh");
        assert_eq!(
            command.args(),
            ["-c", "echo $HOME; ls *", "--scheme", "-e", ""]
        );
        assert_eq!(command.directory(), Some(std::path::Path::new("/work")));
    }

    #[test]
    fn dash_e_takes_the_rest_the_same_way() {
        let dashed = run_of(&["--", "htop", "-d", "5"]).unwrap();
        assert_eq!(run_of(&["-e", "htop", "-d", "5"]).unwrap(), dashed);
        // The first of the two ends option parsing; the second is then just a word.
        let command = run_of(&["-e", "--", "x"]).unwrap().unwrap();
        assert_eq!(
            (command.program(), command.args()),
            ("--", &["x".to_owned()][..])
        );
    }

    #[test]
    fn options_before_the_command_still_apply_and_nothing_after_it_does() {
        let options = parse_in(
            &args(&["--scheme", "dark", "--", "ls", "--scheme", "light"]),
            None,
        );
        // No directory is not an error for the parser; the caller's own is only a courtesy.
        let options = options.unwrap();
        assert_eq!(options.scheme, AppScheme::Dark);
        assert_eq!(command_of(options).args(), ["--scheme", "light"]);
        // A service flag or an unknown flag after the command is the command's word.
        let options = parse(&args(&["--", "ls", "--gapplication-service", "--wat"])).unwrap();
        assert!(!options.service);
        assert_eq!(
            command_of(options).args(),
            ["--gapplication-service", "--wat"]
        );
    }

    #[test]
    fn a_command_line_without_a_command_runs_none() {
        assert_eq!(run_of(&[]).unwrap(), None);
        assert_eq!(run_of(&["--scheme", "dark"]).unwrap(), None);
    }

    #[test]
    fn a_missing_or_empty_command_is_refused() {
        assert!(run_of(&["--"]).is_err());
        assert!(run_of(&["-e"]).is_err());
        assert!(run_of(&["--", ""]).is_err());
        assert!(run_of(&["--scheme", "dark", "--"]).is_err());
    }

    #[test]
    fn a_command_is_never_combined_with_the_door() {
        for door in [
            &["--place", "work", "--", "ls"][..],
            &["--folder", "/tmp", "--", "ls"],
            &["--place=work", "--", "ls"],
            &["--folder=/tmp", "-e", "ls"],
            &["--scheme", "dark", "--place", "work", "-e", "ls"],
        ] {
            let error = run_of(door).unwrap_err();
            assert!(error.contains("cannot be combined"), "{door:?}: {error}");
        }
        // After the command they are its words, not ours.
        let command = run_of(&["--", "ls", "--place", "work"]).unwrap().unwrap();
        assert_eq!(command.args(), ["--place", "work"]);
    }

    #[test]
    fn the_refusal_does_not_repeat_the_command() {
        let error = run_of(&["--place", "work", "--", "secret-program", "secret-arg"]).unwrap_err();
        assert!(!error.contains("secret"));
    }

    #[cfg(feature = "fixture")]
    #[test]
    fn a_fixture_is_never_combined_with_a_command() {
        assert!(run_of(&["--fixture", "empty", "--", "ls"]).is_err());
    }

    #[test]
    fn a_command_crosses_to_the_running_instance_unchanged() {
        let words = ["sh", "-c", "echo $HOME; ls *", "", "a b", "--", "é"];
        let command = parse_in(
            &[&["--"][..], &words]
                .concat()
                .iter()
                .map(|w| (*w).to_owned())
                .collect::<Vec<_>>(),
            Some("/work".into()),
        )
        .unwrap();
        let command = command_of(command);
        assert_eq!(unpayload(&payload(&command)), Some(command));
        // A peer's malformed command is refused, not repaired.
        let bad: RunPayload = (vec![vec![0xff]], Vec::new(), Vec::new());
        assert_eq!(unpayload(&bad.to_variant()), None);
        let empty: RunPayload = (Vec::new(), Vec::new(), Vec::new());
        assert_eq!(unpayload(&empty.to_variant()), None);
        let relative: RunPayload = (vec![b"ls".to_vec()], b"tmp".to_vec(), Vec::new());
        assert_eq!(unpayload(&relative.to_variant()), None);
    }

    #[test]
    fn forwarded_command_carries_safe_caller_env_and_strips_dangerous_vars() {
        let env = vec![
            ("FOO".to_owned(), "1".to_owned()),
            ("PATH".to_owned(), "/custom/bin:/usr/bin".to_owned()),
            ("LD_PRELOAD".to_owned(), "/tmp/evil.so".to_owned()),
            ("BASH_ENV".to_owned(), "/tmp/inject.sh".to_owned()),
            ("DISPLAY".to_owned(), ":99".to_owned()),
            (
                "DBUS_SESSION_BUS_ADDRESS".to_owned(),
                "unix:path=/fake".to_owned(),
            ),
        ];
        let options = parse_in_env(&args(&["--", "env"]), Some("/work".into()), env).unwrap();
        let command = command_of(options);
        assert_eq!(
            command.environment(),
            &[
                ("PATH".to_owned(), "/custom/bin:/usr/bin".to_owned()),
                ("FOO".to_owned(), "1".to_owned()),
            ]
        );
        // Wire round-trip preserves safe environment variables.
        let roundtripped = unpayload(&payload(&command)).unwrap();
        assert_eq!(roundtripped, command);

        // Launch::command carries the forwarded environment, while Launch::shell keeps empty env.
        let launch = crate::backend::Launch::command(&roundtripped);
        assert_eq!(launch.environment, command.environment());
        assert!(crate::backend::Launch::shell().environment.is_empty());

        // A peer crafting a raw D-Bus payload with denied variables has them stripped on receipt.
        let peer_with_denied: RunPayload = (
            vec![b"env".to_vec()],
            b"/work".to_vec(),
            vec![
                (b"FOO".to_vec(), b"2".to_vec()),
                (b"LD_PRELOAD".to_vec(), b"/tmp/evil.so".to_vec()),
                (b"BASH_ENV".to_vec(), b"/tmp/inject.sh".to_vec()),
            ],
        );
        let decoded = unpayload(&peer_with_denied.to_variant()).unwrap();
        assert_eq!(decoded.environment(), &[("FOO".to_owned(), "2".to_owned())]);

        // Malformed env entries (NUL, invalid key, non-UTF-8, over-cap) are refused outright.
        let bad_nul: RunPayload = (
            vec![b"env".to_vec()],
            Vec::new(),
            vec![(b"FOO".to_vec(), b"a\0b".to_vec())],
        );
        assert_eq!(unpayload(&bad_nul.to_variant()), None);
        let bad_key: RunPayload = (
            vec![b"env".to_vec()],
            Vec::new(),
            vec![(b"BAD=KEY".to_vec(), b"1".to_vec())],
        );
        assert_eq!(unpayload(&bad_key.to_variant()), None);
        let bad_utf8: RunPayload = (
            vec![b"env".to_vec()],
            Vec::new(),
            vec![(b"FOO".to_vec(), vec![0xff])],
        );
        assert_eq!(unpayload(&bad_utf8.to_variant()), None);
        let too_many: RunPayload = (
            vec![b"env".to_vec()],
            Vec::new(),
            (0..=model::env_forward::MAX_ENTRIES)
                .map(|i| (format!("V_{i}").into_bytes(), b"1".to_vec()))
                .collect(),
        );
        assert_eq!(unpayload(&too_many.to_variant()), None);

        // Ordinary non-command launches never carry forwarded environment.
        let ordinary = parse_in_env(
            &args(&["--scheme", "dark"]),
            Some("/work".into()),
            vec![("FOO".to_owned(), "1".to_owned())],
        )
        .unwrap();
        assert!(ordinary.ask.is_none());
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
