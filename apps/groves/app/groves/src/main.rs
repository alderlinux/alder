//! `groves` starts the app; `groves enter <name>` opens a shell in a grove and
//! `groves run <name> -- <command>` runs a command in it (what the terminal
//! buttons run). Both talk to Podman's socket, so they work in the Flatpak
//! sandbox, where there is no `podman` program.

mod enter;

use std::process::ExitCode;

const USAGE: &str = "usage: groves [enter <name> | run <name> -- <command> [args...] | default [set <name> | clear]]";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("enter") => match args.get(1) {
            Some(name) if args.len() == 2 => enter::enter(name),
            _ => usage(),
        },
        Some("run") => match (args.get(1), args.get(2).map(String::as_str)) {
            (Some(name), Some("--")) if args.len() > 3 => {
                enter::run(name, args.get(3..).unwrap_or(&[]))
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
        _ => {
            // The window is the one mode that logs: the commands above print for their caller.
            let _sink = alder_log::init(&alder_domain::AppId::new("dev.alderlinux.Groves"));
            groves_ui::run()
        }
    }
}

/// `groves default`: the name of the grove new terminals open in. Prints it and exits 0, or prints
/// nothing and exits 1 when there is none (or the chosen grove was deleted). Reads Groves' own
/// files; it needs no Podman, so it is fast enough to run at every new terminal.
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
        ["set", name] => match groves_engine::set_default_by_name(&paths, name) {
            Ok(true) => ExitCode::SUCCESS,
            Ok(false) => {
                eprintln!("groves: there is no grove called {name}");
                ExitCode::from(1)
            }
            Err(e) => {
                eprintln!("groves: {e}");
                ExitCode::from(1)
            }
        },
        ["clear"] => match groves_engine::save_default(&paths, None) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("groves: {e}");
                ExitCode::from(1)
            }
        },
        _ => usage(),
    }
}

fn usage() -> ExitCode {
    eprintln!("{USAGE}");
    ExitCode::from(2)
}
