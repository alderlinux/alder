//! `groves` starts the app; `list`, `show` and `doctor` read what there is; `enter <name>` opens
//! a shell in a grove and `run <name> -- <command>` runs a command in it (what the terminal
//! buttons run). The command line is documented in `apps/groves/docs/cli.md`.

mod args;
mod enter;
mod manage;
mod service;
mod ui;

use args::{DefaultChange, Invocation, USAGE};
use std::process::ExitCode;

fn main() -> ExitCode {
    let Ok(args) = std::env::args_os()
        .skip(1)
        .map(std::ffi::OsString::into_string)
        .collect::<Result<Vec<String>, _>>()
    else {
        return usage();
    };
    let Ok(invocation) = args::parse(&args) else {
        return usage();
    };
    match invocation {
        Invocation::Enter {
            name,
            expect,
            folder,
        } => enter::enter(name, expect, folder),
        Invocation::Run {
            name,
            expect,
            program,
        } => enter::run(name, expect, program),
        Invocation::Read { query, json } => manage::run(&query, json),
        Invocation::Default(change) => default(&change),
        Invocation::Version => manage::out(&format!("groves {}\n", env!("CARGO_PKG_VERSION"))),
        Invocation::Help => manage::out(&format!("{USAGE}\n")),
        Invocation::Service if no_display() => {
            // The bus started Groves where no window could open (a login over SSH): the same
            // service, with no toolkit. It runs under the same runtime lock as the window.
            let _sink = alder_log::init(&alder_domain::AppId::new("dev.alderlinux.Groves"));
            ExitCode::from(groves_backend::host::cli::serve(std::iter::empty()))
        }
        Invocation::Service => {
            let _sink = alder_log::init(&alder_domain::AppId::new("dev.alderlinux.Groves"));
            crate::ui::run(args::WindowOptions::default(), true)
        }
        Invocation::Window(options) => {
            // The window is the one mode that logs: the commands above print for their caller.
            let _sink = alder_log::init(&alder_domain::AppId::new("dev.alderlinux.Groves"));
            crate::ui::run(options, false)
        }
    }
}

/// Whether this session has no display to open a window on.
fn no_display() -> bool {
    ["DISPLAY", "WAYLAND_DISPLAY"]
        .iter()
        .all(|v| std::env::var_os(v).is_none_or(|s| s.is_empty()))
}

/// `groves default`: the name of the grove new terminals open in. Prints it and exits 0, or prints
/// nothing and exits 1 when there is none (or the chosen grove was deleted). Reads Groves' own
/// files; it needs no Podman and no bus, so it is fast enough to run at every new terminal.
/// `set` and `clear` change it, so they go through the one service that writes it.
fn default(change: &DefaultChange<'_>) -> ExitCode {
    let Some(paths) = groves_backend::engine::Paths::from_env() else {
        eprintln!("groves: HOME is not set");
        return ExitCode::from(2);
    };
    match change {
        DefaultChange::Print => {
            groves_backend::engine::default_name(&paths).map_or(ExitCode::from(1), |name| {
                println!("{name}");
                ExitCode::SUCCESS
            })
        }
        DefaultChange::Set(name) => finish(service::set_default(Some(name))),
        DefaultChange::Clear => finish(service::set_default(None)),
    }
}

/// Silent success, or the reason. A grove that does not exist is a failure here, 1, as it always
/// was; the other statuses are the service contract's.
fn finish(result: Result<(), service::Stop>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(stop) if stop.status == service::status::NOT_FOUND => {
            eprintln!("groves: {}", stop.words);
            ExitCode::from(1)
        }
        Err(stop) => stop.report(),
    }
}

fn usage() -> ExitCode {
    eprintln!("{USAGE}");
    ExitCode::from(2)
}
