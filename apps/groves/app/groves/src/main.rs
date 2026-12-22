//! `groves` starts the app; `groves enter <name>` opens a shell in a grove and
//! `groves run <name> -- <command>` runs a command in it (what the terminal
//! buttons run). Both talk to Podman's socket, so they work in the Flatpak
//! sandbox, where there is no `podman` program.

mod enter;
mod service;

use std::process::ExitCode;

const USAGE: &str = "usage: groves [enter <name> [--expect <id>] | run <name> [--expect <id>] -- <command> [args...] | default [set <name> | clear]]";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("enter") => match args.get(1..).unwrap_or(&[]) {
            [name] => enter::enter(name, None),
            [name, flag, id] if flag == "--expect" => enter::enter(name, Some(id)),
            _ => usage(),
        },
        Some("run") => match args.get(1..).unwrap_or(&[]) {
            [name, dashes, command @ ..] if dashes == "--" && !command.is_empty() => {
                enter::run(name, None, command)
            }
            [name, flag, id, dashes, command @ ..]
                if flag == "--expect" && dashes == "--" && !command.is_empty() =>
            {
                enter::run(name, Some(id), command)
            }
            _ => usage(),
        },
        Some("default") => default(args.get(1..).unwrap_or(&[])),
        Some("--version") => {
            println!("groves {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some("--help" | "-h") => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some("--gapplication-service") if no_display() => {
            // The bus started Groves where no window could open (a login over SSH): the same
            // service, with no toolkit. It runs under the same runtime lock as the window.
            let _sink = alder_log::init(&alder_domain::AppId::new("dev.alderlinux.Groves"));
            ExitCode::from(groves_host::cli::serve(std::iter::empty()))
        }
        _ => {
            // The window is the one mode that logs: the commands above print for their caller.
            let _sink = alder_log::init(&alder_domain::AppId::new("dev.alderlinux.Groves"));
            groves_ui::run()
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
fn default(args: &[String]) -> ExitCode {
    let Some(paths) = groves_engine::Paths::from_env() else {
        eprintln!("groves: HOME is not set");
        return ExitCode::from(2);
    };
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        [] => groves_engine::default_name(&paths).map_or(ExitCode::from(1), |name| {
            println!("{name}");
            ExitCode::SUCCESS
        }),
        ["set", name] => finish(service::set_default(Some(name))),
        ["clear"] => finish(service::set_default(None)),
        _ => usage(),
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
