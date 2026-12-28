//! `alder-config`: see [`alder_config_cli`].

use alder_config_gio::Store;

fn main() -> std::process::ExitCode {
    // A sink that cannot be installed (one is already) changes nothing for a command line.
    let _sink = alder_log::init(&alder_domain::AppId::new("dev.alderlinux.ConfigCli"));
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out = alder_config_cli::run(&args, &Store::open());
    print!("{}", out.stdout);
    eprint!("{}", out.stderr);
    std::process::ExitCode::from(out.code)
}
