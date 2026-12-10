//! `groves` starts the app; `groves enter <name>` opens a shell in a grove
//! (what the terminal buttons run).

use std::os::unix::process::CommandExt;
use std::process::{Command, ExitCode};

fn enter(name: &str) -> ExitCode {
    let Some(paths) = groves_engine::Paths::from_env() else {
        eprintln!("groves: HOME is not set");
        return ExitCode::from(2);
    };
    let engine = match groves_engine::Engine::connect(paths, None) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("groves: {e}");
            return ExitCode::from(1);
        }
    };
    if let Err(e) = engine.start(name) {
        eprintln!("groves: could not start {name}: {e}");
        return ExitCode::from(1);
    }
    // The grove's home is the HOME its container was created with (its own
    // directory, or the user's home for an adopted box).
    let home = engine
        .client
        .inspect_container(name)
        .ok()
        .and_then(|i| i.config.env)
        .and_then(|env| {
            env.into_iter()
                .find_map(|e| e.strip_prefix("HOME=").map(str::to_owned))
        })
        .unwrap_or_else(|| engine.host.home.clone());
    let projects = format!("{home}/Projects");
    let workdir = if std::path::Path::new(&projects).is_dir() {
        projects
    } else {
        home.clone()
    };
    let argv = groves_engine::exec_shell_argv(name, &engine.host.user_name, &home, &workdir);
    let Some((program, args)) = argv.split_first() else {
        return ExitCode::from(2);
    };
    // Replaces this process; only returns on failure.
    let err = Command::new(program).args(args).exec();
    eprintln!("groves: could not run podman: {err}");
    ExitCode::from(1)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("enter") => match args.get(1) {
            Some(name) => enter(name),
            None => {
                eprintln!("usage: groves enter <name>");
                ExitCode::from(2)
            }
        },
        Some("--version") => {
            println!("groves {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        _ => groves_ui::run(),
    }
}
