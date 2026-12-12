//! `alder-appearance`: write Alder's generated theme files.
//!
//! ```text
//! alder-appearance sync                  write ~/.config/gtk-4.0/gtk.css (the sign-in step)
//! alder-appearance generate <dir>        write the committed copies (developers; see lib.rs)
//! ```

use std::path::Path;
use std::process::ExitCode;

use alder_appearance::{Error, Outcome, config_dir, generated, write_all};
use alder_theme_bridges::{Choice, Tokens};

fn run(args: &[String]) -> Result<(), Error> {
    let tokens = Tokens::load().map_err(Error::Tokens)?;
    let choice = Choice::defaults(&tokens);
    match args.first().map(String::as_str) {
        Some("sync") => {
            let dir = config_dir().ok_or(Error::Io(
                "$HOME".into(),
                std::io::Error::other("neither XDG_CONFIG_HOME nor HOME is set"),
            ))?;
            for (path, outcome) in write_all(&dir, &tokens, &choice)? {
                match outcome {
                    Outcome::Unchanged => {}
                    Outcome::Written => eprintln!("alder-appearance: wrote {}", path.display()),
                    Outcome::WrittenAfterBackup { backup } => eprintln!(
                        "alder-appearance: wrote {}; your own file is kept at {}",
                        path.display(),
                        backup.display()
                    ),
                }
            }
            Ok(())
        }
        Some("generate") => {
            let dir = args.get(1).map_or(Path::new("."), Path::new);
            for g in generated(&tokens, &choice)? {
                let path = dir.join(g.path);
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| Error::Io(parent.to_owned(), e))?;
                }
                std::fs::write(&path, g.text).map_err(|e| Error::Io(path.clone(), e))?;
            }
            Ok(())
        }
        _ => {
            eprintln!("usage: alder-appearance sync | generate <dir>");
            Err(Error::UnknownChoice)
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("alder-appearance: {e}");
            ExitCode::FAILURE
        }
    }
}
