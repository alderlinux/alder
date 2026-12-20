//! `groves-service-host`: the toolkit-free Groves service. See [`groves_host::cli`].

use std::process::ExitCode;

fn main() -> ExitCode {
    // Logs go to the journal, or to standard error where there is none.
    let _sink = alder_log::init(&alder_domain::AppId::new("dev.alderlinux.Groves"));
    ExitCode::from(groves_host::cli::serve(std::env::args().skip(1)))
}
