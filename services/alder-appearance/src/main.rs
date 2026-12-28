//! `alder-appearance`: the appearance service and its command line.
//!
//! ```text
//! alder-appearance serve                       apply the choice in appearance.toml, follow it, and serve dev.alderlinux.Appearance1
//! alder-appearance sync                        apply the choice in appearance.toml once and exit
//! alder-appearance set style|accent <value>   ask the running service
//! alder-appearance generate <dir>              write the committed copies (developers)
//! ```

use std::path::Path;
use std::process::ExitCode;

use alder_appearance::{Error, committed, service};
use alder_theme_bridges::Tokens;

fn run(args: &[String]) -> Result<(), Error> {
    let tokens = Tokens::load().map_err(Error::Tokens)?;
    let arg = |i: usize| args.get(i).map(String::as_str);
    match arg(0) {
        Some("serve") => service::serve(tokens),
        Some("sync") => {
            let store = alder_config_gio::Store::open();
            let (pref, _) = service::load(&store, &tokens);
            service::apply(&store, &tokens, &pref)
        }
        Some("set") => match (arg(1), arg(2)) {
            (Some(what), Some(value)) => service::ask(what, value).map_err(Error::Other),
            _ => Err(Error::Tokens(
                "usage: alder-appearance set style|accent <value>".into(),
            )),
        },
        Some("generate") => {
            let dir = arg(1).map_or(Path::new("."), Path::new);
            for (rel, text) in committed(&tokens) {
                let path = dir.join(rel);
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| Error::Io(parent.to_owned(), e))?;
                }
                std::fs::write(&path, text).map_err(|e| Error::Io(path.clone(), e))?;
            }
            Ok(())
        }
        _ => Err(Error::Tokens(
            "usage: alder-appearance serve | sync | set <what> <value> | generate <dir>".into(),
        )),
    }
}

fn main() -> ExitCode {
    // Logging comes first, so everything after it can be diagnosed. It fails only if a logger is
    // already installed, which a fresh process cannot have.
    let _sink = alder_log::init(&alder_domain::AppId::new("dev.alderlinux.Appearance"));
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("alder-appearance: {e}");
            ExitCode::FAILURE
        }
    }
}
