//! `groves` starts the app; `groves enter <name>` opens a shell in a grove and
//! `groves run <name> -- <command>` runs a command in it (what the terminal
//! buttons run). Both talk to Podman's socket, so they work in the Flatpak
//! sandbox, where there is no `podman` program.

mod enter;

use std::process::ExitCode;

const USAGE: &str = "usage: groves [enter <name> | run <name> -- <command> [args...]]";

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
        Some("--version") => {
            println!("groves {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some("--help" | "-h") => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        _ => groves_ui::run(),
    }
}

fn usage() -> ExitCode {
    eprintln!("{USAGE}");
    ExitCode::from(2)
}
