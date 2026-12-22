//! The `alder-config` command (RFC `config-in-dotfiles`, #596): look at the settings files, never
//! change them (an editor does that).
//!
//! ```text
//! alder-config check [--dir DIR] [FILE|AREA...]   diagnostics as path:line:column: severity: reason
//! alder-config show [AREA] [--defaults] [--origin] the effective configuration as TOML
//! alder-config path [AREA]                         where the file is, and whether Settings can write it
//! alder-config derived                             the files and keys Alder generates from the settings
//! ```
//!
//! The functions here return what to print and the exit code, so they are tested without a
//! terminal: [`run`] takes the arguments and the [`Store`].
//!
//! Alder's apps keep their own areas in their own model crates and register them in
//! `alder-app-schemas`. A file for an area nobody registered has every key reported as an unknown
//! key (a note, which does not fail `check`).

mod check;
mod derived;
mod path;
mod show;

use alder_config::{Area, Schema, areas};
use alder_config_gio::Store;

/// What the command prints and how it ends.
#[derive(Debug, PartialEq, Eq)]
pub struct Outcome {
    pub stdout: String,
    pub stderr: String,
    pub code: u8,
}

impl Outcome {
    fn ok(stdout: String) -> Outcome {
        Outcome {
            stdout,
            stderr: String::new(),
            code: 0,
        }
    }
    fn usage(message: &str) -> Outcome {
        Outcome {
            stdout: String::new(),
            stderr: format!("alder-config: {message}\n\n{HELP}"),
            code: 2,
        }
    }
}

pub const HELP: &str = "\
alder-config: look at Alder's settings files. It never changes one: an editor does that.

usage:
  alder-config check [--dir DIR] [FILE|AREA...]
      Print each problem as path:line:column: severity: reason. Severity is error or note
      (an unknown key or an earlier name is a note). Exit 0 when there is no error, 1 when
      there is one. With no argument, every file in the settings folder. With --dir, check
      that folder instead (a repository's copy, before it is in place).
  alder-config show [AREA] [--defaults] [--origin]
      The effective configuration as TOML: the keys that differ from their default. With
      --defaults, every key, those at their default commented out. With --origin, the layer
      each value came from (user, admin, image or default).
  alder-config path [AREA]
      The settings file's path, whether it is a link and where it leads, and whether Settings
      can write it.
  alder-config derived
      Every file and key Alder generates from the settings, and the area each comes from.
      Keep the settings in a repository, not these.
  alder-config --help

AREA is a file name without .toml, such as appearance or apps/terminal.
The settings folder is $XDG_CONFIG_HOME/alder (or ~/.config/alder), then /etc/alder, then
/usr/share/alder/defaults.
";

/// Runs the command with `args` (without the program name) over `store`.
pub fn run(args: &[String], store: &Store) -> Outcome {
    let Some((cmd, rest)) = args.split_first() else {
        return Outcome::usage("a subcommand is needed");
    };
    match cmd.as_str() {
        "--help" | "-h" | "help" => Outcome::ok(HELP.to_owned()),
        "check" => check::run(rest, store),
        "show" => show::run(rest, store),
        "path" => path::run(rest, store),
        "derived" if rest.is_empty() => Outcome::ok(derived::table()),
        "derived" => Outcome::usage("derived takes no argument"),
        other => Outcome::usage(&format!("unknown subcommand `{other}`")),
    }
}

/// Every registered schema: the desk's, then each app's (`alder-app-schemas`). A repeated area
/// name is refused at build time by that crate's tests, so the fallback is the desk's list.
fn registered() -> Vec<&'static Schema> {
    alder_app_schemas::all().unwrap_or_else(|_| areas::all().to_vec())
}

/// The registered schemas, plus a schema with no keys for an area nobody registered.
pub(crate) fn schema_for(name: &str) -> Schema {
    registered()
        .into_iter()
        .find(|s| s.area.name() == name)
        .copied()
        .unwrap_or_else(|| {
            // A command line runs once and exits: the name lives as long as the process.
            let leaked: &'static str = Box::leak(name.to_owned().into_boxed_str());
            Schema::new(Area::new(leaked), &[])
        })
}

/// The areas to act on: the one named, or every registered area.
pub(crate) fn schemas(name: Option<&str>) -> Vec<Schema> {
    match name {
        Some(n) => vec![schema_for(n)],
        None => registered().into_iter().copied().collect(),
    }
}
