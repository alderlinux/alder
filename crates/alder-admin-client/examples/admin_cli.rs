//! Calls the helper from a shell, for the drill in the dev VM.
//!
//! `admin_cli end <pid> <start-time> <terminate|kill>`.

use alder_admin::{Admin, SignalKind};
use alder_admin_client::Client;

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut client = match Client::connect() {
        Ok(c) => c,
        Err(e) => {
            println!("cannot connect: {e}");
            return std::process::ExitCode::FAILURE;
        }
    };
    let result = match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["end", pid, start, signal] => {
            let kind = if *signal == "kill" {
                SignalKind::Kill
            } else {
                SignalKind::Terminate
            };
            match (pid.parse::<u32>(), start.parse::<u64>()) {
                (Ok(p), Ok(s)) => client.signal(p, s, kind).map(|sent| format!("sent {sent}")),
                _ => {
                    println!("usage: admin_cli end <pid> <start-time> <terminate|kill>");
                    return std::process::ExitCode::FAILURE;
                }
            }
        }
        _ => {
            println!("usage: admin_cli end <pid> <start-time> <terminate|kill>");
            return std::process::ExitCode::FAILURE;
        }
    };
    match result {
        Ok(text) => {
            println!("{text}");
            std::process::ExitCode::SUCCESS
        }
        Err(e) => {
            println!("error: {e:?}");
            std::process::ExitCode::FAILURE
        }
    }
}
